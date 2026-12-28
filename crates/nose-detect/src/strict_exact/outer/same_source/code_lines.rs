//! The lines of a source that hold code, without its comments.
use super::*;
use std::borrow::Cow;

/// Whether a string may go over the end of a line, where nothing says what is a comment.
pub(super) fn has_long_text(lang: Lang, text: &str) -> bool {
    let has = |byte| memchr::memchr(byte, text.as_bytes()).is_some();
    has(b'`')
        || has(b'"') && text.contains("\"\"\"")
        || has(b'\'') && text.contains("'''")
        || has(b'#') && (text.contains("r#") || text.contains("#\""))
        // `/#x/`, `%w()` and `?"`
        || lang == Lang::Ruby && (text.contains("<<") || text.contains(['%', '?', '/']))
}

/// The lines of `text` that hold code, or `None` if a string is open at the end of one.
pub(super) fn read(lang: Lang, text: &str) -> Option<Vec<Cow<'_, str>>> {
    let mut lines = Vec::new();
    let mut in_comment = false;
    for line in text.split('\n') {
        let special = |byte| matches!(byte, b'"' | b'\'' | b'\\' | b'/' | b'#');
        let is_plain = !in_comment && !line.bytes().any(special);
        let code = match is_plain {
            true => Cow::Borrowed(line.trim_end()),
            false => {
                let code = read_line(lang, line, &mut in_comment)?;
                Cow::Owned(code.trim_end().to_string())
            }
        };
        if !code.is_empty() {
            lines.push(code);
        }
    }
    (!in_comment).then_some(lines)
}

fn read_line(lang: Lang, line: &str, in_comment: &mut bool) -> Option<String> {
    let mut code = String::with_capacity(line.len());
    let mut quote = None;
    let mut rest = line;
    let has_hash = matches!(lang, Lang::Python | Lang::Ruby);
    while let Some(next) = rest.chars().next() {
        if *in_comment {
            let Some(end) = rest.find("*/") else {
                return Some(code);
            };
            (*in_comment, rest) = (false, &rest[end + 2..]);
            continue;
        }
        let mut length = next.len_utf8();
        match (quote, next) {
            (Some(open), _) if open == next => quote = None,
            // An escaped character does not end the string.
            (_, '\\') => {
                let escaped = rest[1..].chars().next();
                length += escaped.map_or(0, char::len_utf8);
            }
            (Some(_), _) => {}
            (None, '#') if has_hash => return Some(code),
            (None, '/') if !has_hash && rest.starts_with("//") => {
                // In JavaScript this can be the end of `/[//]/`.
                let is_comment =
                    code.is_empty() || code.ends_with([' ', '\t', ';', '{', '}', ',', ')']);
                return is_comment.then_some(code);
            }
            (None, '/') if !has_hash && rest.starts_with("/*") => {
                (*in_comment, rest) = (true, &rest[2..]);
                code.push(' ');
                continue;
            }
            (None, '"') => quote = Some(next),
            (None, '\'') => {
                let mut after = rest[1..].chars();
                let is_escaped = after.next() == Some('\\');
                // `'a` is a lifetime, `'a'` a character.
                if lang != Lang::Rust || is_escaped || after.next() == Some('\'') {
                    quote = Some(next);
                }
            }
            _ => {}
        }
        code.push_str(&rest[..length]);
        rest = &rest[length..];
    }
    quote.is_none().then_some(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_and_empty_lines_are_no_code() {
        let source =
            "f(a) {\n  // one\n\n  go(\"//b\", '\"'); /* two\n  three */ end(); // four\n}";
        let code = ["f(a) {", "  go(\"//b\", '\"');", " end();", "}"];
        assert_eq!(read(Lang::Java, source).unwrap(), code);
        let source = "def f(a): # one\n    # two\n    return '#' + a";
        let code = ["def f(a):", "    return '#' + a"];
        assert_eq!(read(Lang::Python, source).unwrap(), code);
    }

    #[test]
    fn a_line_with_an_open_string_says_nothing() {
        assert_eq!(read(Lang::C, "a = \"b \\\nc\";"), None);
        assert_eq!(read(Lang::JavaScript, "a = /[//]/;"), None);
        assert!(read(Lang::Rust, "fn f<'a>(a: &'a str) -> char { '\"' }").is_some());
    }
}
