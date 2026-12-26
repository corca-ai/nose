//! Functions with the same source in the same scope do the same, whatever the source means.
use super::*;

mod code_lines;
mod local_names;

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
        // Not the lifetime, and not a table that nobody changes.
        "static" => !(before.ends_with('\'') || lang == Lang::C && is_constant(after)),
        _ => false,
    }
}

/// Whether `static` stands before something constant; `const char *a` can point elsewhere later.
fn is_constant(after: &str) -> bool {
    let declared = after.split(['=', ';']).next().unwrap_or("");
    declared.trim_start().starts_with("const ") && !declared.contains(['*', '('])
}

/// A hash of the source of `root` without its `name`, or `None` if a copy could do something else.
pub(super) fn digest(
    il: &Il,
    interner: &Interner,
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
    let source_before = &source[..span.start_byte as usize];
    for part in attributes(lang, source_before) {
        hash = nose_il::unread_hash(hash, stable_symbol_hash(part));
    }
    let indent = indentation(source_before, text);
    let plain = !code_lines::has_long_text(lang, text);
    let lines = |part| code_lines::read(lang, part).filter(|_| plain);
    if let (Some(head), Some(tail)) = (lines(head), lines(tail)) {
        let lines = head.iter().chain(&tail).map(|line| match lang {
            Lang::Python => line.strip_prefix(indent).unwrap_or(line),
            _ => line.trim_start(),
        });
        let mut code = String::with_capacity(text.len());
        for line in lines {
            code.push_str(line);
            code.push('\n');
        }
        let locals = local_names::of(il, interner, root);
        let code = local_names::numbered(lang, &code, &locals);
        hash = nose_il::unread_hash(hash, stable_symbol_hash(&code));
        return Some(nose_il::unread_hash(hash, head.len() as u64));
    }
    for part in [head, tail] {
        for (at, line) in part.split('\n').enumerate() {
            let line = match at {
                0 => line,
                _ => line.strip_prefix(indent).unwrap_or(line),
            };
            hash = nose_il::unread_hash(hash, stable_symbol_hash(line.trim_end_matches('\r')));
        }
        hash = nose_il::unread_hash(hash, part.len().min(1) as u64);
    }
    Some(hash)
}

/// The lines of code in `text`, which start and end nowhere else.
pub(super) fn lines_of_code(lang: Lang, text: &str) -> Vec<String> {
    let lines = || text.lines().map(str::to_string).collect();
    let code = code_lines::read(lang, text);
    let code = code.map(|lines| lines.into_iter().map(String::from).collect());
    code.unwrap_or_else(lines)
}

/// The words of `text` and where they start.
pub(super) fn words(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let bytes = text.as_bytes();
    let is_part = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    let mut at = 0;
    std::iter::from_fn(move || {
        // The end of the word that starts at `at`.
        let end = |mut at: usize| loop {
            match bytes.get(at) {
                Some(&byte) if is_part(byte) => at += 1,
                Some(&byte) if !byte.is_ascii() => {
                    let next = text[at..].chars().next();
                    match next.filter(|next| next.is_alphanumeric()) {
                        Some(next) => at += next.len_utf8(),
                        None => return at,
                    }
                }
                _ => return at,
            }
        };
        while at < bytes.len() {
            let start = at;
            at = end(start);
            if at > start {
                return Some((start, &text[start..at]));
            }
            at += text[start..].chars().next().map_or(1, char::len_utf8);
        }
        None
    })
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

/// The indentation of a function, if each of its lines has it and none is inside a string.
fn indentation<'a>(before: &'a [u8], text: &str) -> &'a str {
    let start = before.iter().rposition(|&byte| byte == b'\n');
    let line = &before[start.map_or(0, |at| at + 1)..];
    let blanks = line.iter().take_while(|byte| matches!(byte, b' ' | b'\t'));
    let indent = std::str::from_utf8(&line[..blanks.count()]).unwrap_or("");
    if indent.is_empty() {
        return indent;
    }
    let has_open_string = |line: &str| line.matches('"').count() % 2 != 0;
    let may_have_text = text.contains(['`', '\\'])
        || text.contains("\"\"\"")
        || text.contains("'''")
        || text.contains("r#")
        || text.lines().any(has_open_string);
    let mut lines = text.lines().skip(1);
    let is_shared = lines.all(|line| line.trim().is_empty() || line.starts_with(indent));
    match is_shared && !may_have_text {
        true => indent,
        false => "",
    }
}
