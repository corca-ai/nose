//! Reads of a member of something that may be null.
//!
//! `return p == null ? 0 : p.x` never fails, unlike `x = p.x; return p == null ? 0 : x`. Only
//! what the function itself asks for null counts: it says that the null can come.

use super::*;
use crate::value_graph::inside::Inside;

/// `p.x`, or the length of `p`.
pub(in crate::value_graph) fn reads_member(il: &Il, node: NodeId) -> bool {
    let length = il.node(node).payload == Payload::Builtin(Builtin::Len);
    (length || il.kind(node) == NodeKind::Field) && !il.children(node).is_empty()
}

/// Give `found` what `node` itself asks for null.
pub(in crate::value_graph) fn asked_for_null(il: &Il, node: NodeId, mut found: impl FnMut(NodeId)) {
    let is_null = |node: NodeId| il.node(node).payload == Payload::Lit(LitClass::Null);
    let kids = il.children(node);
    let asked = match (il.kind(node), il.node(node).payload, kids) {
        (NodeKind::BinOp, Payload::Op(Op::And | Op::Or), _) => kids,
        (NodeKind::BinOp, _, &[left, right]) => match (is_null(left), is_null(right)) {
            (_, true) => &kids[..1],
            (true, false) => &kids[1..],
            _ => &[],
        },
        (NodeKind::If, _, [_, ..])
        | (NodeKind::Loop, Payload::Loop(LoopKind::While), [_, ..])
        | (NodeKind::UnOp, Payload::Op(Op::Not), [_])
        | (
            NodeKind::Call,
            Payload::Builtin(Builtin::IsNull | Builtin::IsNotNull | Builtin::ValueOrDefault),
            [_, ..],
        ) => &kids[..1],
        _ => &[],
    };
    for &node in asked {
        let kind = il.kind(node);
        if matches!(kind, NodeKind::Var | NodeKind::Field | NodeKind::Index) {
            found(node);
        }
    }
}

impl Builder<'_> {
    pub(super) fn reads_nullable(&mut self, expr: NodeId) -> bool {
        // These languages do not let the code read a member of what may be null.
        if matches!(self.il.meta.lang, Lang::Rust | Lang::Swift)
            || !self.inside(expr).has(Inside::MEMBER)
        {
            return false;
        }
        self.nodes_run_by(expr)
            .any(|node| reads_member(self.il, node) && self.is_nullable(self.il.children(node)[0]))
    }

    pub(super) fn is_nullable(&mut self, node: NodeId) -> bool {
        if self.calls.nullable.is_none() {
            self.calls.nullable = Some(self.asked_in_unit());
        }
        let asked = self.calls.nullable.iter();
        let mut asked = asked.filter(|asked| !asked.is_empty());
        asked.any(|asked| asked.contains(&self.subtree_hash(node)))
    }

    fn asked_in_unit(&self) -> FxHashSet<u64> {
        let mut asked = FxHashSet::default();
        let has_none = |node| !self.inside(node).has(Inside::NULL_QUESTION);
        if let Some(root) = self.unit_root {
            for node in self.il.below_except(root, has_none) {
                asked_for_null(self.il, node, |node| {
                    asked.insert(self.subtree_hash(node));
                });
            }
        }
        asked
    }
}
