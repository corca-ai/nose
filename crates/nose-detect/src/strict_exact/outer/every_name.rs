//! All names of a function, also of one with code that nose cannot compare by its values.
//!
//! Such a function still does the same as another one with the same source if every name in it
//! means the same there. The IL keeps the names; where it may not, the source is asked.
use super::*;

/// The outer names of `root` and how it uses them, or `None` if one may be missing.
pub(super) fn every_name(il: &Il, interner: &Interner, root: NodeId) -> Option<Vec<(String, Use)>> {
    let mut names = Vec::new();
    let mut inner: FxHashSet<&str> = FxHashSet::default();
    let mut unread = Vec::new();
    for node in nodes_of(il, root) {
        let kids = il.children(node);
        let (kind, payload) = (il.kind(node), il.node(node).payload);
        match (kind, payload) {
            (NodeKind::Raw, _) => unread.push(node),
            // The class of a literal can have methods that this file defines.
            (NodeKind::Field, Payload::Name(name))
                if kids.iter().any(|&kid| il.kind(kid) == NodeKind::Lit)
                    && defines(il, interner, name) =>
            {
                return None;
            }
            (NodeKind::Var, Payload::Name(name)) => {
                names.push((name, Use::Read));
            }
            (NodeKind::Field, Payload::Name(name)) => {
                if nose_semantics::is_outer_place(il, interner, node) {
                    names.push((name, Use::Stored));
                } else if strict_exact_class_variable(il, interner, node) {
                    names.push((name, Use::Read));
                }
                let caught = caught_names(il, interner, node).into_iter();
                names.extend(caught.map(|name| (interner.intern(&name), Use::Read)));
                inner.insert(interner.resolve(name));
            }
            (_, Payload::Cid(cid)) => {
                let name = il.cid_names.get(cid as usize);
                inner.extend(name.map(|&name| interner.resolve(name)));
            }
            _ => {}
        }
    }
    let mut names: Vec<(String, Use)> = names
        .into_iter()
        .map(|(name, how)| (interner.resolve(name).to_string(), how))
        .collect();
    names.sort_unstable();
    names.dedup();
    let source = il.source.as_deref()?.bytes();
    for node in unread {
        let span = il.node(node).span;
        let text = source.get(span.start_byte as usize..span.end_byte as usize)?;
        let text = std::str::from_utf8(text).ok()?;
        let is_known = |word: &str| {
            let is_name = |name: &(String, Use)| {
                let mut parts = name.0.split(|c: char| !c.is_alphanumeric() && c != '_');
                parts.any(|part| part == word)
            };
            word.starts_with(|c: char| c.is_ascii_digit())
                || KEYWORDS.contains(&word)
                || inner.contains(word)
                || names.iter().any(is_name)
        };
        let mut words = same_source::words(text);
        let is_code = code(text);
        let tag = match il.node(node).payload {
            Payload::Name(tag) => interner.resolve(tag),
            _ => "",
        };
        // `f"..."`, and the `assert` of an `assert_statement`
        let is_syntax = |at: usize, word: &str| {
            text[at + word.len()..].starts_with(['"', '\''])
                || at == 0 && tag.split('_').next() == Some(word)
        };
        let is_safe = |(at, word): (usize, &str)| {
            !is_code[at] || text[..at].ends_with('.') || is_syntax(at, word) || is_known(word)
        };
        if !words.all(is_safe) {
            return None;
        }
    }
    Some(names)
}

/// Whether the file has a function called `name`.
fn defines(il: &Il, interner: &Interner, name: Symbol) -> bool {
    let name = interner.resolve(name);
    let mut names = il.units.iter().filter_map(|unit| unit.name);
    names.any(|unit| interner.resolve(unit) == name)
}

/// Which bytes are code and not in a string. `"{a}"` and `"\(a)"` may hold code in any language.
pub(super) fn code(text: &str) -> Vec<bool> {
    let mut is_code = Vec::with_capacity(text.len());
    let (mut quote, mut open, mut before) = (None, 0_u32, 0);
    for byte in text.bytes() {
        let is_escaped = before == b'\\';
        match (quote, byte) {
            (None, b'"' | b'\'' | b'`') => quote = Some(byte),
            (Some(it), _) if it == byte && !is_escaped && open == 0 => quote = None,
            (Some(_), b'{') => open += 1,
            (Some(_), b'(') if is_escaped || open > 0 => open += 1,
            (Some(_), b'}' | b')') => open = open.saturating_sub(1),
            _ => {}
        }
        is_code.push(quote.is_none() || open > 0);
        before = if is_escaped { 0 } else { byte };
    }
    is_code
}

/// Words that no language here lets a variable have.
const KEYWORDS: [&str; 24] = [
    "await", "break", "case", "catch", "continue", "defer", "do", "else", "false", "finally",
    "for", "if", "import", "in", "let", "new", "null", "return", "switch", "true", "try", "var",
    "while", "const",
];
