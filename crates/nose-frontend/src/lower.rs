//! Shared lowering context and helpers used by every per-language frontend.
//! Language-specific walks build IL through this, so the arena/span/intern
//! mechanics live in one place.

/// Surface tags that [`Lowering::protocol_boundary`] (and the `await`/`yield` helpers) emit.
/// These `Raw` nodes are a **deliberate fail-closed boundary** — async, channels, defer,
/// try-propagation, generators — preserving effect/protocol semantics until a contract proves
/// they can be erased safely; they are NOT unlowered constructs. Coverage reporting separates
/// them from genuine lowering gaps so the worklist isn't misled into "fixing" a boundary
/// (which would be unsound). `protocol_boundary` debug-asserts membership, so a new boundary
/// tag must be added here.
pub(crate) const PROTOCOL_BOUNDARY_TAGS: &[&str] = &[
    "async_block",
    "async_for",
    "async_function",
    "async_with",
    "await",
    "channel_receive",
    "channel_receive_status",
    "channel_send",
    "defer",
    "go",
    "select",
    "select_case",
    "select_default",
    "task_spawn",
    "throwing_closure",
    "throwing_function",
    "try",
    "try!",
    "try?",
    "yield",
    "yield_from",
];

/// Raw surfaces that are intentionally retained as non-runtime syntax/preprocessor
/// boundaries. They are not source protocol/effect boundaries, but they also are
/// not actionable lowering gaps.
pub(crate) const INTENTIONAL_RAW_BOUNDARY_TAGS: &[&str] = &[
    "availability_condition",
    "do_statement",
    "fallthrough_statement",
    "generator_function",
    "js_default_parameter",
    "js_destructured_parameter",
    "js_non_plain_parameter",
    "js_rest_parameter",
    "macro_rule_body",
    "ruby_block_local_parameters",
    "ruby_destructured_parameter",
    "ruby_interpolated_regex",
    "ruby_non_plain_parameter",
    "ruby_splat_parameter",
    "ruby_trailing_comma_parameter",
    "rust_guard_scope",
    "rust_pattern_position",
    "swift_capture_list",
    "swift_cast_or_type_check",
    "swift_consume_expression",
    "swift_custom_operator_order",
    "swift_force_unwrap",
    "swift_non_plain_parameter",
    "switch_break",
];

fn sequence_surface_domain(surface: SequenceSurfaceKind) -> Option<DomainEvidence> {
    match surface {
        SequenceSurfaceKind::Collection => Some(DomainEvidence::Collection),
        _ => None,
    }
}

/// Whether a `Raw` node's surface tag is a deliberate protocol boundary (vs a lowering gap).
#[must_use]
pub(crate) fn is_protocol_boundary_tag(tag: &str) -> bool {
    PROTOCOL_BOUNDARY_TAGS.contains(&tag)
}

/// Whether a `Raw` surface is deliberately retained fail-closed, not a fixable
/// lowering gap.
#[must_use]
pub(crate) fn is_intentional_raw_boundary_tag(tag: &str) -> bool {
    is_protocol_boundary_tag(tag)
        || INTENTIONAL_RAW_BOUNDARY_TAGS.contains(&tag)
        || tag.starts_with("go_goto ")
        || tag.starts_with("go_label ")
        || tag.starts_with("rust_labeled_break ")
        || tag.starts_with("rust_labeled_continue ")
        || tag.starts_with("swift_labeled_break ")
        || tag.starts_with("swift_labeled_continue ")
        || tag.starts_with("swift_statement_label ")
        || tag.starts_with("type_case ")
}

