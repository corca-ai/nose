//! Track 1 Stage 3 — value-graph / global value numbering (GVN).
//!
//! Symbolically evaluates a function unit into a DAG of *values*, hash-consed by
//! `(op, operand-value-ids)`. Because a variable maps to the value it currently
//! holds (not its name), and identical computations intern to one node:
//!
//! - temporaries and intermediate names dissolve (`t=a+b; …t…` ≡ inline),
//! - common subexpressions share a node (CSE),
//! - the order of data-independent statements stops mattering,
//! - commutative operands are canonical.
//!
//! Branches merge variables with `Phi(cond, then, else)`. Loops are approximated:
//! variables written in the body become opaque loop values (no fixpoint — bounded
//! and deterministic). Calls/stores are treated as values too (fuzzy: identical
//! calls CSE). The per-unit **fingerprint** is the multiset of value-node hashes
//! reachable from the unit's sinks (returns, throws, branch conditions, effects).
//!
//! This is a *detection substrate*, not an IL rewrite: it returns a fingerprint
//! the detector can use instead of (or alongside) subtree shapes.
//!
//! CONVENTION: a meaning-preserving *canonicalization* (a value rewrite) needs Lean evidence.
//! Name it `canonicalize_*` and list it in an obligation's `[rust].symbols` — the formal
//! obligation gate (`scripts/check-formal-obligations.py`) ENFORCES that every `canonicalize_*`
//! fn is covered by some obligation (the name is the declaration; no separate marker needed). A
//! canon under another name must be registered in that script's REQUIRED_OBLIGATIONS, or it
//! skips the gate (the gap that let `.then`/`pure_inline` slip).
//!
mod api;
mod builders;
mod call_boundaries;
mod call_order;
mod canonicalize;
mod closure_reads;
mod collection_operators;
mod collections;
mod context;
mod control;
mod early_reads;
mod eval;
mod field_state;
mod held_reads;
mod imported_names;
mod index_state;
mod init;
mod inline;
mod inline_direct_method;
mod inside;
mod model;
mod objects;
mod ops;
mod output;
mod outside;
mod protocol;
mod pure_callable;
mod review;
mod rules;
mod sinks;
mod state;
pub use pure_callable::is_pure_callable;
mod stdlib;
mod subtree_hash;
mod timing;
mod value_dag;
mod witness_spans;

pub use api::{
    anchor_min_weight, containment_anchor_min_weight, region_fingerprint_and_contracts,
    value_anchors, value_fingerprint, value_fingerprint_and_contracts,
    value_fingerprint_and_contracts_with_context, value_fingerprint_contracts,
    value_fingerprint_lits, value_fingerprint_lits_anchors, value_fingerprint_lits_anchors_laws,
    value_fingerprint_lits_anchors_laws_with_context, value_fingerprint_lits_anchors_with_context,
    value_fingerprint_lits_with_context, value_graph_opaque_census, Anchor, Anchors,
    FingerprintBundle, FingerprintLawBundle, ANCHOR_MIN_WEIGHT, CONTAINMENT_ANCHOR_MIN_WEIGHT,
};
pub use context::ValueFingerprintContext;
use outside::Outside;
pub use protocol::ProtocolWords;
pub use review::{value_fingerprint_with_review, ReviewValueFingerprint, UnitFingerprints};
pub use value_dag::{
    bin_is_commutative, value_dag, FileReferents, ValueDag, VgNode, VgOp, VgReferent, VgSink,
    VgSinkKind, VG_PROTOCOL_AWAIT,
};

