//! Which operands of one operator may trade places.
//!
//! `log(a) > log(b)` and `log(b) < log(a)` have equal values, but they run the two calls in a
//! different order. Sorting or mirroring operands must keep that order when it can be observed.

use nose_il::{Builtin, Il, NodeId, NodeKind, Op, Payload};

/// Whether evaluating `operands` in another order gives the same values and effects: at most
/// one of them has an effect, and then no other one can observe it.
pub(super) fn any_order(il: &Il, operands: &[NodeId]) -> bool {
    let mut effectful = operands.iter().filter(|&&n| has_effect(il, n));
    let Some(first) = effectful.next() else {
        return true;
    };
    effectful.next().is_none()
        && operands
            .iter()
            .all(|n| n == first || !observes_effects(il, *n))
}

fn has_effect(il: &Il, node: NodeId) -> bool {
    match (il.kind(node), il.node(node).payload) {
        (NodeKind::Call, Payload::Builtin(Builtin::Print | Builtin::Append)) => true,
        (NodeKind::Call, Payload::Builtin(_)) => children_any(il, node, has_effect),
        (NodeKind::Call | NodeKind::Assign | NodeKind::Throw | NodeKind::Raw, _) => true,
        _ => children_any(il, node, has_effect),
    }
}

/// Whether an effect that runs before instead of after `node` can change its outcome: it reads
/// memory, or it can raise.
fn observes_effects(il: &Il, node: NodeId) -> bool {
    match (il.kind(node), il.node(node).payload) {
        (NodeKind::Lit | NodeKind::Var, _) => false,
        (
            NodeKind::BinOp,
            Payload::Op(Op::Div | Op::TrueDiv | Op::FloorDiv | Op::Mod | Op::FloorMod),
        ) => true,
        (NodeKind::BinOp | NodeKind::UnOp, _) => children_any(il, node, observes_effects),
        _ => true,
    }
}

fn children_any(il: &Il, node: NodeId, holds: fn(&Il, NodeId) -> bool) -> bool {
    il.children(node).iter().any(|&child| holds(il, child))
}
