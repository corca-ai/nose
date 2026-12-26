//! Normalization passes that rewrite raw IL into canonical IL, so that
//! semantically-equivalent code from any frontend converges to (near-)identical
//! structure. Pipeline:
//!
//! 1. `desugar` — structural rebuild: C-style loops → `while`, idiom
//!    canonicalization, `x.length` → `Len`, block flattening, else-after-return.
//! 2. `alpha` — canonical identifier ids (alpha-equivalence).
//! 3. `dataflow` — copy/expression propagation (single-use temp inlining).
//! 4. `cfg_norm::structure` — conjoined-guard merge + continue-guard unwrap.
//! 5. `algebra` — algebraic canonicalization (assoc/comm flatten, comparison
//!    direction, De Morgan; subsumes commutative operand sorting).
//! 6. `cfg_norm::run` — orient `if` branches (when `cfg_norm` is enabled).
//!
//! proof-obligation: oracle.cutoff

mod algebra;
mod alpha;
mod binding_evidence;
mod call_args;
mod call_target_evidence;
mod cfg_norm;
mod commutative;
mod css;
mod css_value;
mod dataflow;
mod dce;
mod desugar;
mod effect_evidence;
mod html;
mod idioms;
mod interp;
mod library_api_evidence;
mod literals;
mod markup_names;
pub mod module_facts;
mod recursion;
mod state_reads;
pub use state_reads::shows_when_read;
mod value_graph;
mod variable_writes;

pub use commutative::{
    node_tag, node_tag_valued, renamed_shape_tag, shape_tag, shape_tag_valued, subtree_hashes,
    valued_tree_hash,
};
pub use interp::{
    behavior_equiv, behavior_has_sym, keyed_membership_value, run_unit, run_unit_observing_exit,
    run_unit_paths, run_unit_paths_diagnostic, run_unit_paths_diagnostic_with_module_strings,
    run_unit_paths_observing_exit_diagnostic,
    run_unit_paths_observing_exit_diagnostic_with_module_strings, Behavior, InterpreterBlocker,
    InterpreterBlockerFrame, PreparedInterpreter, UnitExit, Value, F64, MAX_SYM_BRANCH_SITES,
};
pub use markup_names::markup_reads_names;
pub use value_graph::{
    anchor_min_weight, containment_anchor_min_weight, region_fingerprint_and_contracts,
    value_anchors, value_fingerprint, value_fingerprint_and_contracts,
    value_fingerprint_and_contracts_with_context, value_fingerprint_contracts,
    value_fingerprint_lits, value_fingerprint_lits_anchors, value_fingerprint_lits_anchors_laws,
    value_fingerprint_lits_anchors_laws_with_context, value_fingerprint_lits_anchors_with_context,
    value_fingerprint_lits_with_context, value_fingerprint_with_review, value_graph_opaque_census,
    Anchor, Anchors, FingerprintBundle, FingerprintLawBundle, ReviewValueFingerprint,
    ValueFingerprintContext, ANCHOR_MIN_WEIGHT, CONTAINMENT_ANCHOR_MIN_WEIGHT,
};
pub use value_graph::{
    bin_is_commutative, is_pure_callable, value_dag, FileReferents, ProtocolWords, ValueDag,
    VgNode, VgOp, VgReferent, VgSink, VgSinkKind, VG_PROTOCOL_AWAIT,
};

use nose_il::{FileMeta, Il, IlBuilder, Interner, NodeId, NodeKind, Payload, Unit};
use rustc_hash::{FxHashMap, FxHashSet};
use std::time::Instant;

/// Mixing constant for [`combine`] (the golden-ratio odd constant, as in fxhash).
const SEED: u64 = 0x9E37_79B9_7F4A_7C15;

/// Fold a child hash `b` into an accumulator `a` — the one hash combiner shared by
/// every fingerprinting pass (`commutative`/`node_tag`, `algebra`, `value_graph`).
/// It is deliberately a single definition: the structural and value-graph fingerprints
/// only agree across passes if this stays byte-identical, so a lone copy removes the
/// drift risk three parallel copies carried.
#[inline]
pub(crate) fn combine(a: u64, b: u64) -> u64 {
    (a.rotate_left(7) ^ b).wrapping_mul(SEED)
}

/// The `generic` node-copy method every rewrite pass needs verbatim: recurse into the
/// children via the pass's own `go`, then copy the node. A macro rather than a trait
/// because the body borrows the pass's `self.old` and `self.b` fields *disjointly* — which
/// trait accessor methods can't express (they'd each borrow all of `self`) — while `go` is
/// the only pass-specific part. Each pass writes `crate::rebuild_generic!();` in its impl.
macro_rules! rebuild_generic {
    () => {
        fn generic(&mut self, old_id: NodeId) -> NodeId {
            let old = self.old;
            let from = self.b.waiting();
            for &child in old.children(old_id) {
                let child = self.go(child);
                self.b.wait(child);
            }
            let node = old.node(old_id);
            self.b
                .add_with_waiting(from, node.kind, node.payload, node.span)
        }
    };
}
pub(crate) use rebuild_generic;

