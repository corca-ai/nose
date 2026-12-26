use super::is_comment;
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
