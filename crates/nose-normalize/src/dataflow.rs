//! Dataflow normalization, stage 1: copy / expression propagation.
//!
//! Inlines a variable that is **defined once and used once** with a
//! **side-effect-free** right-hand side, provided no statement between the
//! definition and the use writes a variable the RHS reads. This dissolves
//! intermediate temporaries so that, e.g.
//!
//! ```text
//! t = a + b; return t * 2      ≡      return (a + b) * 2
//! ```
//!
//! Chains fold transitively (`a = 1; b = a + 1; return b` → `return 1 + 1`),
//! because the rebuild substitutes recursively.
//!
//! Analysis is scoped per function (cids are reused across functions after
//! alpha-renaming) and keyed by *node id* (globally unique), so results from
//! different scopes merge safely. The rewrite is a deterministic rebuild.

use crate::variable_writes::{closure_writes, reference_argument, stored_references, Writes};
use nose_il::{Il, IlBuilder, Interner, NodeId, NodeKind, Op, Payload};
use nose_semantics::js_like_lang;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::state_reads::{call_may_change_read, effect_may_change_read, may_fail};

pub(crate) fn run(old: Il, interner: &Interner) -> Il {
    let mut analysis = Analysis::default();
    analyze_scope(&old, interner, old.root, true, &mut analysis);
    if analysis.inline_at.is_empty() && analysis.drop_defs.is_empty() && analysis.unread.is_empty()
    {
        return old;
    }

    let unit_root_set: FxHashSet<u32> = old.units.iter().map(|u| u.root.0).collect();
    let mut rb = Rebuilder {
        old: &old,
        b: IlBuilder::with_capacity(old.file, old.nodes.len(), old.edges.len()),
        inline_at: analysis.inline_at,
        drop_defs: analysis.drop_defs,
        unread: analysis.unread,
        remap: FxHashMap::default(),
        unit_root_set,
    };
    let new_root = rb.go(old.root);

    let (remap, builder) = (rb.remap, rb.b);
    crate::finalize_rebuild(old, &remap, builder, new_root)
}

#[derive(Default)]
struct Analysis {
    /// use-Var node id → RHS subtree root (old arena) to inline in its place.
    inline_at: FxHashMap<u32, NodeId>,
    /// Assign statement node ids to drop.
    drop_defs: FxHashSet<u32>,
    /// Assignments to a variable nobody reads, kept as a statement because `t = a / b` can
    /// still fail.
    unread: FxHashSet<u32>,
}

/// Analyze one cid scope (`root` is a `Func` body or the module root). Does not
/// descend into nested `Func`s; those are queued and analyzed as their own
/// scopes.
fn analyze_scope(il: &Il, interner: &Interner, root: NodeId, is_root: bool, a: &mut Analysis) {
    let mut def_var_nodes: FxHashSet<u32> = FxHashSet::default();
    let mut def_count: FxHashMap<u32, u32> = FxHashMap::default();
    let mut use_count: FxHashMap<u32, u32> = FxHashMap::default();
    let mut use_node: FxHashMap<u32, NodeId> = FxHashMap::default();
    let mut param_cids: FxHashSet<u32> = FxHashSet::default();
    let mut nested_funcs: Vec<NodeId> = Vec::new();

    // Pass A: mark def-write Var nodes (lhs of Assign) and param cids.
    crate::collect_scope(
        il,
        root,
        is_root,
        &mut def_var_nodes,
        &mut param_cids,
        &mut nested_funcs,
    );
    // Pass B: count defs/uses.
    count(
        il,
        root,
        is_root,
        &def_var_nodes,
        &mut def_count,
        &mut use_count,
        &mut use_node,
    );

    let mut captured = FxHashSet::default();
    collect_closure_writes(il, interner, root, is_root, &mut captured);
    let scope = Scope {
        interner,
        def_count,
        use_count,
        use_node,
        params: param_cids,
        captured,
    };
    find_inlines(il, root, is_root, &scope, a);

    // A nested function may read the variable, and so may another file when it is global.
    let unread = |cid: &u32| !scope.use_count.contains_key(cid) && !scope.params.contains(cid);
    if il.kind(root) == NodeKind::Func
        && nested_funcs.is_empty()
        && scope.def_count.keys().any(unread)
    {
        find_unread(il, root, &scope.use_count, &scope.params, a);
    }

    for f in nested_funcs {
        analyze_scope(il, interner, f, true, a);
    }
}