use crate::type_domain_aliases::{
    ResolvedTypeDomain, TypeDomainAliases, TypeDomainEvidenceProvenance,
};
use nose_il::{
    stable_symbol_hash, BoundOrderGuardActivation, Builtin, DomainEvidence, EffectEvidenceKind,
    EvidenceAnchor, EvidenceEmitter, EvidenceId, EvidenceKind, EvidenceProvenance, EvidenceRecord,
    EvidenceStatus, FileId, FileMeta, GuardEvidenceKind, Il, IlBuilder, ImportEvidenceKind,
    Interner, Lang, LibraryApiEvidenceKind, LitClass, NodeId, NodeKind, Op,
    ParameterShapeEvidenceKind, Payload, PlaceEvidenceKind, RegionKind, SequenceSurfaceKind,
    SourceCallKind, SourceComprehensionKind, SourceFactKind, SourceGranularity, SourceProtocolKind,
    Span, Symbol, SymbolEvidenceKind, Unit, UnitBodyKind, UnitDomain, UnitDomains,
    UnitEvidenceFlag, UnitKind, UnitOrigin, UnitSubkind,
};
use nose_semantics::{
    binding_write_target, js_object_key_view_argument_dependency_ids_for_call,
    language_core_evidence_provenance, language_source_fact_provenance,
    library_api_callee_contract_hash, library_api_contract_evidence_for_call,
    library_api_contract_id_hash, library_api_contract_iterable_source_argument_indices,
    library_api_free_name_shadow_safe, library_api_materialized_result_domain_for_arity,
    library_api_property_dependencies_for_field_with_cache,
    library_collection_factory_result_domain_for_arity, library_free_function_builtin_contract,
    library_free_function_hof_contract, library_free_name_collection_factory_contract,
    library_free_name_map_factory_contract, library_imported_collection_factory_contracts,
    library_imported_namespace_function_contract, library_java_collection_constructor_contract,
    library_java_collection_factory_contract, library_java_map_entry_contract,
    library_java_map_factory_contract, library_js_array_is_array_contract,
    library_js_boolean_coercion_contract, library_js_like_map_constructor_contract,
    library_js_like_set_constructor_contract, library_map_factory_result_domain,
    library_map_key_view_wrapper_contract, library_map_key_view_wrapper_result_domain,
    library_object_key_view_contract, library_promise_aggregate_contract,
    library_promise_resolve_contract, library_property_builtin_contract,
    library_regex_test_contract, library_ruby_set_factory_contract,
    library_rust_option_none_sentinel_contract, library_rust_option_some_constructor_contract,
    library_rust_result_err_constructor_contract, library_rust_result_ok_constructor_contract,
    library_rust_vec_macro_factory_contract, library_rust_vec_new_factory_contract,
    library_static_collection_adapter_contract, library_static_index_membership_contract,
    library_swift_map_factory_contract, module_binding_mutating_method_contract,
    proven_receiver_method_api_contract_for_call_with_cache, qualified_global_symbol_contract,
    receiver_satisfies_domain, sequence_surface_kind_for_tag, type_domain_from_source_text,
    DomainRequirement, ImportFactKind, LibraryApiCalleeContract, LibraryApiContractId,
    LibraryApiDependencyCache, LibraryApiEvidenceStatus, LibraryReceiverMethodApiContract,
    MethodReceiverContract, MethodSemanticContract, StaticIndexMembershipReceiverContract,
    FREE_FUNCTION_BUILTIN_PROTOCOL_PACK_ID, FREE_FUNCTION_BUILTIN_PROTOCOL_PRODUCER_ID,
    JAVA_GUAVA_IMMUTABLE_COLLECTION_FACTORY_PACK_ID,
    JAVA_GUAVA_IMMUTABLE_COLLECTION_FACTORY_PRODUCER_ID,
    JAVA_STDLIB_COLLECTION_CONSTRUCTOR_PACK_ID, JAVA_STDLIB_COLLECTION_CONSTRUCTOR_PRODUCER_ID,
    JAVA_STDLIB_COLLECTION_FACTORY_PRODUCER_ID, JAVA_STDLIB_MAP_ENTRY_PRODUCER_ID,
    JAVA_STDLIB_MAP_FACTORY_PRODUCER_ID, JAVA_STDLIB_STATIC_COLLECTION_ADAPTER_PRODUCER_ID,
    JS_LIKE_BUILTIN_ARRAY_PRODUCER_ID, JS_LIKE_BUILTIN_BOOLEAN_PRODUCER_ID,
    JS_LIKE_BUILTIN_COLLECTION_CONSTRUCTOR_PRODUCER_ID, JS_LIKE_BUILTIN_PROMISE_PRODUCER_ID,
    JS_LIKE_BUILTIN_REGEX_PRODUCER_ID, JS_LIKE_BUILTIN_STATIC_INDEX_MEMBERSHIP_PRODUCER_ID,
    MAP_KEY_VIEW_PROTOCOL_PRODUCER_ID, PROPERTY_BUILTIN_PROTOCOL_PRODUCER_ID,
    PYTHON_BUILTIN_COLLECTION_FACTORY_PRODUCER_ID, PYTHON_ITERATOR_BUILTIN_PROTOCOL_PACK_ID,
    PYTHON_ITERATOR_BUILTIN_PROTOCOL_PRODUCER_ID, PYTHON_STDLIB_COLLECTION_FACTORY_PACK_ID,
    PYTHON_STDLIB_COLLECTION_FACTORY_PRODUCER_ID, PYTHON_STDLIB_MATH_PRODUCER_ID,
    RUBY_STDLIB_SET_PACK_ID, RUBY_STDLIB_SET_PRODUCER_ID,
    RUST_STDLIB_COLLECTION_FACTORY_PRODUCER_ID, RUST_STDLIB_MAP_FACTORY_PRODUCER_ID,
    RUST_STDLIB_OPTION_PRODUCER_ID, RUST_STDLIB_RESULT_PRODUCER_ID, RUST_STDLIB_VEC_PRODUCER_ID,
    SWIFT_STDLIB_COLLECTION_FACTORY_PRODUCER_ID,
};
use tree_sitter::Node as TsNode;

