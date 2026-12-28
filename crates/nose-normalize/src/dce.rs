//! Dead-code elimination.
//!
//! - **dead-assignment**: an `Assign` to a variable that is never read in its
//!   function scope is dropped (or, if its RHS has effects, reduced to an
//!   `ExprStmt` of the RHS so the effect survives). Clones that differ only by an
//!   unused/debug temporary thereby converge.
//! - **unreachable code**: statements after a `Return`/`Throw`/`Break`/`Continue`
//!   in the same block are dropped.
//!
//! Use-counts are scoped per function (cids reset at `Func`). A deterministic
//! rebuild; unit roots are remapped.

use nose_il::{Il, IlBuilder, NodeId, NodeKind, Payload};
use rustc_hash::{FxHashMap, FxHashSet};

pub(crate) fn run(old: Il) -> Il {
    // drop[assign node id] = rhs_is_pure (pure → drop entirely; else → ExprStmt)
    let mut drop: FxHashMap<u32, bool> = FxHashMap::default();
    analyze_scope(&old, old.root, &mut drop);

    let unit_root_set: FxHashSet<u32> = old.units.iter().map(|u| u.root.0).collect();
    let mut rb = Rebuilder {
        old: &old,
        b: IlBuilder::with_capacity(old.file, old.nodes.len(), old.edges.len()),
        drop,
        remap: FxHashMap::default(),
        unit_root_set,
    };
    let new_root = rb.go(old.root);
    let (remap, builder) = (rb.remap, rb.b);
    crate::finalize_rebuild(old, &remap, builder, new_root)
}

fn analyze_scope(il: &Il, root: NodeId, drop: &mut FxHashMap<u32, bool>) {
    let mut params: FxHashSet<u32> = FxHashSet::default();
    let mut def_vars: FxHashSet<u32> = FxHashSet::default();
    let mut nested: Vec<NodeId> = Vec::new();
    crate::collect_scope(il, root, &mut def_vars, &mut params, &mut nested);
    let mut read: FxHashSet<u32> = il
        .below_in_scope(root)
        .filter(|node| !def_vars.contains(&node.0))
        .filter_map(|node| il.var_cid(node))
        .collect();

    for &inner in &nested {
        read.extend(il.captures_of(inner).map(|it| it.cid));
    }

    // Drop-eligible: an Assign whose lhs cid is never read and is not a param.
    for node in il.below_in_scope(root) {
        if let Some((cid, value)) = il.assigned_variable(node) {
            if !read.contains(&cid) && !params.contains(&cid) {
                drop.insert(node.0, crate::is_pure(il, value));
            }
        }
    }

    for f in nested {
        analyze_scope(il, f, drop);
    }
}

struct Rebuilder<'a> {
    old: &'a Il,
    b: IlBuilder,
    drop: FxHashMap<u32, bool>,
    remap: FxHashMap<u32, NodeId>,
    unit_root_set: FxHashSet<u32>,
}

impl Rebuilder<'_> {
    fn go(&mut self, old_id: NodeId) -> NodeId {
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
        let mut out = Vec::with_capacity(child_count);
        for idx in 0..child_count {
            let s = self.old.children(old_id)[idx];
            // dead assignment → drop, or keep only its effectful RHS
            if let Some(&pure) = self.drop.get(&s.0) {
                if !pure {
                    let rhs = self.old.children(s)[1];
                    let r = self.go(rhs);
                    let sp = self.old.node(s).span;
                    out.push(self.b.add(NodeKind::ExprStmt, Payload::None, sp, &[r]));
                }
                continue;
            }
            let kind = self.old.kind(s);
            out.push(self.go(s));
            if crate::is_terminator(kind) {
                break; // unreachable code after a terminator
            }
        }
        self.b.add(NodeKind::Block, Payload::None, span, &out)
    }

    crate::rebuild_generic!();
}
