//! Functions whose calls can count with what they return.
use super::control::branch_returns;
use super::*;

/// Body-size ceiling (IL nodes) for an inline candidate — keeps per-call-site re-evaluation
/// bounded; helpers worth inlining are small.
pub(super) const INLINE_MAX_BODY_NODES: u32 = 320;

/// Whether a call of the function at `root` counts with what the function does. Any other call
/// says no more than the name.
pub fn is_pure_callable(il: &Il, root: NodeId) -> bool {
    pure_callable_body(il, root, &mut Vec::new()).is_some()
}

pub(super) fn pure_callable_body(
    il: &Il,
    root: NodeId,
    required: &mut Vec<Symbol>,
) -> Option<NodeId> {
    let &body = il.children(root).last()?;
    let mut budget = INLINE_MAX_BODY_NODES;
    // The value has to come from an explicit return on every path.
    let is_pure = pure_callable_walk(il, root, body, required, &mut budget);
    (is_pure && branch_returns(il, body)).then_some(body)
}

pub(super) fn pure_callable_walk(
    il: &Il,
    root: NodeId,
    node: NodeId,
    required: &mut Vec<Symbol>,
    budget: &mut u32,
) -> bool {
    if *budget == 0 {
        return false;
    }
    *budget -= 1;
    match il.kind(node) {
        NodeKind::Raw | NodeKind::Try | NodeKind::Throw | NodeKind::Break => false,
        NodeKind::Func if node != root => false,
        NodeKind::Var => {
            if let Payload::Name(name) = il.node(node).payload {
                required.push(name);
            }
            true
        }
        _ => {
            let mut kids = il.children(node).iter();
            kids.all(|&kid| pure_callable_walk(il, root, kid, required, budget))
        }
    }
}