mod bound_places;
mod builder;
mod children;
mod control_flow;
mod core_semantic_evidence;
mod evidence;
mod exits;
mod expr_helpers;
mod file;
pub(crate) mod flat_tree;
mod global_names;
mod import_bases;
mod imports;
mod library_api_evidence;
mod library_api_post_lower;
mod name_scopes;
mod named_in_text;
mod number_types;
mod outer_names;
mod parse;
mod post_lower_evidence;
mod precedence;
mod python_binding;
mod shadowing;
mod suppression;
mod switch;
mod symbol_evidence;
mod unread;

pub(crate) use bound_places::{read_name, with_bound_places};
pub(crate) use children::{
    exit, first_expression, first_named_non_comment, last_named_non_comment, sequence,
};
pub(crate) use control_flow::{
    c_style_for, combine_optional_conditions, fold_or_conditions, if_stmt, stmt_as_block,
    update_result, while_loop,
};
pub(crate) use exits::{
    bind_exception, contains_unowned, do_while_loop, exception_handler, post_test_loop,
    rethrow_block, HandlerClause,
};
pub(crate) use expr_helpers::*;
pub(crate) use file::*;
pub(crate) use imports::*;
pub(crate) use number_types::{has_exact_value, is_comparison, NumberUse};
pub(crate) use outer_names::{
    declared_names, is_outer_place, mark_outer_store, name_place, names_assigned_in, outer_place,
    with_names, NameAt, NameUse, OuterNames, PatternUses,
};
pub(crate) use parse::*;
pub(crate) use precedence::{group_operators, OperatorPart, Precedence};
pub(crate) use shadowing::{with_scoped_names, NameRules, Scope};
pub(crate) use switch::{
    fold_switch_labels, switch_arms_to_if_chain, switch_to_if_chain, SwitchArm,
};

pub(crate) struct Unsigned32Alias {
    pub alias: String,
    pub evidence: Option<EvidenceId>,
}

