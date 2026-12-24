//! Expressions without effects whose place in the program still matters: they read state that
//! a later statement may change, or they can fail.

use nose_il::{Il, Lang, NodeId, NodeKind, Op, Payload};

/// Whether moving `read` past `between` could change what it returns.
pub(crate) fn effect_may_change_read(il: &Il, between: &[NodeId], read: NodeId) -> bool {
    reads_state(il, read) && between.iter().any(|&stmt| has_effect(il, stmt))
}

fn reads_state(il: &Il, node: NodeId) -> bool {
    let membership = matches!(il.node(node).payload, Payload::Op(Op::In));
    membership
        || matches!(il.kind(node), NodeKind::Field | NodeKind::Index)
        || any_child(il, node, reads_state)
}

/// Calls whose result is used are left out, like in the value graph.
fn has_effect(il: &Il, node: NodeId) -> bool {
    let stores = |target: &NodeId| il.kind(*target) != NodeKind::Var;
    match il.kind(node) {
        NodeKind::Func | NodeKind::Lambda => false,
        NodeKind::ExprStmt => true,
        NodeKind::Assign => il.children(node).first().is_some_and(stores),
        _ => any_child(il, node, has_effect),
    }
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
