//! Functions with the same source in the same scope do the same, whatever the source means.
use super::*;

/// Words that stand for the function itself, its place, or a variable that it keeps to itself.
fn is_own(lang: Lang, word: &str, before: &str, after: &str) -> bool {
    match word {
        "__LINE__"
        | "__COUNTER__"
        | "__func__"
        | "__FUNCTION__"
        | "__PRETTY_FUNCTION__"
        | "__method__"
        | "__callee__" => true,
        "line" | "column" | "function" => before.ends_with('#') || after.starts_with('!'),
        // `arguments.callee` is the function itself.
        "callee" => before.ends_with("arguments."),
        "super" => lang == Lang::Ruby,
        // Not the lifetime.
        "static" => !before.ends_with('\''),
        _ => false,
    }
}

/// A hash of the source of `root` without its `name`, or `None` if a copy could do something else.
pub(super) fn digest(
    il: &Il,
    root: NodeId,
    name: Option<&str>,
    is_redefined: impl Fn(&str) -> bool,
) -> Option<u64> {
    let lang = il.meta.lang;
    // The file may be far longer than the function, so only the part in question becomes text.
    let source = il.source.as_deref().filter(|source| source.is_text())?;
    let source = source.bytes();
    let span = il.node(root).span;
    let text = source.get(span.start_byte as usize..span.end_byte as usize)?;
    let text = std::str::from_utf8(text).ok()?;
    // `def self.empty?`
    let name = name.map(|name| name.trim_end_matches(['?', '!', '=']));
    let named = |(at, word): &(usize, &str)| {
        let before = text[..*at].trim_end_matches("self.");
        Some(*word) == name && !before.ends_with('.')
    };
    let own = words(text).find(named);
    // `static` before the name is about access or the type, and equal in both.
    let inside = own.map_or(0, |(at, word)| at + word.len());
    let refused = words(text).any(|(at, word)| {
        is_redefined(word)
            || (word != "static" || at > inside)
                && is_own(lang, word, &text[..at], &text[at + word.len()..])
    });
    if refused {
        return None;
    }
    const SAME_SOURCE: u64 = 0x5A3E_50CE;
    let mut hash = SAME_SOURCE;
    let (head, tail) = own.map_or((text, ""), |(at, word)| {
        (&text[..at], &text[at + word.len()..])
    });
    let before = attributes(lang, &source[..span.start_byte as usize]);
    for part in before.into_iter().chain([head, tail]) {
        hash = nose_il::unread_hash(hash, stable_symbol_hash(part));
    }
    Some(hash)
}

/// The words of `text` and where they start.
fn words(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let words = text.split(|c: char| !c.is_alphanumeric() && c != '_');
    let words = words.filter(|word| !word.is_empty());
    words.map(|word| (word.as_ptr() as usize - text.as_ptr() as usize, word))
}

/// The lines right before a function that belong to it, such as `#[test]` or `@cached`.
fn attributes(lang: Lang, before: &[u8]) -> Vec<&str> {
    let lines = before.rsplit(|&byte| byte == b'\n');
    let mut lines = lines.map(|line| std::str::from_utf8(line).unwrap_or(""));
    let same_line = lines.next().unwrap_or("").trim();
    let above = lines
        .map(str::trim)
        .take_while(|line| !line.is_empty() && !line.ends_with(['}', ';', '{', ':']));
    let is_code = |line: &&str| {
        let is_rust_attribute = line.starts_with("#[");
        !line.starts_with(['#', '*']) && !line.starts_with("//") && !line.starts_with("/*")
            || is_rust_attribute
    };
    let above: Vec<&str> = above.filter(is_code).collect();
    // `class A` or `x = 1` on the line above says nothing about the function.
    let first = above
        .iter()
        .rposition(|line| line.starts_with('@') || line.starts_with("#[") || lang == Lang::C);
    let above = &above[..first.map_or(0, |first| first + 1)];
    std::iter::once(same_line)
        .chain(above.iter().copied())
        .collect()
}
