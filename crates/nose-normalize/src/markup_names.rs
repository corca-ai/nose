//! Markup in code, such as JSX, which holds the expressions in it as text.
use nose_il::{Il, Interner, NodeId, NodeKind};

/// Whether `markup` reads variables: `{x}`, `a={x}` and `<Component>`. The IL has no node for them.
pub fn markup_reads_names(il: &Il, interner: &Interner, markup: NodeId) -> bool {
    il.below(markup).any(|node| {
        let text = il.name_text(node, interner);
        match il.kind(node) {
            NodeKind::HtmlControl => true,
            NodeKind::HtmlElement => {
                text.contains('.') || text.starts_with(|c: char| c.is_ascii_uppercase())
            }
            _ => text.contains('{'),
        }
    })
}