use crate::combine;
use crate::module_facts::{
    assignment_name_counts, assignment_name_in_scope,
    collect_module_mutations_in_scope_with_direct_definitions, local_scope_nodes,
    node_symbol_in_scope, top_level_node_bitmap, top_level_statements_for,
    unique_non_unit_assignment_names,
};
use call_order::{BranchCalls, CallHistory, CallPoint};
use canonicalize::FailurePoint;
use control::IterationExit;
use field_state::{FieldStateKey, StoredField};
use held_reads::HeldReads;
use index_state::IndexStateKey;
use model::sentinel;
use model::{
    Builder, BuilderCandidate, BuilderKind, ConstKind, EvalMemoFrame, FilterMapResult,
    HofAdmission, InlineCaptureFrame, InlineFunction, LoopRecurrenceScope, ReductionCache,
    SignedExprOperand, Sink, SinkKind, ValNode, ValOp, ValueId,
};
use nose_il::{
    stable_symbol_hash, BoundOrderGuardActivation, Builtin, EffectEvidenceKind, EvidenceAnchor,
    EvidenceKind, EvidenceStatus, HoFKind, Il, Interner, Lang, LitClass, LoopKind, NodeId,
    NodeKind, Op, Payload, SourceCastKind, SourceComprehensionKind, SourceFactKind,
    SourcePatternKind, SourceRangeKind, Span, Symbol,
};
use nose_semantics::{
    admitted_builder_append_method_call_args, admitted_builtin_semantics_at_call_with_interner,
    admitted_external_collection_factory_at_call, admitted_free_function_builtin_at_call,
    admitted_free_name_collection_factory_at_call,
    admitted_free_name_collection_factory_at_call_span,
    admitted_free_name_map_factory_at_call_span,
    admitted_hof_demand_effect_profile_at_node_with_interner,
    admitted_imported_collection_factory_at_call_span,
    admitted_imported_namespace_function_at_call, admitted_iterator_identity_adapter_at_call,
    admitted_java_collection_constructor_at_call, admitted_java_collection_factory_at_call_span,
    admitted_java_map_entry_at_call, admitted_java_map_entry_at_call_span,
    admitted_java_map_factory_at_call, admitted_java_map_factory_at_call_span,
    admitted_js_like_map_constructor_at_call, admitted_js_like_set_constructor_at_call,
    admitted_library_method_call_at_call, admitted_map_get_at_call_span,
    admitted_map_key_view_at_call_span, admitted_map_key_view_wrapper_at_call_span,
    admitted_object_key_view_at_call_span, admitted_property_builtin_at_field,
    admitted_ruby_set_factory_at_call_span, admitted_rust_option_and_then_at_call,
    admitted_rust_option_none_sentinel_at_node, admitted_rust_option_some_constructor_at_call,
    admitted_rust_option_some_constructor_at_node, admitted_rust_result_err_constructor_at_node,
    admitted_rust_result_ok_constructor_at_node, admitted_rust_result_predicate_at_call,
    admitted_rust_vec_macro_factory_at_call_span, admitted_rust_vec_new_factory_at_call,
    admitted_scalar_integer_method_at_call, admitted_static_index_membership_at_call,
    admitted_swift_collection_factory_at_call, admitted_swift_map_factory_at_call,
    admitted_terminal_count_reduction_at_call, asserted_unshadowed_global_symbol,
    binding_write_target, bound_order_guard_for_node, builder_append_call_args, builtin_tag,
    construct_syntax_proof, domain_evidence_for_param as semantic_domain_evidence_for_param,
    exact_non_overloadable_index_assignment_parts, exact_static_membership_predicate_operator,
    go_zero_map_default_kind, go_zero_map_entry_contract_for_node,
    go_zero_map_literal_contract_for_node, go_zero_map_lookup_contract, import_fact_evidence_rhs,
    imported_literal_producer_evidence_for_node, imported_namespace_symbol,
    java_collection_factory_rejects_null_literal, java_map_factory_positional_arg_count_supported,
    java_map_factory_uses_positional_entries, js_like_lang,
    js_object_key_view_argument_map_node_at_call_span, library_method_call_contract,
    map_builder_index_write_contract, nodes_contain_duplicate_static_literal_keys,
    nodes_contain_static_null_literal, nullish_global_contract, own_property_guard_for_node,
    record_shape_guard_for_node, reduction_builtin_contract, ruby_shovel_append_parts, semantics,
    seq_surface_contract_for_node, source_comprehension_at_node, source_operator_at_node,
    source_pattern_at_node, source_range_at_node,
    swift_dictionary_default_subscript_contract_for_node,
    swift_dictionary_default_subscript_surface_for_node, swift_operator_overloaded_in_file,
    unproven_membership_like_method_contract, BuiltinArgContract, CBytePackWidth,
    CardinalityPredicate, CardinalityThreshold, ComparisonLaw, DomainEvidence, DomainRequirement,
    GoZeroMapDefaultKind, ImportFactKind, ImportedNamespaceFunctionSemantic,
    IndexMembershipThreshold, IndexWriteReceiverContract, IteratorAdapterReceiverContract,
    JavaMapFactoryKind, LibraryApiCalleeContract, LibraryApiContractId, LibraryApiSpanCall,
    LibraryCollectionFactoryResult, LibraryMapFactoryResult, MapKeyViewKind, MethodBuiltinArgs,
    MethodReceiverContract, MethodSemanticContract, ReductionBuiltinContract, ScalarIntegerMethod,
    SeqSurfaceContract, StaticIndexMembershipKind, SwiftCollectionFactoryKind, ValueDomain,
    ValueLaw, SEQ_VALUE_COLLECTION, SEQ_VALUE_MAP, SEQ_VALUE_OWN_PROPERTY_GUARD, SEQ_VALUE_PAIR,
    SEQ_VALUE_RECORD_GUARD, SEQ_VALUE_SET, SEQ_VALUE_TUPLE, SEQ_VALUE_UNTAGGED,
};
use ops::*;
use rustc_hash::{FxHashMap, FxHashSet};
use std::borrow::Cow;
use std::rc::Rc;
use std::sync::OnceLock;
use timing::ValueGraphBuildTimer;

#[cfg(test)]
mod tests;