#[allow(clippy::too_many_arguments)]
fn count(
    il: &Il,
    node: NodeId,
    is_root: bool,
    def_vars: &FxHashSet<u32>,
    def_count: &mut FxHashMap<u32, u32>,
    use_count: &mut FxHashMap<u32, u32>,
    use_node: &mut FxHashMap<u32, NodeId>,
) {
    let kind = il.kind(node);
    if kind == NodeKind::Func && !is_root {
        return;
    }
    if kind == NodeKind::Var {
        if let Payload::Cid(c) = il.node(node).payload {
            if def_vars.contains(&node.0) {
                *def_count.entry(c).or_default() += 1;
            } else {
                *use_count.entry(c).or_default() += 1;
                use_node.insert(c, node);
            }
        }
    }
    for &c in il.children(node) {
        count(il, c, false, def_vars, def_count, use_count, use_node);
    }
}

/// What [`find_inlines`] knows about the variables of one scope.
struct Scope<'a> {
    interner: &'a Interner,
    def_count: FxHashMap<u32, u32>,
    use_count: FxHashMap<u32, u32>,
    use_node: FxHashMap<u32, NodeId>,
    params: FxHashSet<u32>,
    /// Variables that a closure of the scope assigns.
    captured: FxHashSet<u32>,
}

fn find_inlines(il: &Il, node: NodeId, is_root: bool, scope: &Scope, a: &mut Analysis) {
    let kind = il.kind(node);
    if kind == NodeKind::Func && !is_root {
        return;
    }
    let single_use = |&stmt: &NodeId| assigns_single_use(il, stmt, scope);
    if kind == NodeKind::Block && il.children(node).iter().any(single_use) {
        let stmts = il.children(node).to_vec();
        // Precompute, in one pass over the block, which statement each node belongs
        // to and the cids each statement writes. This turns the per-candidate
        // "find the use's statement" (was an O(stmts) subtree walk) into an O(1)
        // lookup and the hazard check into cheap set tests — without it a single
        // huge block is O(stmts² · subtree) (e.g. comfy/sd.py: 84ms → ~3ms).
        let mut owner: FxHashMap<u32, usize> = FxHashMap::default();
        let mut lazy: FxHashSet<u32> = FxHashSet::default();
        let mut writes: Vec<Writes> = Vec::with_capacity(stmts.len());
        for (idx, &s) in stmts.iter().enumerate() {
            mark_owner(il, scope.interner, s, idx, false, &mut owner, &mut lazy);
            let mut w = Writes::default();
            w.add(il, scope.interner, s, &scope.captured);
            writes.push(w);
        }
        for (idx, &s) in stmts.iter().enumerate() {
            if il.kind(s) != NodeKind::Assign {
                continue;
            }
            let kids = il.children(s);
            if kids.len() != 2 || il.kind(kids[0]) != NodeKind::Var {
                continue;
            }
            let rhs = kids[1];
            let cid = match il.node(kids[0]).payload {
                Payload::Cid(c) => c,
                _ => continue,
            };
            if scope.params.contains(&cid)
                || scope.def_count.get(&cid) != Some(&1)
                || scope.use_count.get(&cid) != Some(&1)
                || !crate::is_pure(il, rhs)
            {
                continue;
            }
            let u = match scope.use_node.get(&cid) {
                Some(&u) => u,
                None => continue,
            };
            // The single use must be UNCONDITIONALLY evaluated relative to the def: in a
            // later statement of this same block, and not inside a lambda/branch/loop where
            // it might evaluate zero times or many (which would move the RHS's `Err`/eval).
            if lazy.contains(&u.0) {
                continue;
            }
            let use_idx = match owner.get(&u.0) {
                Some(&j) if j > idx => j,
                _ => continue, // use is nested elsewhere / before — skip conservatively
            };
            // `n = p.len; if (!p) return 0; return n` reads `p` before its test.
            if can_fail(il, rhs) && (idx + 1..use_idx).any(|j| il.kind(stmts[j]) == NodeKind::If) {
                continue;
            }
            // Hazard: no intervening statement may write a variable the RHS reads, and neither
            // may another part of the expression that holds the use.
            if (idx + 1..use_idx).any(|j| writes[j].change(il, rhs))
                || effect_may_change_read(il, &stmts[idx + 1..use_idx], rhs)
            {
                continue;
            }
            let mut beside = Writes::default();
            for &part in strict_part(il, stmts[use_idx]) {
                beside.add(il, scope.interner, part, &scope.captured);
            }
            let parts = strict_part(il, stmts[use_idx]);
            if beside.change(il, rhs) || call_may_change_read(il, parts, u, rhs) {
                continue;
            }
            // `const g = a.k; g(x)` calls `a.k` without `this`, unlike `a.k(x)`.
            if js_like_lang(il.meta.lang)
                && matches!(il.kind(rhs), NodeKind::Field | NodeKind::Index)
                && calls(il, stmts[use_idx], u)
            {
                continue;
            }
            a.inline_at.insert(u.0, rhs);
            a.drop_defs.insert(s.0);
        }
    }
    for &c in il.children(node) {
        find_inlines(il, c, false, scope, a);
    }
}