/// Summarize the scope rooted at `node`: the canonical-ids of its parameters, the
/// variables it assigns (`defs`, keyed by the LHS `Var`'s node id), and the nested
/// function nodes it contains. Recursion stops at each nested `Func` (a new scope),
/// pushing it to `nested` instead of descending. Shared by the dataflow and DCE
/// passes, which both need this exact per-scope summary before rewriting.
pub(crate) fn collect_scope(
    il: &Il,
    root: NodeId,
    defs: &mut FxHashSet<u32>,
    params: &mut FxHashSet<u32>,
    nested: &mut Vec<NodeId>,
) {
    let inner = |node: NodeId| {
        let is_inner = node != root && il.kind(node) == NodeKind::Func;
        if is_inner {
            nested.push(node);
        }
        is_inner
    };
    for node in il.below_except(root, inner) {
        match (il.kind(node), il.node(node).payload) {
            (NodeKind::Param, Payload::Cid(cid)) => {
                params.insert(cid);
            }
            (NodeKind::Assign, _) => {
                let target = il.children(node).first();
                defs.extend(
                    target
                        .filter(|&&it| il.kind(it) == NodeKind::Var)
                        .map(|it| it.0),
                );
            }
            _ => {}
        }
    }
}

/// Whether `node` holds a `continue` of the loop it stands in.
pub(crate) fn continues_loop(il: &Il, node: NodeId) -> bool {
    let inner = |node| {
        matches!(
            il.kind(node),
            NodeKind::Loop | NodeKind::Lambda | NodeKind::Func
        )
    };
    let mut nodes = il.below_except(node, inner);
    nodes.any(|node| il.kind(node) == NodeKind::Continue)
}

/// Side-effect-free for normalization rewrites that move or drop expressions.
pub(crate) fn is_pure(il: &Il, node: NodeId) -> bool {
    match il.kind(node) {
        NodeKind::Call | NodeKind::HoF | NodeKind::Assign | NodeKind::Throw => false,
        // `x?`, `await x` and other operators that the IL has no node for: they can leave the
        // function or let other code run. A literal has no operand.
        NodeKind::Raw => il.children(node).is_empty(),
        _ => il.children(node).iter().all(|&c| is_pure(il, c)),
    }
}

/// Assemble the rewritten `Il` shared by every rebuild pass: carry each old unit forward to
/// its remapped root (dropping units the pass deleted), copy the file metadata and parameter
/// type/source facts, and finish the builder with the given canonical-id names. Passes differ
/// only in the `cid_names` they preserve (most clone `old.cid_names`; desugar resets to empty
/// because it rewrites canonical ids), so that stays a caller-supplied argument.
pub(crate) fn finalize_rebuild(
    old: Il,
    remap: &FxHashMap<u32, NodeId>,
    builder: IlBuilder,
    new_root: NodeId,
) -> Il {
    let mut out = rebuilt(&old, remap, builder, new_root);
    out.take_over(old);
    out
}

/// The new arena with the units of `old`, but without what `old` knows about the source.
pub(crate) fn rebuilt(
    old: &Il,
    remap: &FxHashMap<u32, NodeId>,
    builder: IlBuilder,
    new_root: NodeId,
) -> Il {
    let units: Vec<Unit> = old
        .units
        .iter()
        .filter_map(|u| {
            remap.get(&u.root.0).map(|&root| Unit {
                root,
                kind: u.kind,
                name: u.name,
                origin: u.origin,
            })
        })
        .collect();
    let meta = FileMeta {
        path: old.meta.path.clone(),
        lang: old.meta.lang,
    };
    builder.finish(new_root, meta, units, Vec::new())
}

/// A control-flow terminator: a statement that unconditionally diverts control out of the
/// straight-line flow, so any code after it in the same block is unreachable. Shared by DCE
/// (dead-code-after-terminator) and desugar (guard-clause then-block termination).
pub(crate) fn is_terminator(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::Return | NodeKind::Throw | NodeKind::Break | NodeKind::Continue
    )
}

/// Knobs for the normalization pipeline.
#[derive(Clone, Copy, Debug)]
pub struct NormalizeOptions {
    /// Enable control-flow normalization (else-after-return flattening + branch
    /// orientation). On by default; `--no-cfg-norm` turns it off for ablation.
    pub cfg_norm: bool,
    /// Enable dataflow copy/expression propagation (single-use temp inlining).
    pub dataflow: bool,
    /// Enable dead-code / dead-assignment elimination.
    pub dce: bool,
    /// Oracle mode: stop after the structural, behavior-preserving core (desugar + alpha)
    /// and skip every SEMANTIC canonicalization (dataflow, dce, cfg_norm, algebra). The
    /// soundness oracle interprets THIS form so its behavioral ground truth is independent
    /// of the canon layer — a canonicalization that changes behavior (e.g. wrongly sorting
    /// non-commutative `a or b`) is then caught, instead of being masked by interpreting
    /// the already-canonicalized IL that both operands collapsed into.
    pub oracle: bool,
}

