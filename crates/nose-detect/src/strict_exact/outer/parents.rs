//! What `super` is in a method of a Python class.
use super::*;

/// A hash of the parents of the class around `method`, if classes with the same parents have the
/// same `super` everywhere in the file.
pub(super) fn parents(il: &Il, facts: &StrictFacts, method: NodeId) -> Option<u64> {
    if il.meta.lang != Lang::Python {
        return None;
    }
    let class = facts.outer.scope_of(il, method)?;
    // A name of a function around the class could be anything.
    if facts.outer.scope_of(il, class) != Some(il.root) {
        return None;
    }
    // The node of the class starts at its first statement.
    let source = il.source.as_deref()?.bytes();
    let before = source.get(..il.node(class).span.start_byte as usize)?;
    let start = memchr::memmem::rfind(before, b"\nclass ").map_or(0, |at| at + 1);
    let head = std::str::from_utf8(&before[start..]).ok()?;
    let (head, documentation) = head.strip_prefix("class ")?.split_once(':')?;
    let quotes = ["\"\"\"", "'''"].map(|quote| documentation.matches(quote).count());
    if quotes.iter().any(|count| count % 2 != 0) {
        return None;
    }
    let (_, list) = head.split_once('(')?;
    let list = list.trim_end().strip_suffix(')')?;
    // `class A(b(C)[D])` or a comment may say more than names do.
    let is_plain = |c: char| c.is_alphanumeric() || "_., \n=".contains(c);
    let scope = il.name_scopes.first()?;
    let is_defined_again =
        |(_, word): (usize, &str)| scope.definitions(stable_symbol_hash(word)).len() > 1;
    if !list.chars().all(is_plain) || same_source::words(list).any(is_defined_again) {
        return None;
    }
    let words = list.split_whitespace();
    Some(words.fold(1, |hash, word| {
        nose_il::unread_hash(hash, stable_symbol_hash(word))
    }))
}