/// Mutable state threaded through a single file's lowering.
pub(crate) struct Lowering<'a> {
    pub b: IlBuilder,
    pub src: &'a [u8],
    /// The same as text, if it is UTF-8 as a whole, so that no part has to be checked again.
    src_text: Option<&'a str>,
    pub lang: Lang,
    pub interner: &'a Interner,
    /// The syntax tree of the whole file, unless a test lowers a part.
    pub(crate) tree: Option<&'a flat_tree::FlatTree<'a>>,
    pub language_core_provenance: EvidenceProvenance,
    pub language_source_fact_provenance: EvidenceProvenance,
    pub units: Vec<Unit>,
    pub evidence: Vec<EvidenceRecord>,
    pub domain_evidence_by_anchor:
        rustc_hash::FxHashMap<EvidenceAnchor, Vec<(DomainEvidence, EvidenceId)>>,
    /// First record per (anchor, kind); lookups run per expression, so scanning
    /// `evidence` for each is quadratic in file size.
    evidence_by_subject: rustc_hash::FxHashMap<(EvidenceAnchor, EvidenceKind), EvidenceId>,
    /// Records anchored to a binding, by the binding's name hash, in evidence order.
    evidence_by_binding: rustc_hash::FxHashMap<u64, Vec<EvidenceId>>,
    pub type_domain_aliases: TypeDomainAliases,
    pub unsigned_32_aliases: Vec<Unsigned32Alias>,
    /// Answers to "is this static-global name shadowed here?" for a JavaScript/TypeScript file.
    pub js_shadowing: crate::js_ts::JsShadowing,
    /// The fields of each enclosing Java type, innermost last, so that a `this.f` needs neither
    /// a walk to its type nor a scan of the type's members.
    pub java_type_fields: Vec<crate::java::JavaFieldDomains>,
    /// The names that a Java file declares, imports and assigns, read when a method needs them.
    pub java_file_names: std::cell::OnceCell<Box<crate::java::JavaFileNames>>,
    /// The bytes of the methods around the current place.
    pub java_methods: Vec<std::ops::Range<usize>>,
    /// The names that follow an `&` in a C file, read when it declares a global variable.
    pub c_names_after_ampersand: std::cell::OnceCell<rustc_hash::FxHashSet<Symbol>>,
    /// Constructor callees of a Java file that already have a class identity.
    pub java_constructors: rustc_hash::FxHashSet<EvidenceAnchor>,
    /// Stack of `global`-declared names per enclosing function scope (Python). An
    /// assignment to a name on the top frame REBINDS the module binding, not a local —
    /// the frontend records that as a `ModuleRebind` source fact so the (otherwise
    /// information-losing) IL can distinguish it from a local declaration (#302). In other
    /// languages the frame lists the names that the function assigns but does not declare.
    pub global_decls: Vec<OuterNames>,
    /// The names that the outermost function of [`with_outer_names`] assigns and declares.
    pub name_uses: Vec<NameAt>,
    /// What the names of the enclosing pattern stand for while its guard is lowered.
    pub bound_places: rustc_hash::FxHashMap<Symbol, NodeId>,
    /// The inner variables that hide an outer one which is still needed, by the position of the
    /// name: how many such scopes are around it.
    pub hiding_scopes: rustc_hash::FxHashMap<usize, usize>,
    /// What the scan for names knows about the kinds of nodes.
    pub(crate) name_kinds: shadowing::Kinds,
    /// The Swift postfix chain (`a.b(c)`) that is being lowered: its first byte, and the id of
    /// the node in it whose operator is applied to the whole chain instead.
    pub(crate) postfix_chain: Option<(usize, Option<usize>)>,
    /// The parameters and assigned names of a Python file, read for the first `except` clause.
    pub python_variables: std::cell::OnceCell<rustc_hash::FxHashSet<Symbol>>,
    /// Facts about the items of a Rust file, collected on first use.
    pub rust_items: crate::rust::ItemIndex,
    /// How many times enclosing desugarings lower the current operand.
    pub operand_copies: u32,
}

impl<'a> Lowering<'a> {
    pub(crate) fn new(file: FileId, src: &'a [u8], lang: Lang, interner: &'a Interner) -> Self {
        let (core_pack_id, core_producer_id) = language_core_evidence_provenance(lang);
        let (source_pack_id, source_producer_id) = language_source_fact_provenance(lang);
        Lowering {
            b: IlBuilder::new(file),
            src,
            src_text: std::str::from_utf8(src).ok(),
            lang,
            interner,
            tree: None,
            language_core_provenance: builtin_evidence_provenance(core_pack_id, core_producer_id),
            language_source_fact_provenance: builtin_evidence_provenance(
                source_pack_id,
                source_producer_id,
            ),
            units: Vec::new(),
            evidence: Vec::new(),
            domain_evidence_by_anchor: rustc_hash::FxHashMap::default(),
            evidence_by_subject: rustc_hash::FxHashMap::default(),
            evidence_by_binding: rustc_hash::FxHashMap::default(),
            type_domain_aliases: TypeDomainAliases::default(),
            unsigned_32_aliases: Vec::new(),
            js_shadowing: crate::js_ts::JsShadowing::default(),
            java_type_fields: Vec::new(),
            java_file_names: std::cell::OnceCell::new(),
            java_methods: Vec::new(),
            c_names_after_ampersand: std::cell::OnceCell::new(),
            java_constructors: rustc_hash::FxHashSet::default(),
            global_decls: Vec::new(),
            name_uses: Vec::new(),
            bound_places: rustc_hash::FxHashMap::default(),
            hiding_scopes: rustc_hash::FxHashMap::default(),
            name_kinds: shadowing::Kinds::default(),
            postfix_chain: None,
            python_variables: std::cell::OnceCell::new(),
            rust_items: crate::rust::ItemIndex::default(),
            operand_copies: 1,
        }
    }

