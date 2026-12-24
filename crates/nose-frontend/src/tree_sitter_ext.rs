use tree_sitter::Node;

pub(crate) fn child_at(node: Node<'_>, index: usize) -> Option<Node<'_>> {
    node.child(index.try_into().ok()?)
}
