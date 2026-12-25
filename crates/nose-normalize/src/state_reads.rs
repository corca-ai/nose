//! Expressions without effects whose place in the program still matters: they read state that
//! a later statement may change, or they can fail.

use nose_il::{Il, Lang, NodeId, NodeKind, Op, Payload};

/// Whether moving `read` past `between` could change what it returns.
pub(crate) fn effect_may_change_read(il: &Il, between: &[NodeId], read: NodeId) -> bool {
    reads_state(il, read) && between.iter().any(|&stmt| has_effect(il, stmt))
}

fn reads_state(il: &Il, node: NodeId) -> bool {
    reads_own_state(il, node) || any_child(il, node, reads_state)
}

/// Whether `node` reads state, not counting its operands.
pub(crate) fn reads_own_state(il: &Il, node: NodeId) -> bool {
    let membership = matches!(il.node(node).payload, Payload::Op(Op::In));
    // A name without a number is a variable from outside.
    let outer = il.kind(node) == NodeKind::Var && matches!(il.node(node).payload, Payload::Name(_));
    membership || outer || matches!(il.kind(node), NodeKind::Field | NodeKind::Index)
}

fn has_effect(il: &Il, node: NodeId) -> bool {
    let stores = |target: &NodeId| il.kind(*target) != NodeKind::Var;
    match il.kind(node) {
        NodeKind::Func | NodeKind::Lambda => false,
        NodeKind::ExprStmt => true,
        NodeKind::Call if is_unknown_call(il, node) => true,
        NodeKind::Assign if il.children(node).first().is_some_and(stores) => true,
        _ => any_child(il, node, has_effect),
    }
}

pub(crate) fn is_unknown_call(il: &Il, node: NodeId) -> bool {
    il.kind(node) == NodeKind::Call && !matches!(il.node(node).payload, Payload::Builtin(_))
}

/// Whether evaluating `parts` in order runs a call before it comes to `place`, which could change
/// what `read` returns there.
pub(crate) fn call_may_change_read(il: &Il, parts: &[NodeId], place: NodeId, read: NodeId) -> bool {
    fn reaches(il: &Il, node: NodeId, place: NodeId, called: &mut bool) -> bool {
        if node == place {
            return true;
        }
        let mut parts = il.children(node).iter();
        if parts.any(|&part| reaches(il, part, place, called)) {
            return true;
        }
        *called |= is_unknown_call(il, node);
        false
    }
    let mut called = false;
    reads_state(il, read)
        && parts
            .iter()
            .any(|&part| reaches(il, part, place, &mut called))
        && called
}

/// Whether evaluating `node`, whose value nobody reads, can still raise an error: `xs[i]`
/// past the end, `a / b` by zero.
pub(crate) fn may_fail(il: &Il, node: NodeId) -> bool {
    let checked = matches!(
        il.meta.lang,
        Lang::Python | Lang::Go | Lang::Java | Lang::Rust | Lang::Swift
    );
    let fails = match (il.kind(node), il.node(node).payload) {
        (NodeKind::Lambda, _) => return false,
        (NodeKind::Index, _) => checked,
        (
            NodeKind::BinOp,
            Payload::Op(Op::Div | Op::TrueDiv | Op::Mod | Op::FloorDiv | Op::FloorMod),
        ) => {
            (checked || il.meta.lang == Lang::Ruby)
                && !il
                    .children(node)
                    .last()
                    .is_some_and(|&v| is_nonzero_literal(il, v))
        }
        _ => false,
    };
    fails || any_child(il, node, may_fail)
}

fn is_nonzero_literal(il: &Il, node: NodeId) -> bool {
    match il.node(node).payload {
        Payload::LitInt(value) => value != 0,
        Payload::LitFloat(_) => true,
        _ => false,
    }
}

fn any_child(il: &Il, node: NodeId, test: fn(&Il, NodeId) -> bool) -> bool {
    il.children(node).iter().any(|&child| test(il, child))
}
