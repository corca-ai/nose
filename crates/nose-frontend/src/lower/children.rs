use super::{is_comment, Lowering};
use nose_il::{NodeId, NodeKind, Payload};
use tree_sitter::Node as TsNode;

/// The first named child that is not a comment. `named_child(0)` returns a comment written
/// before the operand (`(/* total */ a + b)`), which would replace the expression.
pub(crate) fn first_named_non_comment(node: TsNode) -> Option<TsNode> {
    // A cursor allocates, and mostly the first child is the one.
    let first = node.named_child(0)?;
    if !is_comment(first) {
        return Some(first);
    }
    let mut cursor = node.walk();
    let first = node
        .named_children(&mut cursor)
        .find(|&child| !is_comment(child));
    first
}

/// The last named child that is not a comment.
pub(crate) fn last_named_non_comment(node: TsNode) -> Option<TsNode> {
    let mut cursor = node.walk();
    let last = node
        .named_children(&mut cursor)
        .filter(|&child| !is_comment(child))
        .last();
    last
}

/// The expression inside `node`, such as a pair of parentheses, which means nothing itself.
pub(crate) fn inner(
    lo: &mut Lowering,
    node: TsNode,
    lower_expr: impl FnOnce(&mut Lowering, TsNode) -> NodeId,
) -> NodeId {
    match first_named_non_comment(node) {
        Some(inner) => lower_expr(lo, inner),
        None => lo.empty_block(lo.span(node)),
    }
}

/// `return` or `throw`, with its value if it has one.
pub(crate) fn exit(
    lo: &mut Lowering,
    node: TsNode,
    kind: NodeKind,
    lower_expr: impl FnOnce(&mut Lowering, TsNode) -> NodeId,
) -> NodeId {
    let value = first_named_non_comment(node).map(|value| lower_expr(lo, value));
    lo.add(kind, Payload::None, lo.span(node), value.as_slice())
}

/// All expressions in `node`, one after the other.
pub(crate) fn sequence(
    lo: &mut Lowering,
    node: TsNode,
    mut lower_expr: impl FnMut(&mut Lowering, TsNode) -> NodeId,
) -> NodeId {
    let kids = Lowering::named_children(node).into_iter();
    let kids = kids.map(|kid| lower_expr(lo, kid)).collect::<Vec<_>>();
    lo.add(NodeKind::Seq, Payload::None, lo.span(node), &kids)
}