/// Whether `stmt` could be inlined as far as the counts go. Few blocks hold such a statement,
/// and [`mark_owner`] walks everything below a block.
fn assigns_single_use(il: &Il, stmt: NodeId, scope: &Scope) -> bool {
    let (NodeKind::Assign, &[target, value]) = (il.kind(stmt), il.children(stmt)) else {
        return false;
    };
    let Payload::Cid(cid) = il.node(target).payload else {
        return false;
    };
    scope.def_count.get(&cid) == Some(&1)
        && scope.use_count.get(&cid) == Some(&1)
        && crate::is_pure(il, value)
}

/// Record `idx` as the owning statement for every node in `node`'s subtree, and collect into
/// `lazy` the nodes whose evaluation is CONDITIONAL or REPEATED relative to that statement —
/// a lambda body (run 0+ times), a non-condition branch of an `If`/ternary, anything under
/// a `Loop`, or anything under a `Try`. Inlining a possibly-raising temp into such a
/// position would change *when* (or whether) it evaluates, or which handler can catch its
/// `Err`: e.g. inlining `t = nodes[node_ind]` into a comprehension filter elides its `Err`
/// when the iterable is empty, while inlining a pre-`try` temp into the `try` body moves its
/// `Err` into the catch region. Such uses are skipped by the inliner.
#[allow(clippy::too_many_arguments)]
fn mark_owner(
    il: &Il,
    interner: &Interner,
    node: NodeId,
    idx: usize,
    in_lazy: bool,
    owner: &mut FxHashMap<u32, usize>,
    lazy: &mut FxHashSet<u32>,
) {
    owner.insert(node.0, idx);
    if in_lazy {
        lazy.insert(node.0);
    }
    let kind = il.kind(node);
    for (ci, &c) in il.children(node).iter().enumerate() {
        let child_lazy = in_lazy
            || kind == NodeKind::Lambda
            || kind == NodeKind::Loop
            || kind == NodeKind::Try
            || (kind == NodeKind::If && ci > 0)
            || (ci > 0 && matches!(il.node(node).payload, Payload::Op(Op::And | Op::Or)))
            // The callee writes through `&t`; it must not write through the temp's source.
            || reference_argument(il, interner, node).is_some();
        mark_owner(il, interner, c, idx, child_lazy, owner, lazy);
    }
}

/// Whether evaluating `node` may fail for some operands.
fn can_fail(il: &Il, node: NodeId) -> bool {
    matches!(il.kind(node), NodeKind::Field | NodeKind::Index)
        || may_fail(il, node)
        || il.children(node).iter().any(|&kid| can_fail(il, kid))
}