impl Default for NormalizeOptions {
    fn default() -> Self {
        NormalizeOptions {
            cfg_norm: true,
            dataflow: true,
            dce: false,
            oracle: false,
        }
    }
}

struct NormalizeTimer<'a> {
    enabled: bool,
    path: &'a str,
    last: Instant,
}

impl<'a> NormalizeTimer<'a> {
    fn new(path: &'a str) -> Self {
        Self {
            enabled: std::env::var_os("NOSE_TIME_NORMALIZE").is_some(),
            path,
            last: Instant::now(),
        }
    }

    fn lap(&mut self, pass: &str) {
        if self.enabled {
            let now = Instant::now();
            eprintln!(
                "  [normalize] {:<12} {:>7.1}ms  {}",
                pass,
                now.duration_since(self.last).as_secs_f64() * 1e3,
                self.path,
            );
            self.last = now;
        }
    }
}

/// Normalize one lowered file, returning a fresh canonical [`Il`] (the input is
/// left untouched). Unit roots are remapped onto the new arena.
/// Declarative fingerprint dispatch by unit-root kind: a CSS rule or an HTML element
/// bypasses the imperative value graph and is fingerprinted by its canonical
/// computed-style / rendered-DOM. `None` for imperative units (caller uses the GVN).
pub(crate) fn declarative_fingerprint(
    il: &Il,
    root: NodeId,
    interner: &Interner,
) -> Option<(Vec<u64>, Vec<u64>, Vec<u64>)> {
    css::declarative_fingerprint(il, root, interner)
        .or_else(|| html::declarative_fingerprint(il, root, interner))
}

pub fn normalize(il: &Il, interner: &Interner, opts: &NormalizeOptions) -> Il {
    let mut out = normalize_inner(il, interner, opts);
    out.source = il.source.clone();
    out
}

fn normalize_inner(il: &Il, interner: &Interner, opts: &NormalizeOptions) -> Il {
    let mut timer = NormalizeTimer::new(&il.meta.path);
    let mut out = desugar::run(il, interner, opts);
    timer.lap("desugar");
    // Declarative languages (CSS; HTML markup later) have no imperative behavior —
    // their meaning is computed style / rendered DOM. The whole imperative semantic
    // phase below (recursion→iteration, dataflow, DCE, CFG/algebra canon) is a no-op
    // or actively wrong for them, so skip it. The exact fingerprint of a declarative
    // unit is produced by its domain canonicalizer and dispatched in
    // `value_graph::api` by the unit-root kind (see `css`). The structural core
    // emitted by `desugar` is what the (future) computed-style oracle reads, so this
    // returns the same pre-canonicalization tree under both `opts.oracle` settings
    // until a behavior-changing declarative canon exists to gate.
    if matches!(il.meta.lang, nose_il::Lang::Css | nose_il::Lang::Html) {
        debug_assert!(out.validate().is_ok());
        return out;
    }
    effect_evidence::run(&mut out, interner);
    timer.lap("effect-evidence");
    binding_evidence::run(&mut out, interner);
    timer.lap("binding");
    library_api_evidence::run(&mut out, interner);
    timer.lap("api-evidence");
    call_target_evidence::run(&mut out, interner);
    timer.lap("call-target");
    alpha::run(&mut out, interner);
    timer.lap("alpha");
    if opts.oracle {
        // Behavior-preserving structural core only — the soundness oracle reads this so it
        // is independent of every semantic canonicalization below.
        debug_assert!(out.validate().is_ok());
        return out;
    }
    // Recursion → iteration: a SEMANTIC canon, so it runs after the oracle cutoff above
    // (the oracle interprets the original recursion to validate this rewrite). First in the
    // phase, so the loops it emits flow through dataflow / cfg-norm / the value graph and
    // converge with hand-written iteration.
    out = recursion::run(out, interner);
    timer.lap("recursion");
    if opts.dataflow {
        out = dataflow::run(out, interner);
        timer.lap("dataflow");
    }
    if opts.dce {
        out = dce::run(out);
        timer.lap("dce");
    }
    if opts.cfg_norm {
        out = cfg_norm::structure(out, interner);
        timer.lap("cfg-structure");
    }
    out = algebra::run(out, interner);
    timer.lap("algebra");
    if opts.cfg_norm {
        cfg_norm::run(&mut out, interner);
        timer.lap("cfg-orient");
    }
    effect_evidence::run(&mut out, interner);
    timer.lap("effect-evidence-final");
    library_api_evidence::run(&mut out, interner);
    timer.lap("api-evidence-final");
    // IR-verifier discipline: in debug/test builds, assert the rewrite pipeline
    // produced a structurally well-formed arena. Free in release.
    debug_assert!(
        out.validate().is_ok(),
        "normalized IL failed validation: {}",
        out.validate().unwrap_err()
    );
    out
}
