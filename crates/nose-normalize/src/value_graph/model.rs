//! Private value-graph model types and builder state.

use super::inline::InlineCandidate;
use super::*;

pub(super) type ValueId = u32;

/// Sentinel `Const` discriminants — opaque markers that must stay distinct from each
/// other and from every real literal. Preserved verbatim from the old packed-key magics
/// so their structural hashes (and thus cross-version fingerprints) are unchanged.
pub(super) mod sentinel {
    /// `⊥` — "not on this path" (the `Phi` placeholder / guard bottom).
    pub(crate) const BOTTOM: u64 = 0x3000_0000;
    /// A bare `return;` (void return).
    pub(crate) const VOID_RETURN: u64 = 0xF00D_0000;
    /// A bare `throw;` / `raise`.
    pub(crate) const THROW: u64 = 0xE22E_0000;
    /// An exception-path guard marker.
    pub(crate) const EXC: u64 = 0xCA7C_4A4D;
    /// The effects a `try` body protects.
    pub(crate) const TRY_BODY: u64 = 0x7219_B0D7;
    /// The effects of a `finally` block.
    pub(crate) const FINALLY: u64 = 0xF17A_1117;
    /// An early `break`'s path marker.
    pub(crate) const BREAK: u64 = 0xB2EA_C0DE;
    /// The update of a loop-carried variable the loop itself still reads.
    pub(crate) const LOOP_UPDATE: u64 = 0x1009_0DA7;
    /// A held call result that ran before the next observable step.
    pub(crate) const CALL_ORDER: u64 = 0xCA11_0D32;
    /// A call that no other value shows.
    pub(crate) const CALL_LOST: u64 = 0xCA11_1057;
    /// The unit in which a length counts.
    pub(crate) const BYTES: u64 = 0xB17E_5000;
    /// The second and later runs of one call.
    pub(crate) const CALL_AGAIN: u64 = 0xCA11_A6A1;
    /// What a variable holds of a place since before some effect.
    pub(crate) const READ_EARLIER: u64 = 0x5EAD_0A1D;
    /// A read that can fail before the test of its operand.
    pub(crate) const READ_BEFORE_TEST: u64 = 0x5EAD_7E57;
    /// Rust `Result::Ok` discriminant channel.
    pub(crate) const RUST_RESULT_OK: u64 = 0x052E_5A17;
    /// Rust `Result::Err` discriminant channel.
    pub(crate) const RUST_RESULT_ERR: u64 = 0xE221_5A17;
}

/// The kind of a [`ValOp::Const`], carried EXPLICITLY rather than inferred from the
/// numeric range of a single packed key. The old `Const(u32)` packed a 4-bit class tag
/// into the top nibble and the value/hash into the low 28 — but an integer value or a
/// string hash with high bits set wrapped the key out of its class range (misreading the
/// kind) or collided after truncation, both producing false merges (coevo series 8;
/// #308's mask only narrowed the string case). Separating the kind removes the packing
/// entirely: `bits` holds the FULL i64 value (Int), the full 64-bit content hash
/// (Str/Float), the boolean (Bool), or a sentinel discriminant — with no range to escape.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum ConstKind {
    /// An opaque marker (bottom/⊥, void-return, throw, break, exception-guard, …) —
    /// behaviorally `Unknown`, distinguished from every other sentinel by `bits`.
    Sentinel,
    Int,
    Str,
    Bool,
    Float,
    Null,
    Symbol,
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) enum ValOp {
    Input(u32), // a parameter or free variable, keyed by canonical id
    /// A literal/constant. `kind` classifies it; `bits` is the full i64 value (Int), the
    /// full content hash (Str/Float), the boolean (Bool, 0/1), or a sentinel tag.
    Const {
        kind: ConstKind,
        bits: u64,
    },
    Bin(u32),   // binary operator
    Un(u32),    // unary operator
    Field(u64), // field access, keyed by content hash of the name
    Index,      // base[index]
    Call(u32),  // 0 = opaque callee; otherwise builtin discriminant + 1
    KwArg(u64), // a named call argument, keyed by the keyword-name hash; args = [value]
    Hof(u32),   // higher-order op kind
    Clamp,      // numeric clamp over proven integer bounds: args = [x, lo, hi]
    Seq(u64),   // aggregate literal, keyed by lowered sequence kind
    ImportNamespace {
        module_hash: u64,
    },
    ImportBinding {
        module_hash: u64,
        exported_hash: u64,
    },
    CollectionParam, // proven collection parameter, distinct from map-like key membership
    ArrayParam,      // proven array parameter, distinct from receiver-provided collections
    StringParam,     // proven string parameter, distinct from collection emptiness
    Phi,             // branch merge: args = [cond, then, else]
    Lambda(u64),     // opaque, keyed by a structural hash of the lambda body
    Loop(u32),       // loop-carried opaque value, keyed by canonical id
    Elem(u64),       // an element drawn from an iterable, keyed by the iterable's hash
    Idx(u64),        // the iteration index into a collection (range/while/enumerate)
    Reduce(u32),     // canonical fold over elements: args = [init, per-element contrib]
    Formula(u64),    // compact canonical hash for a very large generated expression
    Recurrence(u64), // compact non-reduction loop-carried update, keyed by full RHS hash
    Opaque(u64),     // anything not otherwise modeled, keyed by a tag (counter or subtree hash)
}

