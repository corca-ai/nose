//! The names of local variables say nothing, as long as each stands only for its variable.
use super::*;
use rustc_hash::FxHashMap;
use std::borrow::Cow;

/// The names of the variables that belong to the function at `root` alone.
pub(super) fn of<'a>(il: &'a Il, interner: &'a Interner, root: NodeId) -> FxHashSet<&'a str> {
    let mut stored = FxHashSet::default();
    let mut names: FxHashMap<u32, Option<&str>> = FxHashMap::default();
    let mut around = FxHashSet::default();
    for node in nodes_of(il, root) {
        let kids = il.children(node);
        let kind = il.kind(node);
        let target = match kind {
            NodeKind::Param => Some(node),
            NodeKind::Assign | NodeKind::Loop => kids.first().copied(),
            _ => None,
        };
        let mut targets: Vec<NodeId> = target.into_iter().collect();
        while let Some(target) = targets.pop() {
            match (il.kind(target), il.node(target).payload) {
                (NodeKind::Param | NodeKind::Var, Payload::Cid(cid)) => {
                    stored.insert(cid);
                }
                (NodeKind::Seq, _) => targets.extend(il.children(target)),
                _ => {}
            }
        }
        match (kind, il.node(node).payload) {
            (NodeKind::Var, Payload::Name(name)) => {
                around.insert(interner.resolve(name));
            }
            (NodeKind::Var | NodeKind::Param, Payload::Cid(cid)) => {
                let name = every_name::variable(il, node);
                let known = *names.entry(cid).or_insert(name);
                if known != name {
                    names.insert(cid, None);
                }
            }
            _ => {}
        }
    }
    let names = stored.iter().filter_map(|cid| names.get(cid).copied()?);
    names.filter(|name| !around.contains(name)).collect()
}

/// `code` with a number for each of the `names`, by its first place. A name that also stands
/// somewhere else, such as in a string or as the name of a field, stays.
pub(super) fn numbered<'c>(lang: Lang, code: &'c str, names: &FxHashSet<&str>) -> Cow<'c, str> {
    if names.is_empty()
        || matches!(lang, Lang::JavaScript | Lang::TypeScript) && has_other_text(code)
    {
        return code.into();
    }
    // Most words are none of the names, which the first letter often tells.
    let first = |name: &str| 1_u128 << (name.as_bytes()[0] & 127);
    let letters = names.iter().fold(0, |all, name| all | first(name));
    let places = words(code).filter(|(_, word)| letters & first(word) != 0 && names.contains(word));
    let places: Vec<(usize, &str)> = places.collect();
    let mut numbers: FxHashMap<&str, Option<usize>> = FxHashMap::default();
    let mut around = Around::default();
    for &(at, word) in &places {
        around.read_to(lang, code.as_bytes(), at);
        let next = numbers.len();
        let number = numbers.entry(word).or_insert(Some(next));
        let is_code = around.quote.is_none();
        if !is_code || is_label(lang, code, at, word, around.open.last() == Some(&b'{')) {
            *number = None;
        }
    }
    let mut out = String::with_capacity(code.len());
    let mut done = 0;
    for (at, word) in places {
        if let Some(&Some(number)) = numbers.get(word) {
            out.push_str(&code[done..at]);
            out.push('\u{1}');
            out.extend(char::from_u32(number as u32 + 0x100));
            done = at + word.len();
        }
    }
    out.push_str(&code[done..]);
    out.into()
}

/// Whether JavaScript may have text that is neither code nor in quotes: JSX and `/a|b/`.
fn has_other_text(code: &str) -> bool {
    let is_regex = |(at, _): (usize, &str)| {
        let before = code[..at].trim_end().chars().next_back();
        before.is_none_or(|before| !before.is_alphanumeric() && !matches!(before, '_' | ')' | ']'))
    };
    code.contains("</") || code.contains("/>") || code.match_indices('/').any(is_regex)
}

