//! Names in the source that the IL leaves out: a type in `(File) x` or the body of an anonymous class.
use super::*;
use nose_il::{scopes_around, DefinitionKind, UnreadKind};

/// Such names in the body of `root` that the file gives a meaning. The types of the parameters and of
/// the result, and the name of a constructor, are up to the caller.
pub(super) fn of(il: &Il, root: NodeId) -> impl Iterator<Item = String> + '_ {
    let body = il.children(root).last().copied().unwrap_or(root);
    let span = il.node(body).span;
    let first = il
        .unread
        .partition_point(|piece| piece.start_byte < span.start_byte);
    let pieces = il.unread[first..].iter();
    let pieces = pieces.take_while(move |piece| piece.start_byte < span.end_byte);
    pieces.filter_map(move |piece| {
        let range = (piece.start_byte, piece.start_byte);
        let mut around = scopes_around(&il.name_scopes, range);
        let (scope, found) =
            around.find_map(|scope| Some((scope, scope.definitions(piece.text).first()?)))?;
        // What the function itself defines is part of its source.
        if scope.start >= span.start_byte {
            return None;
        }
        let is_type = matches!(
            found.kind,
            DefinitionKind::Type(_) | DefinitionKind::Import(_)
        );
        match piece.kind {
            UnreadKind::Meaning => {}
            UnreadKind::Assumed if is_type => {}
            _ => return None,
        }
        let source = il.source.as_deref()?.bytes();
        let text = source.get(piece.start_byte as usize..span.end_byte as usize)?;
        let is_word = |byte: &u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$');
        let end = text.iter().position(|byte| !is_word(byte));
        let word = std::str::from_utf8(&text[..end.unwrap_or(text.len())]).ok()?;
        (stable_symbol_hash(word) == piece.text).then(|| word.to_string())
    })
}