pub(super) struct ValNode {
    pub(super) op: ValOp,
    pub(super) args: Vec<ValueId>,
}

#[derive(Clone, Copy)]
pub(super) enum SinkKind {
    Return = 0,
    Cond = 1,
    Effect = 2,
    Break = 3,
    Throw = 4,
}

#[derive(Clone, Copy)]
pub(super) struct Sink {
    pub(super) kind: SinkKind,
    pub(super) value: ValueId,
    pub(super) effect_ord: Option<u32>,
}

impl Sink {
    pub(super) fn new(kind: SinkKind, value: ValueId) -> Self {
        Self {
            kind,
            value,
            effect_ord: None,
        }
    }

    pub(super) fn ordered_effect(value: ValueId, effect_ord: u32) -> Self {
        Self {
            kind: SinkKind::Effect,
            value,
            effect_ord: Some(effect_ord),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum BuilderKind {
    List,
    Map,
}

#[derive(Default)]
pub(super) struct HiddenOperands {
    pub(super) all: Vec<ValueId>,
    /// The operands that were added last.
    pub(super) last: Vec<ValueId>,
}

#[derive(Clone, Copy)]
pub(super) struct BuilderCandidate {
    pub(super) cid: u32,
    pub(super) kind: BuilderKind,
}

#[derive(Clone)]
pub(super) struct InlineFunction {
    pub(super) params: Vec<u32>,
    pub(super) body: NodeId,
}

/// One in-flight inline body evaluation. `emit_return` routes the callee's returns here
/// (with their inline-relative path guard) instead of pushing unit `Return` sinks; any
/// construct the value-only inline cannot represent faithfully marks the frame poisoned,
/// and the whole inline falls back to the opaque-call path (fail-closed).
pub(super) struct InlineCaptureFrame {
    /// `path.len()` at inline entry — captured guards are the conjunction of the path
    /// suffix above this base (conditions internal to the callee body).
    pub(super) path_base: usize,
    /// `loop_depth` at inline entry. A `return` reached while inside a callee loop has
    /// first-match-wins iteration semantics that a single `Phi` fold cannot express.
    pub(super) loop_depth_base: u32,
    pub(super) poisoned: bool,
    /// Captured `(guard, value)` returns in source order; `None` guard = unconditional.
    pub(super) returns: Vec<(Option<ValueId>, ValueId)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum HofAdmission {
    SourceComprehension,
    LibraryApi,
}

/// Values already computed for one borrowed environment. The frame lives only as long as the
/// outermost `eval` that borrows it, so the address cannot be reused while it is on the stack.
pub(super) struct EvalMemoFrame {
    pub(super) env: usize,
    pub(super) values: FxHashMap<NodeId, ValueId>,
}

pub(super) struct Builder<'a> {
    pub(super) il: &'a Il,
    pub(super) interner: &'a Interner,
    pub(super) nodes: Vec<ValNode>,
    /// Structural hash per value node, kept in lockstep with `nodes`.
    pub(super) vhash: Vec<u64>,
    /// Source span of the IL subtree that produced each value node (lockstep with `nodes`), so a
    /// sub-DAG anchor can report WHERE the shared computation lives. Stamped at creation from
    /// `cur_span` (the enclosing expression being evaluated).
    pub(super) node_span: Vec<Option<Span>>,
    pub(super) witness_spans: Option<witness_spans::WitnessSpans>,
    /// The source span of the expression currently being evaluated (set by `eval`), used to stamp
    /// `node_span` for every node `mk` creates while evaluating it.
    pub(super) cur_span: Option<Span>,
    /// Operation keys that stand for an unproven operation or fold one in.
    pub(super) unproven_keys: FxHashSet<u64>,
    /// Operands that a key without arguments stands for; see `review.rs`.
    pub(super) hidden_operands: HiddenOperands,
    /// Per node: its hash depends on an unproven operation.
    pub(super) unproven: Vec<bool>,
    /// Label unproven occurrences by first use instead of by source position.
    pub(super) occurrence_ids: Option<FxHashMap<Span, u64>>,
    /// Statements to process before the root of a loop, `if` or `try` region.
    pub(super) region_header: Vec<NodeId>,
    /// The IL node kind currently being evaluated (set by `eval`, mirroring `cur_span`), so the
    /// opaque census can attribute each `Opaque` fallback to the construct that minted it.
    pub(super) cur_il_kind: Option<NodeKind>,
    /// Dual-view flag for async protocol boundaries. `true` (the default, used by the
    /// FINGERPRINT build) evaluates supported async protocol wrappers to the wrapped value so an
    /// async unit's fingerprint can match its sync twin's in the near channel. `false` (set only
    /// by `value_dag`, the WITNESS build) keeps an `Opaque(VG_PROTOCOL_AWAIT, [value])` wrapper
    /// so the graded witness can label the difference `async-mirror`. Exact admission stays
    /// closed because the source IL still contains `Raw` protocol boundaries.
    pub(super) await_transparent: bool,
    /// Whether `await` and `async` blocks keep what an exact claim needs to know about them.
    pub(super) await_is_exact: bool,
    /// Depth of a source async function/block body currently being processed as statements.
    /// Return sinks inside that body are wrapped only in the witness build, giving non-JS
    /// async/sync twins the same near-channel `async-mirror` evidence as `await` expressions
    /// without opening exact admission.
    pub(super) async_protocol_depth: u32,
    /// Research instrument (env-gated; `None` in production): per `(IL kind, total-fallback)`
    /// count of `ValOp::Opaque` nodes minted — the value-graph coverage-attribution census (the
    /// #391 prevalence probe). `total-fallback` = an argless opaque (a "can't model this at all"
    /// node, the coverage gap) vs a semantic opaque carrying structure (`instanceof`, partial).
    pub(super) opaque_census: Option<FxHashMap<(NodeKind, bool), u32>>,
    pub(super) intern: FxHashMap<u64, ValueId>,
    /// For each node the next older one with the same structural hash, if there is one.
    pub(super) same_hash: Vec<Option<ValueId>>,
    pub(super) sinks: Vec<Sink>,
    pub(super) opaque_ctr: u32,
    /// Results reused while one outermost `eval` borrows the same environment.
    pub(super) eval_memo: Vec<EvalMemoFrame>,
    /// Evidence-proven exact field writes, keyed by receiver identity plus field name -> its
    /// CURRENT value (last-write-wins). Today this is the Java `this.field` substrate backed
    /// by `Place(SelfField)` and `Effect(SelfFieldWrite)`. Raw dynamic attribute writes stay
    /// ordered effects because selector spelling alone is not place/effect proof.
    pub(super) field_env: FxHashMap<FieldStateKey, StoredField>,
    /// Same-unit indexed-element read-forwarding (#337): the value most recently written to a
    /// `(base, index)` place, so a later `base[index]` read observes the write. Cleared on any
    /// indexed write (conservative aliasing). The write itself stays an ordered effect — this
    /// only versions READS. See `index_state.rs`.
    pub(super) index_env: FxHashMap<IndexStateKey, ValueId>,
    /// Lazily-computed subtree hash per IL node (kind + payload + children), used to
    /// key unlowered `Raw` constructs and lambda bodies by content. Computed once per
    /// graph (the whole-IL pass is O(n)); `None` until first needed.
    pub(super) subtree_hash: Option<Vec<u64>>,
    /// Shared file-level subtree hashes supplied by [`ValueFingerprintContext`]. This
    /// keeps contextual per-unit builders from recomputing the same whole-file pass.
    pub(super) shared_subtree_hashes: Option<&'a OnceLock<Vec<u64>>>,
    pub(super) shared_valued_subtree_hashes: Option<&'a OnceLock<Vec<u64>>>,
    /// Literal-sensitive subtree hash used only for proven function binding identity.
    /// The ordinary structural hash intentionally abstracts literals for shape work;
    /// callee identity must distinguish `helper(x)+1` from `helper(x)+2`.
    pub(super) valued_subtree_hash: Option<Vec<u64>>,
    /// Kernel value domain per value node (kept in lockstep with `nodes`). Powers
    /// domain-aware canonicalization: `+` commutes only when concat is not proven,
    /// and numeric/boolean laws fire only when their domain preconditions are proven.
    /// `Unknown` is the safe default for positive domain requirements.
    pub(super) vty: Vec<ValueDomain>,
    /// Per-builder proof caches for recursive value-subgraph predicates. Value nodes
    /// are immutable after interning, so these predicates are stable for a `Builder`.
    pub(super) reorder_safe_cache: FxHashMap<ValueId, bool>,
    /// `Opaque` nodes that stand for a comparison.
    pub(super) opaque_comparisons: FxHashSet<ValueId>,
    pub(super) failure_points_cache: FxHashMap<ValueId, Option<Vec<FailurePoint>>>,
    pub(super) non_concat_cache: FxHashMap<ValueId, bool>,
    pub(super) possibly_float_cache: FxHashMap<ValueId, bool>,
    /// Inferred parameter value domains by position, seeding each positional `Input`.
    pub(super) param_ty: Vec<ValueDomain>,
    /// Kernel domain evidence keyed by the alpha-renamed cid currently in scope.
    pub(super) param_domain: FxHashMap<u32, DomainEvidence>,
    /// Parameters like `xs: number[]`.
    pub(super) number_arrays: FxHashSet<ValueId>,
    /// The branch conditions currently in effect (each a `cond` or `Not(cond)`). A
    /// `return`/`throw` reached under a non-empty path is tagged with that condition,
    /// so `if c {return A} else {return B}` and the branch-swapped `if c {return B}
    /// else {return A}` produce *different* fingerprints (path-sensitive returns).
    pub(super) path: Vec<ValueId>,
    /// Active facts of the form `lo <= hi` established by dominating guard clauses.
    /// These are scoped like `path`: a fact learned from `if hi < lo { throw ... }`
    /// applies only to the fallthrough suffix of that block, and is truncated when the
    /// block returns to its caller. Literal integer bounds are proved on demand instead.
    pub(super) bound_order_facts: Vec<(ValueId, ValueId)>,
    /// Ordered statement-effect slot for the current control-flow path. Alternative
    /// `if` branches start from the same slot, then join at the max consumed slot, so
    /// branch-source order does not matter while sequential effects still do.
    pub(super) effect_slot: u32,
    /// Active aggregate-builder variables during a loop body:
    /// list builders (`r = []; for x: r.append(f(x))`) and map builders
    /// (`d = {}; for x: d[k] = v`). Candidate activation requires preserved
    /// collection/map surface evidence for the pre-loop seed.
    ///
    /// cid -> `Some((contrib, guard))` for a single clean per-element append, or `None` once
    /// spoiled (a second append/write, multi-arg append, or other use). On loop exit a clean
    /// builder's value becomes `Hof(Map, [contrib])` -- the same node the comprehension
    /// `[f(x) for x in xs]` / `.map`/`.collect` builds, so the two converge.
    pub(super) building: FxHashMap<u32, Option<(ValueId, Option<ValueId>)>>,
    pub(super) building_kind: FxHashMap<u32, BuilderKind>,
    /// Strictly captured module/global constants, keyed by their original symbol.
    /// Function units keep global references as `Name`, while module-level assignment
    /// targets are alpha-renamed to `Cid`; this map reconnects safe top-level literal
    /// data (`const table = {...}`) to free uses inside the function.
    pub(super) global_env: FxHashMap<Symbol, ValueId>,
    pub(super) outside: Outside,
    /// The unit's interprocedural inline registry: pure, file-local
    /// functions/methods (shared per file via [`ValueFingerprintContext`], or
    /// owned on the context-free path). Calls may consume an entry only through
    /// `CallTarget::DirectFunction` evidence at the exact call occurrence; the
    /// callee spelling is never a proof channel.
    pub(super) inline_candidates: Option<Cow<'a, [InlineCandidate]>>,
    /// The unit root currently being fingerprinted — inline targets whose
    /// subtree contains it are excluded (a function must not inline into
    /// itself through one of its sub-unit roots).
    pub(super) inline_exclude_root: Option<NodeId>,
    /// Snapshot of `global_env`'s keys taken when the candidates were adopted
    /// (post-seed, pre-process), so inline admission cannot drift with module
    /// statements processed later in the same unit.
    pub(super) inline_env_keys: FxHashSet<Symbol>,
    /// Roots of inline bodies currently being evaluated — the cycle/depth guard for
    /// nested pure inlining (`a` calling `b` calling `a` fails closed to opaque).
    pub(super) inline_stack: Vec<NodeId>,
    /// Active inline return-capture frames, innermost last (see [`InlineCaptureFrame`]).
    pub(super) inline_capture: Vec<InlineCaptureFrame>,
    /// Loop-statement processing depth; lets an inline capture detect returns that
    /// execute inside a callee loop (not representable as a value, so poison).
    pub(super) loop_depth: u32,
    /// Nodes under function/lambda scopes use local cid numbering. Their `Cid(0)` is not
    /// the module `cid_names[0]`, so module-symbol resolution fails closed there.
    pub(super) local_scope_nodes: Cow<'a, [bool]>,
    /// Current loop-carried placeholders while evaluating a loop body. Used only to
    /// compact coupled recurrences such as `s1 += f(s2); s2 += g(s1)`, which otherwise
    /// expand into a large raw expression DAG even though they are not clean reductions.
    pub(super) loop_recurrence: Option<LoopRecurrenceScope>,
    pub(super) next_loop_key: u32,
    /// How often the unit mentions each variable, once something asked.
    pub(super) unit_mentions: Option<FxHashMap<u32, u32>>,
    pub(super) unset_numbers: FxHashMap<u32, u32>,
    /// The keys of the outer names whose values show when they were read.
    pub(super) outer_variables: FxHashSet<u32>,
    /// The same for variables that nothing else in their loop reads.
    pub(super) next_unread_loop_key: u32,
    /// The update each compact `Recurrence` key stands for, so liveness can look inside one.
    pub(super) recurrence_updates: FxHashMap<u64, ValueId>,
    /// Variables that a closure assigns, so that any later call may change them; see
    /// `rebinding.rs`.
    pub(super) captured_writes: FxHashSet<u32>,
    /// Expressions with an operand that writes a variable before a later operand runs, and the
    /// environments of those later operands.
    pub(super) writing_operands: FxHashSet<NodeId>,
    pub(super) operand_env: FxHashMap<NodeId, Rc<FxHashMap<u32, ValueId>>>,
    /// The environments that `operand_env` was last found for, by the inlined body and expression.
    pub(super) sequenced: FxHashMap<(u32, NodeId), FxHashMap<u32, ValueId>>,
    /// The values of `if` conditions that change a variable they read.
    pub(super) rebinding_conditions: FxHashMap<NodeId, ValueId>,
    /// Values assigned in the condition that a fragment starts with, and that condition.
    pub(super) shown_by_condition: FxHashMap<ValueId, ValueId>,
    /// Loop indices whose own collection the current loop also reads; see `index_covers`.
    pub(super) paired_indices: FxHashSet<ValueId>,
    /// Sources of the iterations being processed, outermost first; see `active_sources.rs`.
    pub(super) active_sources: Vec<u64>,
    /// Where the innermost loop statement's own entries in `active_sources` start.
    pub(super) loop_sources_from: usize,
    /// Pointer-length contracts the unit RELIED ON to converge: `(array_param_pos,
    /// length_param_pos)` pairs recorded wherever `full_pointer_length_contract` fired (the
    /// loop bound `n` was treated as `len(array)`, not data, and dropped from the
    /// fingerprint). The behavioral oracle must interpret such a unit under the SAME contract
    /// -- binding `n = len(array)` -- else it tests the function on inputs the contract forbids
    /// (`n != len`) and reports a spurious false merge. Gated this way so the binding only
    /// fires where the value graph actually used the contract (it cannot mask a non-contract
    /// false merge). Sorted+deduped on read for determinism.
    pub(super) contracts: Vec<(u32, u32)>,
    /// Order and number of the calls without a contract; see `call_order.rs`.
    pub(super) calls: CallHistory,
    /// The unit is a piece of a function, so its variables may have a value already.
    pub(super) is_fragment: bool,
    /// The elements of the loops inside the current one, see `control/loop_order.rs`.
    pub(super) nested_elements: Vec<ValueId>,
    /// What variables held before the current loop. An element in it is not the current one.
    pub(super) before_loop: FxHashSet<ValueId>,
    /// See `early_reads.rs`.
    pub(super) early_reads: Vec<(ValueId, ValueId)>,
    /// When each variable was bound; see `held_reads.rs`.
    pub(super) reads: HeldReads,
    /// For each value: whether a [`Self::read_earlier`] of it is another value.
    pub(super) shows_read: Vec<bool>,
    pub(super) earlier_reads: FxHashMap<(ValueId, u32), ValueId>,
    /// The unit being built, and what `objects.rs` knows about its variables.
    pub(super) unit_root: Option<NodeId>,
    /// Operands that are evaluated before a call in the same expression.
    pub(super) reads_before_call: FxHashSet<NodeId>,
    /// The operands that read state and wait for a call, only while the ones above are noted.
    pub(super) operand_readers: Vec<NodeId>,
    /// See `process_iteration`.
    pub(super) shared_lists: FxHashSet<u32>,
    /// See `closure_reads.rs`.
    pub(super) closure_reads: FxHashMap<NodeId, FxHashMap<u32, (u32, u32)>>,
    pub(super) next_object: u32,
    pub(super) stored_variables: Option<FxHashSet<u32>>,
    pub(super) plain_variables: FxHashMap<(Option<NodeId>, u32), bool>,
    /// Pack-facing value laws that actually rewrote or bridged this unit's value graph.
    pub(super) value_laws: Vec<ValueLaw>,
    /// Internal test counters for clamp canonicalization. They record clamp-shaped min/max
    /// nodes seen by `mk`, and the subset with a unique integer-domain `lo <= hi` proof.
    pub(super) clamp_candidate_count: usize,
    pub(super) clamp_proof_backed_candidate_count: usize,
}

pub(super) struct LoopRecurrenceScope {
    pub(super) loop_values: FxHashMap<u32, ValueId>,
    pub(super) loop_keys: FxHashMap<u32, u32>,
    pub(super) loop_key_set: FxHashSet<u32>,
    /// The `break`s and `continue`s met so far.
    pub(super) exits: Vec<IterationExit>,
}

#[derive(Clone, Copy)]
pub(super) struct SignedExprOperand {
    pub(super) expr: NodeId,
    pub(super) negated: bool,
}

#[derive(Default)]
pub(super) struct ReductionCache {
    pub(super) reductions: FxHashMap<(ValueId, ValueId), Option<(u32, ValueId)>>,
    pub(super) references: FxHashMap<(ValueId, ValueId), bool>,
    /// Accumulators that start from a number.
    pub(super) numeric: FxHashSet<ValueId>,
}

#[derive(Clone, Copy)]
pub(super) enum FilterMapResult {
    Emit {
        value: ValueId,
        predicate: Option<ValueId>,
    },
    Drop,
}
