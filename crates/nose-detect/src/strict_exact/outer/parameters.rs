//! Parameters that are more than a name.
use super::*;

/// A hash of the parameters with a default or a marker such as `*rest`, 0 if there are none. The
/// values do not tell them from plain ones.
pub(super) fn parameter_forms(il: &Il, interner: &Interner, root: NodeId) -> Option<u64> {
    let mut hash = 0;
    for (at, &param) in il.children(root).iter().enumerate() {
        let is_marked = il.kind(param) == NodeKind::Param && !il.children(param).is_empty();
        if !is_marked {
            continue;
        }
        let is_known = il.children(param).iter().all(|&marker| {
            let tag = match il.node(marker).payload {
                Payload::Name(tag) if il.kind(marker) == NodeKind::Raw => interner.resolve(tag),
                _ => "",
            };
            matches!(
                tag,
                "js_default_parameter"
                    | "js_rest_parameter"
                    | "ruby_non_plain_parameter"
                    | "ruby_splat_parameter"
            )
        });
        let span = il.node(param).span;
        let source = il.source.as_deref()?.bytes();
        let text = source.get(span.start_byte as usize..span.end_byte as usize)?;
        if !is_known {
            return None;
        }
        let text = String::from_utf8_lossy(text);
        for word in text.split_whitespace() {
            hash = nose_il::unread_hash(hash, stable_symbol_hash(word));
        }
        hash = nose_il::unread_hash(hash, at as u64 + 1);
    }
    Some(hash)
}