/// Whether something in `node` calls the function that `variable` holds.
fn calls(il: &Il, node: NodeId, variable: NodeId) -> bool {
    let kids = il.children(node);
    il.kind(node) == NodeKind::Call && kids.first() == Some(&variable)
        || kids.iter().any(|&kid| calls(il, kid, variable))
}

/// The part of `stmt` that runs before its own target is written and before any nested block.
fn strict_part(il: &Il, stmt: NodeId) -> &[NodeId] {
    let kids = il.children(stmt);
    match (il.kind(stmt), kids) {
        (NodeKind::Assign, [target, _]) if il.kind(*target) == NodeKind::Var => &kids[1..],
        (NodeKind::If | NodeKind::Loop | NodeKind::Try, [_, ..]) => &kids[..1],
        _ => kids,
    }
}

fn collect_closure_writes(
    il: &Il,
    interner: &Interner,
    node: NodeId,
    is_root: bool,
    out: &mut FxHashSet<u32>,
) {
    match il.kind(node) {
        NodeKind::Func if !is_root => return,
        NodeKind::Lambda => closure_writes(il, interner, node, out),
        _ => out.extend(stored_references(il, interner, node)),
    }
    for &c in il.children(node) {
        collect_closure_writes(il, interner, c, false, out);
    }
}

fn find_unread(
    il: &Il,
    node: NodeId,
    use_count: &FxHashMap<u32, u32>,
    params: &FxHashSet<u32>,
    a: &mut Analysis,
) {
    if let (NodeKind::Assign, &[target, value]) = (il.kind(node), il.children(node)) {
        if let (NodeKind::Var, Payload::Cid(cid)) = (il.kind(target), il.node(target).payload) {
            let read = use_count.contains_key(&cid) || params.contains(&cid);
            if !read && crate::is_pure(il, value) && may_fail(il, value) {
                a.unread.insert(node.0);
            }
        }
    }
    for &child in il.children(node) {
        find_unread(il, child, use_count, params, a);
    }
}

struct Rebuilder<'a> {
    old: &'a Il,
    b: IlBuilder,
    inline_at: FxHashMap<u32, NodeId>,
    drop_defs: FxHashSet<u32>,
    unread: FxHashSet<u32>,
    remap: FxHashMap<u32, NodeId>,
    unit_root_set: FxHashSet<u32>,
}

impl Rebuilder<'_> {
    fn go(&mut self, old_id: NodeId) -> NodeId {
        // Substitute an inlinable use with its RHS (rebuilt recursively → chains).
        if let Some(&rhs) = self.inline_at.get(&old_id.0) {
            return self.go(rhs);
        }
        let new_id = match self.old.kind(old_id) {
            NodeKind::Block => self.block(old_id),
            _ => self.generic(old_id),
        };
        if self.unit_root_set.contains(&old_id.0) {
            self.remap.insert(old_id.0, new_id);
        }
        new_id
    }

    fn block(&mut self, old_id: NodeId) -> NodeId {
        let span = self.old.node(old_id).span;
        let child_count = self.old.children(old_id).len();
        let mut kids = Vec::with_capacity(child_count);
        for idx in 0..child_count {
            let s = self.old.children(old_id)[idx];
            if self.drop_defs.contains(&s.0) {
                continue;
            }
            if self.unread.contains(&s.0) {
                let value = self.go(self.old.children(s)[1]);
                let span = self.old.node(s).span;
                kids.push(
                    self.b
                        .add(NodeKind::ExprStmt, Payload::None, span, &[value]),
                );
                continue;
            }
            kids.push(self.go(s));
        }
        self.b.add(NodeKind::Block, Payload::None, span, &kids)
    }

    crate::rebuild_generic!();
}

#[cfg(test)]
mod tests {
    use super::*;
    use nose_il::{FileId, FileMeta, Lang, Op, Span};

    fn test_file_meta() -> FileMeta {
        FileMeta {
            path: "dataflow-test".into(),
            lang: Lang::Python,
        }
    }

