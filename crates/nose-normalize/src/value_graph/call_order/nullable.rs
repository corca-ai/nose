//! Reads of a member of something that may be null.
//!
//! `return p == null ? 0 : p.x` never fails, unlike `x = p.x; return p == null ? 0 : x`. Only
//! what the function itself asks for null counts: it says that the null can come.

use super::*;

impl<'a> Builder<'a> {
    /// `p.x`, or the length of `p`.
    pub(super) fn reads_member(&self, node: NodeId) -> bool {
        let length = self.il.node(node).payload == Payload::Builtin(Builtin::Len);
        length && !self.il.children(node).is_empty()
            || self.il.kind(node) == NodeKind::Field && !self.il.children(node).is_empty()
    }

    pub(super) fn reads_nullable(&mut self, expr: NodeId) -> bool {
        // These languages do not let the code read a member of what may be null.
        if matches!(self.il.meta.lang, Lang::Rust | Lang::Swift) {
            return false;
        }
        let mut nodes = vec![expr];
        while let Some(node) = nodes.pop() {
            if self.il.kind(node) == NodeKind::Lambda {
                continue;
            }
            if self.reads_member(node) && self.is_nullable(self.il.children(node)[0]) {
                return true;
            }
            nodes.extend(self.il.children(node));
        }
        false
    }

    pub(super) fn is_nullable(&mut self, node: NodeId) -> bool {
        if self.calls.nullable.is_none() {
            let asked = self.asked_for_null();
            self.calls.nullable = Some(asked);
        }
        if self
            .calls
            .nullable
            .as_ref()
            .is_some_and(FxHashSet::is_empty)
        {
            return false;
        }
        let hash = self.subtree_hash(node);
        self.calls
            .nullable
            .as_ref()
            .is_some_and(|it| it.contains(&hash))
    }

    fn asked_for_null(&mut self) -> FxHashSet<u64> {
        let mut asked = Vec::new();
        let mut nodes: Vec<NodeId> = self.unit_root.into_iter().collect();
        while let Some(node) = nodes.pop() {
            let kids = self.il.children(node);
            nodes.extend(kids);
            match (self.il.kind(node), self.il.node(node).payload, kids) {
                (NodeKind::If, _, [test, ..]) => asked.push(*test),
                (NodeKind::Loop, Payload::Loop(LoopKind::While), [test, ..]) => asked.push(*test),
                (NodeKind::UnOp, Payload::Op(Op::Not), [test]) => asked.push(*test),
                (NodeKind::BinOp, Payload::Op(Op::And | Op::Or), _) => asked.extend(kids),
                (NodeKind::BinOp, _, &[left, right]) => {
                    if self.source_node_is_null(right) {
                        asked.push(left);
                    } else if self.source_node_is_null(left) {
                        asked.push(right);
                    }
                }
                (
                    NodeKind::Call,
                    Payload::Builtin(
                        Builtin::IsNull | Builtin::IsNotNull | Builtin::ValueOrDefault,
                    ),
                    [value, ..],
                ) => asked.push(*value),
                _ => {}
            }
        }
        asked.retain(|&node| {
            matches!(
                self.il.kind(node),
                NodeKind::Var | NodeKind::Field | NodeKind::Index
            )
        });
        asked
            .into_iter()
            .map(|node| self.subtree_hash(node))
            .collect()
    }
}
