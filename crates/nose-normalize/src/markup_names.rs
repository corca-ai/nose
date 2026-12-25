//! Markup in code, such as JSX, which holds the expressions in it as text.
use nose_il::{Il, Interner, NodeId, NodeKind, Payload};

/// Whether `markup` reads variables: `{x}`, `a={x}` and `<Component>`. The IL has no node for them.
pub fn markup_reads_names(il: &Il, interner: &Interner, markup: NodeId) -> bool {
    let mut stack = vec![markup];
    while let Some(node) = stack.pop() {
        let text = match il.node(node).payload {
            Payload::Name(name) => interner.resolve(name),
            _ => "",
        };
        let reads = match il.kind(node) {
            NodeKind::HtmlControl => true,
            NodeKind::HtmlElement => {
                text.contains('.') || text.starts_with(|c: char| c.is_ascii_uppercase())
            }
            _ => text.contains('{'),
        };
        if reads {
            return true;
        }
        stack.extend(il.children(node));
    }
    false
}