/// What is around a place in the code. No string goes over the end of a line.
#[derive(Default)]
struct Around {
    at: usize,
    quote: Option<u8>,
    /// The brackets that are open.
    open: Vec<u8>,
}

impl Around {
    fn read_to(&mut self, lang: Lang, code: &[u8], end: usize) {
        while self.at < end {
            let byte = code[self.at];
            match (self.quote, byte) {
                (_, b'\\') => self.at += 1,
                (Some(open), _) if open == byte => self.quote = None,
                (Some(_), _) => {}
                (None, b'"') => self.quote = Some(byte),
                (None, b'\'') => {
                    let next = code.get(self.at + 1..self.at + 3);
                    let is_lifetime = next.is_some_and(|next| next[0] != b'\\' && next[1] != b'\'');
                    if lang != Lang::Rust || !is_lifetime {
                        self.quote = Some(byte);
                    }
                }
                (None, b'{' | b'(' | b'[') => self.open.push(byte),
                (None, b'}' | b')' | b']') => {
                    self.open.pop();
                }
                _ => {}
            }
            self.at += 1;
        }
    }
}

/// Whether the word can be more than a use of the variable: `a.x`, `f(x=1)`, `{ x: 1 }`, `{ x }`.
fn is_label(lang: Lang, code: &str, at: usize, word: &str, in_braces: bool) -> bool {
    let before = &code[..at];
    let after = &code[at + word.len()..];
    let previous = before.trim_end().chars().next_back();
    let next = after.trim_start();
    let is_member = match previous {
        // Ruby passes a method as `&:name` and a block as `&name`.
        Some('&') => lang == Lang::Ruby,
        previous => matches!(previous, Some('.' | '@' | '#' | '$' | '\'' | '\\')),
    } && !before.ends_with("...");
    let is_argument = after.starts_with('=') && !after.starts_with("==");
    let is_key = next.starts_with(':') && !next.starts_with(":=") && !next.starts_with("::") && {
        let is_declared = ["let ", "const ", "var ", "mut "];
        !is_declared.iter().any(|word| before.ends_with(word))
    };
    let is_key =
        is_key && (in_braces || !matches!(lang, Lang::TypeScript | Lang::Rust | Lang::Python));
    let is_short = in_braces
        && matches!(previous, Some('{' | ','))
        && next.starts_with([',', '}'])
        && !matches!(lang, Lang::Java | Lang::C | Lang::Go | Lang::Python);
    // A label of an argument, as in `f(x: 1)` and `func f(x y: Int)`.
    let is_swift = lang == Lang::Swift
        && (next.starts_with(':') || next.starts_with(|c: char| c.is_alphabetic()));
    is_member || is_argument || is_key || is_short || is_swift
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same(lang: Lang, one: &str, other: &str) -> bool {
        let read = |code: &str, names: [&'static str; 2]| {
            numbered(lang, code, &names.into_iter().collect()).into_owned()
        };
        read(one, ["a", "b"]) == read(other, ["x", "y"])
    }

    #[test]
    fn a_renamed_variable_is_the_same() {
        assert!(same(Lang::Go, "a := b.go(a, 1)", "x := y.go(x, 1)"));
        assert!(!same(Lang::Go, "a := b.go(a, 1)", "x := y.go(y, 1)"));
        assert!(same(Lang::TypeScript, "(a: T) => a + b", "(x: T) => x + y"));
        assert!(!same(Lang::Go, "a.b(b)", "x.y(y)"));
        assert!(!same(Lang::Python, "f(a=a)", "f(x=x)"));
        assert!(!same(
            Lang::JavaScript,
            "return { a, b }",
            "return { x, y }"
        ));
        assert!(!same(Lang::Python, "f'{a}'", "f'{x}'"));
        assert!(!same(Lang::Swift, "f(a: a)", "f(x: x)"));
    }
}