    /// Source text covered by a CST node.
    pub(crate) fn text(&self, n: TsNode) -> &'a str {
        match self.src_text {
            Some(text) => text.get(n.byte_range()).unwrap_or(""),
            None => n.utf8_text(self.src).unwrap_or(""),
        }
    }

    /// Source text of a byte range. In a file that is not UTF-8, each byte that does not decode is
    /// spelled out, so that two different values stay different.
    pub(crate) fn exact_text(&self, range: std::ops::Range<usize>) -> &'a str {
        let bytes = self.src.get(range).unwrap_or_default();
        std::str::from_utf8(bytes).unwrap_or_else(|_| {
            let mut text = String::new();
            for chunk in bytes.utf8_chunks() {
                text.push_str(chunk.valid());
                for byte in chunk.invalid() {
                    text.push_str(&format!("\u{fffd}{byte:02x}"));
                }
            }
            self.interner.resolve(self.interner.intern(&text))
        })
    }

    pub(crate) fn sym(&self, s: &str) -> Symbol {
        self.interner.intern(s)
    }

    /// Build a [`Span`] from a CST node (1-based inclusive lines).
    pub(crate) fn span(&self, n: TsNode) -> Span {
        let start_line = n.start_position().row as u32 + 1;
        // A node whose text ends in a newline "ends" at column 0 of the NEXT
        // row; counting that row would over-claim a line past the node's
        // content (and, for file-spanning units, past EOF — see #419).
        let end_pos = n.end_position();
        let mut end_line = end_pos.row as u32 + 1;
        if end_pos.column == 0 && end_line > start_line {
            end_line -= 1;
        }
        Span::new(
            self.b.file(),
            n.start_byte() as u32,
            n.end_byte() as u32,
            start_line,
            end_line,
        )
    }

    pub(crate) fn add(
        &mut self,
        kind: NodeKind,
        payload: Payload,
        span: Span,
        children: &[NodeId],
    ) -> NodeId {
        let id = self.b.add(kind, payload, span, children);
        self.record_core_semantic_evidence(kind, payload, span, children);
        if kind == NodeKind::Seq {
            let tag = match payload {
                Payload::None => None,
                Payload::Name(symbol) => Some(self.interner.resolve(symbol)),
                _ => return id,
            };
            if let Some(surface) = sequence_surface_kind_for_tag(self.lang, tag) {
                let surface_id = self.record_evidence(
                    EvidenceAnchor::sequence(span),
                    EvidenceKind::SequenceSurface(surface),
                    "sequence_surface",
                );
                if let Some(domain) = sequence_surface_domain(surface) {
                    self.record_evidence_with_dependencies(
                        EvidenceAnchor::node(span, NodeKind::Seq),
                        EvidenceKind::Domain(domain),
                        "sequence_surface_domain",
                        vec![surface_id],
                    );
                }
            }
        }
        id
    }
}

pub(crate) fn builtin_evidence_provenance(pack_id: &str, rule: &str) -> EvidenceProvenance {
    EvidenceProvenance {
        emitter: EvidenceEmitter::Builtin,
        pack_hash: Some(stable_symbol_hash(pack_id)),
        rule_hash: Some(stable_symbol_hash(rule)),
    }
}

#[allow(dead_code)]
pub(crate) fn first_party_evidence_provenance(pack_id: &str, rule: &str) -> EvidenceProvenance {
    builtin_evidence_provenance(pack_id, rule)
}

#[cfg(test)]
mod tests;
