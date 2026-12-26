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
            (_, Payload::Cid(_)) => inner.extend(variable(il, node)),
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
    let reserved = reserved(il.meta.lang);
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
                || reserved.split(' ').any(|it| it == word)
                || inner.contains(word)
                || names.iter().any(is_name)
        };
        let mut words = same_source::words(text);
        let is_code = code(il.meta.lang, text);
        let tag = match il.node(node).payload {
            Payload::Name(tag) => interner.resolve(tag),
            _ => "",
        };
        // `f"..."`, the name after `def`, and the `assert` of an `assert_statement`
        let is_syntax = |at: usize, word: &str| {
            text[at + word.len()..].starts_with(['"', '\''])
                || il.meta.lang == Lang::Python && text[..at].ends_with("def ")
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

/// The name of a local variable where `node` uses it or, for a parameter, declares it.
/// `cid_names` does not tell: the variables of each function are numbered from 0.
pub(super) fn variable(il: &Il, node: NodeId) -> Option<&str> {
    let span = il.node(node).span;
    let source = il.source.as_deref()?.bytes();
    let text = source.get(span.start_byte as usize..span.end_byte as usize)?;
    let text = std::str::from_utf8(text).ok()?;
    if il.kind(node) != NodeKind::Param {
        let is_word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$');
        return (!text.is_empty() && text.chars().all(is_word)).then_some(text);
    }
    let text = text.split(['=', '[']).next()?;
    let mut words = same_source::words(text).map(|(_, word)| word);
    match il.meta.lang {
        Lang::C | Lang::Java => words.last(),
        _ => words.find(|word| !matches!(*word, "mut" | "ref" | "var" | "let" | "inout")),
    }
}

/// Whether the file has a function called `name`.
fn defines(il: &Il, interner: &Interner, name: Symbol) -> bool {
    let name = interner.resolve(name);
    let mut names = il.units.iter().filter_map(|unit| unit.name);
    names.any(|unit| interner.resolve(unit) == name)
}

/// Which bytes are code and not in a string. `"{a}"` and `"\(a)"` may hold code in any language.
pub(super) fn code(lang: Lang, text: &str) -> Vec<bool> {
    let mut is_code = Vec::with_capacity(text.len());
    let (mut quote, mut open, mut before) = (None, 0_u32, 0);
    let mut comment = 0;
    for (at, byte) in text.bytes().enumerate() {
        if at < comment {
            is_code.push(false);
            continue;
        }
        if quote.is_none() {
            comment = at + comment_length(lang, &text.as_bytes()[at..]);
            if at < comment {
                is_code.push(false);
                before = 0;
                continue;
            }
        }
        // `'a` is a lifetime, `'a'` a character.
        if lang == Lang::Rust && byte == b'\'' && quote.is_none() {
            let mut rest = text[at + 1..].chars();
            if rest.next() != Some('\\') && rest.next() != Some('\'') {
                is_code.push(true);
                before = byte;
                continue;
            }
        }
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

/// How long the comment is that starts here.
fn comment_length(lang: Lang, rest: &[u8]) -> usize {
    let (line, block) = match lang {
        Lang::Python | Lang::Ruby => (&b"#"[..], &b"\0"[..]),
        _ => (&b"//"[..], &b"/*"[..]),
    };
    let end = |sign: &[u8]| memchr::memmem::find(rest, sign);
    if rest.starts_with(line) {
        end(b"\n").unwrap_or(rest.len())
    } else if rest.starts_with(block) {
        end(b"*/").map_or(rest.len(), |end| end + 2)
    } else {
        0
    }
}

/// Words that the language does not let a variable have. Those that stand for something else in
/// another function, such as `self` and `super`, are names.
fn reserved(lang: Lang) -> &'static str {
    match lang {
        Lang::Python => {
            "False None True and as assert async await break class continue def del elif else \
             except finally for from global if import in is lambda nonlocal not or pass raise \
             return try while with yield"
        }
        Lang::Ruby => {
            "alias and begin break case class def do else elsif end ensure false for if in \
             module next nil not or redo rescue retry return then true undef unless until when \
             while"
        }
        Lang::Go => {
            "break case chan const continue default defer else fallthrough for func go goto if \
             import interface map package range return select struct switch type var"
        }
        Lang::Rust => {
            "as async await break const continue dyn else enum extern false fn for if impl in \
             let loop match mod move mut pub ref return static struct trait true type unsafe \
             use where while"
        }
        Lang::Swift => {
            "as await break case catch class continue default defer do else enum fallthrough \
             false for func guard if import in inout is let nil repeat return struct switch \
             throw throws true try var where while"
        }
        Lang::C => {
            "auto break case char const continue default do double else enum extern float for \
             goto if int long register return short signed sizeof static struct switch typedef \
             union unsigned void volatile while"
        }
        Lang::Java => {
            "assert boolean break byte case catch char class const continue default do double \
             else enum extends final finally float for if implements import instanceof int \
             interface long new null false return short static switch synchronized throw throws \
             true try void volatile while"
        }
        _ => {
            "await break case catch class const continue default delete do else extends false \
             finally for function if import in instanceof let new null return switch throw true \
             try typeof var void while yield"
        }
    }
}