    #[test]
    fn does_not_inline_pre_try_temp_into_try_body() {
        let sp = Span::synthetic(FileId(0));
        let mut b = IlBuilder::new(FileId(0));
        let param = b.add(NodeKind::Param, Payload::Cid(0), sp, &[]);
        let tmp_lhs = b.add(NodeKind::Var, Payload::Cid(1), sp, &[]);
        let one = b.add(NodeKind::Lit, Payload::LitInt(1), sp, &[]);
        let x = b.add(NodeKind::Var, Payload::Cid(0), sp, &[]);
        let div = b.add(NodeKind::BinOp, Payload::Op(Op::Div), sp, &[one, x]);
        let assign = b.add(NodeKind::Assign, Payload::None, sp, &[tmp_lhs, div]);
        let tmp_use = b.add(NodeKind::Var, Payload::Cid(1), sp, &[]);
        let body_ret = b.add(NodeKind::Return, Payload::None, sp, &[tmp_use]);
        let body = b.add(NodeKind::Block, Payload::None, sp, &[body_ret]);
        let seven = b.add(NodeKind::Lit, Payload::LitInt(7), sp, &[]);
        let handler_ret = b.add(NodeKind::Return, Payload::None, sp, &[seven]);
        let handler = b.add(NodeKind::Block, Payload::None, sp, &[handler_ret]);
        let try_node = b.add(NodeKind::Try, Payload::None, sp, &[body, handler]);
        let block = b.add(NodeKind::Block, Payload::None, sp, &[assign, try_node]);
        let func = b.add(NodeKind::Func, Payload::None, sp, &[param, block]);
        let il = b.finish(func, test_file_meta(), Vec::new(), Vec::new());

        let out = run(il, &Interner::new());
        let func_children = out.children(out.root);
        let outer_block = *func_children.last().expect("function body");
        let outer_stmts = out.children(outer_block);
        assert_eq!(outer_stmts.len(), 2);
        assert_eq!(out.kind(outer_stmts[0]), NodeKind::Assign);
        assert_eq!(out.kind(outer_stmts[1]), NodeKind::Try);
    }

    #[test]
    fn still_inlines_temp_within_same_try_body_block() {
        let sp = Span::synthetic(FileId(0));
        let mut b = IlBuilder::new(FileId(0));
        let param = b.add(NodeKind::Param, Payload::Cid(0), sp, &[]);
        let tmp_lhs = b.add(NodeKind::Var, Payload::Cid(1), sp, &[]);
        let one = b.add(NodeKind::Lit, Payload::LitInt(1), sp, &[]);
        let x = b.add(NodeKind::Var, Payload::Cid(0), sp, &[]);
        let add = b.add(NodeKind::BinOp, Payload::Op(Op::Add), sp, &[one, x]);
        let assign = b.add(NodeKind::Assign, Payload::None, sp, &[tmp_lhs, add]);
        let tmp_use = b.add(NodeKind::Var, Payload::Cid(1), sp, &[]);
        let body_ret = b.add(NodeKind::Return, Payload::None, sp, &[tmp_use]);
        let body = b.add(NodeKind::Block, Payload::None, sp, &[assign, body_ret]);
        let seven = b.add(NodeKind::Lit, Payload::LitInt(7), sp, &[]);
        let handler_ret = b.add(NodeKind::Return, Payload::None, sp, &[seven]);
        let handler = b.add(NodeKind::Block, Payload::None, sp, &[handler_ret]);
        let try_node = b.add(NodeKind::Try, Payload::None, sp, &[body, handler]);
        let block = b.add(NodeKind::Block, Payload::None, sp, &[try_node]);
        let func = b.add(NodeKind::Func, Payload::None, sp, &[param, block]);
        let il = b.finish(func, test_file_meta(), Vec::new(), Vec::new());

        let out = run(il, &Interner::new());
        let outer_block = *out.children(out.root).last().expect("function body");
        let try_node = out.children(outer_block)[0];
        let try_body = out.children(try_node)[0];
        let body_stmts = out.children(try_body);
        assert_eq!(body_stmts.len(), 1);
        assert_eq!(out.kind(body_stmts[0]), NodeKind::Return);
    }
}
