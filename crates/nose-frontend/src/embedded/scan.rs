//! Find `<script>` and `<style>` blocks in container files.
//!
//! A small stateful scanner rather than naive substring search, because real shapes
//! (coevo §CE / #280) defeat one: a block inside an HTML comment must be skipped; the
//! opening tag's `>` must not be taken from inside a quoted attribute value (Vue 3.3
//! `generic="T extends Record<string, number>"`); a closing tag inside a JS or CSS
//! string does not end the block; and an unclosed block runs to EOF, as in a browser.

use crate::js_ts::Dialect;
use nose_il::Lang;

type Range = (usize, usize);

/// Content of every plain-CSS `<style>` block. Preprocessor blocks
/// (`<style lang="scss">`) are skipped; they would lower to noise.
pub(super) fn extract_styles(src: &[u8], container: Lang) -> Vec<Range> {
    let mut ranges = Vec::new();
    each_block(src, b"style", container, style_close, |tag, range| {
        let lang = attribute(tag, b"lang").unwrap_or(b"css");
        if lang.eq_ignore_ascii_case(b"css") {
            ranges.push(range);
        }
    });
    ranges
}

/// Content of every `<script>` block, and the dialect that parses all of them. The
/// blocks share one buffer, so the most specific `lang` or TypeScript `type` wins.
pub(super) fn extract_scripts(src: &[u8], container: Lang) -> (Vec<Range>, Dialect) {
    let mut ranges = Vec::new();
    let mut dialect = Dialect::JavaScript;
    each_block(src, b"script", container, script_close, |tag, range| {
        if !attribute(tag, b"type").is_none_or(is_script_type) {
            return;
        }
        let lang = attribute(tag, b"lang").unwrap_or_default();
        if lang.eq_ignore_ascii_case(b"tsx") {
            dialect = Dialect::Tsx;
        } else if dialect == Dialect::JavaScript
            && (lang.eq_ignore_ascii_case(b"ts") || find_ci(tag, b"typescript", 0).is_some())
        {
            dialect = Dialect::TypeScript;
        }
        ranges.push(range);
    });
    (ranges, dialect)
}

/// Does this `type` hold a program? Browsers ignore other values, which mark data such
/// as JSON, import maps and HTML templates.
fn is_script_type(value: &[u8]) -> bool {
    value.is_empty()
        || value.eq_ignore_ascii_case(b"ts")
        || [&b"script"[..], b"module", b"babel", b"jsx", b"tsx"]
            .iter()
            .any(|name| find_ci(value, name, 0).is_some())
}

/// Visit the opening tag and non-empty content range of every `<name>` block.
fn each_block(
    src: &[u8],
    name: &[u8],
    container: Lang,
    close: fn(&[u8], usize) -> Option<usize>,
    mut visit: impl FnMut(&[u8], Range),
) {
    let mut pos = 0;
    while let Some(open) = find_open(src, name, pos) {
        let Some(tag_end) = tag_end(src, open) else {
            return;
        };
        let start = tag_end + 1;
        let tag = &src[open..tag_end];
        // Component compilers honor `<script src="x" />`; HTML ignores the slash.
        if container != Lang::Html && tag.ends_with(b"/") {
            pos = start;
            continue;
        }
        // Without a closing tag outside literals, a literal was misread: end like HTML does.
        let end = close(src, start)
            .or_else(|| (start..src.len()).find(|&at| closes(src, at, name)))
            .unwrap_or(src.len());
        if end > start {
            visit(tag, (start, end));
        }
        pos = end.max(start);
    }
}

/// The next `<name` that starts a tag, skipping HTML comments along the way.
fn find_open(src: &[u8], name: &[u8], mut pos: usize) -> Option<usize> {
    while pos < src.len() {
        let open = pos + memchr::memchr(b'<', &src[pos..])?;
        if src[open..].starts_with(b"<!--") {
            pos = find_ci(src, b"-->", open + 4)? + 3;
        } else if starts_tag(&src[open + 1..], name) {
            return Some(open);
        } else {
            pos = open + 1;
        }
    }
    None
}

/// Does `text` start with `name` as a complete tag name (`<scripts>` is not a script)?
fn starts_tag(text: &[u8], name: &[u8]) -> bool {
    text.get(..name.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(name))
        && text
            .get(name.len())
            .is_none_or(|&b| b.is_ascii_whitespace() || matches!(b, b'>' | b'/'))
}

fn closes(src: &[u8], at: usize, name: &[u8]) -> bool {
    src[at..].starts_with(b"</") && starts_tag(&src[at + 2..], name)
}

/// The index of the `>` that closes the opening tag at `open`, skipping any `>`
/// inside a quoted attribute value.
fn tag_end(src: &[u8], open: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (i, &b) in src.iter().enumerate().skip(open + 1) {
        match quote {
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None if b == b'"' || b == b'\'' => quote = Some(b),
            None if b == b'>' => return Some(i),
            None => {}
        }
    }
    None
}

/// The value of attribute `name` in the opening tag `tag`.
fn attribute<'a>(tag: &'a [u8], name: &[u8]) -> Option<&'a [u8]> {
    let mut rest = &tag[tag.iter().position(u8::is_ascii_whitespace)?..];
    loop {
        rest = rest.trim_ascii_start();
        let end = rest
            .iter()
            .position(|&b| b == b'=' || b.is_ascii_whitespace())?;
        let (key, after) = rest.split_at(end);
        rest = after.trim_ascii_start();
        let Some(value) = rest.strip_prefix(b"=") else {
            continue;
        };
        let value = value.trim_ascii_start();
        let (value, after) = match value.first() {
            Some(&quote @ (b'"' | b'\'')) => {
                let value = &value[1..];
                let end = value.iter().position(|&b| b == quote)?;
                (&value[..end], &value[end + 1..])
            }
            _ => {
                let end = value.iter().position(u8::is_ascii_whitespace);
                value.split_at(end.unwrap_or(value.len()))
            }
        };
        if key.eq_ignore_ascii_case(name) {
            return Some(value);
        }
        rest = after;
    }
}

/// The index of the `</style` closing the block whose content starts at `start`,
/// ignoring one inside a CSS string or `/* … */` comment.
fn style_close(src: &[u8], start: usize) -> Option<usize> {
    let mut i = start;
    while i < src.len() {
        i = match src[i] {
            b'/' if src[i..].starts_with(b"/*") => skip_past(src, b"*/", i + 2),
            quote @ (b'"' | b'\'') => skip_quoted(src, i, quote),
            b'<' if closes(src, i, b"style") => return Some(i),
            _ => i + 1,
        };
    }
    None
}

/// The index of the `</script` closing the block whose content starts at `start`,
/// ignoring one inside a JS string, template, regex or block comment. A line comment
/// does not hide it: `//]]></script>` ends the block, as in a browser.
fn script_close(src: &[u8], start: usize) -> Option<usize> {
    let mut i = start;
    let mut regex_allowed = true;
    while i < src.len() {
        let b = src[i];
        let next = match b {
            b'/' if src[i..].starts_with(b"//") => {
                let line = src[i..].iter().position(|&b| b == b'\n');
                let end = line.map_or(src.len(), |n| i + n);
                if let Some(close) = (i..end).find(|&at| closes(src, at, b"script")) {
                    return Some(close);
                }
                end
            }
            b'/' if src[i..].starts_with(b"/*") => skip_past(src, b"*/", i + 2),
            b'/' if regex_allowed => skip_regex(src, i),
            b'"' | b'\'' | b'`' => skip_quoted(src, i, b),
            b'<' if closes(src, i, b"script") => return Some(i),
            _ => i + 1,
        };
        if !b.is_ascii_whitespace() && !src[i..].starts_with(b"//") && !src[i..].starts_with(b"/*")
        {
            regex_allowed = match b {
                b')' | b']' | b'}' | b'"' | b'\'' | b'`' => false,
                b'/' => next == i + 1,
                _ if is_word(b) => ends_with_operator_word(&src[start..=i]),
                _ => true,
            };
        }
        i = next;
    }
    None
}

fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$') || !b.is_ascii()
}

/// Does `text` end with a keyword after which `/` starts a regex?
fn ends_with_operator_word(text: &[u8]) -> bool {
    // The longest of them has six letters, and a word can be a megabyte of data.
    let text = &text[text.len().saturating_sub(7)..];
    let start = text.iter().rposition(|&b| !is_word(b)).map_or(0, |i| i + 1);
    matches!(
        &text[start..],
        b"return"
            | b"typeof"
            | b"case"
            | b"in"
            | b"of"
            | b"delete"
            | b"void"
            | b"throw"
            | b"new"
            | b"else"
            | b"do"
            | b"await"
            | b"yield"
    )
}

fn skip_past(src: &[u8], needle: &[u8], from: usize) -> usize {
    find_ci(src, needle, from).map_or(src.len(), |at| at + needle.len())
}

/// The position after the literal that opens at `open`. Only templates span lines, so
/// a stray quote cannot hide more than the rest of its line.
fn skip_quoted(src: &[u8], open: usize, quote: u8) -> usize {
    let mut i = open + 1;
    while i < src.len() {
        match src[i] {
            b'\\' => i += 1,
            b if b == quote => return i + 1,
            b'\n' if quote != b'`' => return i,
            _ => {}
        }
        i += 1;
    }
    src.len()
}

/// The position after the regex that opens at `open`, or after the slash when the line
/// has no closing one.
fn skip_regex(src: &[u8], open: usize) -> usize {
    let mut in_class = false;
    let mut i = open + 1;
    while i < src.len() && src[i] != b'\n' {
        match src[i] {
            b'\\' => i += 1,
            b'[' => in_class = true,
            b']' => in_class = false,
            b'/' if !in_class => return i + 1,
            _ => {}
        }
        i += 1;
    }
    open + 1
}

/// Case-insensitive ASCII substring search starting at `from`.
fn find_ci(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    hay.get(from..)?
        .windows(needle.len())
        .position(|window| window.eq_ignore_ascii_case(needle))
        .map(|at| from + at)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Content of every extracted `<script>` block, as text.
    fn scripts(src: &str) -> Vec<String> {
        scripts_in(src, Lang::Html).0
    }

    fn scripts_in(src: &str, container: Lang) -> (Vec<String>, Dialect) {
        let (ranges, dialect) = extract_scripts(src.as_bytes(), container);
        (text(src, ranges), dialect)
    }

    fn text(src: &str, ranges: Vec<(usize, usize)>) -> Vec<String> {
        ranges
            .into_iter()
            .map(|(s, e)| String::from_utf8(src.as_bytes()[s..e].to_vec()).unwrap())
            .collect()
    }

    #[test]
    fn closing_script_inside_a_js_string_does_not_truncate() {
        // #280 defect 1.
        let s = scripts("<script>\nconst x = \"</script>\";\nfn();\n</script>");
        assert_eq!(s.len(), 1);
        assert!(
            s[0].contains("fn();"),
            "block ran past the string literal: {s:?}"
        );
    }

    #[test]
    fn script_inside_an_html_comment_is_skipped() {
        // #280 defect 2.
        let s = scripts("<!--\n<script>dead();</script>\n-->\n<script>live();</script>");
        assert_eq!(s.len(), 1, "only the live block: {s:?}");
        assert!(s[0].contains("live()") && !s[0].contains("dead()"));
    }

    #[test]
    fn tag_end_skips_a_greater_than_inside_an_attribute() {
        // #280 defect 3 (Vue 3.3 `generic="T extends Record<string, number>"`).
        let s = scripts(
            "<script setup generic=\"T extends Record<string, number>\">\nbody();\n</script>",
        );
        assert_eq!(s.len(), 1);
        assert!(
            s[0].trim_start().starts_with("body()"),
            "content started mid-tag: {s:?}"
        );
    }

    #[test]
    fn unclosed_script_extracts_to_eof() {
        // #280 defect 5 (valid HTML — the browser runs it to EOF).
        let s = scripts("<body>\n<script>\nfn();\nmore();\n");
        assert_eq!(s.len(), 1);
        assert!(s[0].contains("fn();") && s[0].contains("more();"), "{s:?}");
    }

    #[test]
    fn plain_blocks_and_multi_block_still_extract() {
        // Regression guard: the common shapes are unchanged.
        assert_eq!(scripts("<script>a();</script>").len(), 1);
        let two = scripts("<script setup>a();</script>\n<script>b();</script>");
        assert_eq!(two.len(), 2);
        // Import-only / plain content unaffected; markup between blocks ignored.
        assert!(scripts("<template><div/></template>\n<script>x();</script>")[0].contains("x()"));
    }

    #[test]
    fn quotes_and_slashes_in_one_block_do_not_hide_the_next() {
        for first in [
            r#"s.replace(/"/g, "&quot;");"#,
            "s.replace(/'/g, '');",
            r#"s.replace(/https?:\/\//, "");"#,
            "s.replace(/[/'*]/g, '').split(/\\/*$/);",
            "x = a / 2; y = \"b\" / 3; z = '/';",
            "// don't\n/* it's */ go();",
            "//<![CDATA[\nx = 1; //]]>",
            "var a = `it's ${b ? '\"' : \"'\"}`;",
            "return /'/.test(s);",
            "if (a) /`/.test(s);",
        ] {
            for close in ["</script>", "</SCRIPT>", "</script\n>"] {
                let found = scripts(&format!(
                    "<script>\n{first}{close}\n<p class=\"x\">it's</p>\n<SCRIPT>second();</script>"
                ));
                assert_eq!(found, [format!("\n{first}"), "second();".into()]);
            }
        }
    }

    #[test]
    fn self_closing_blocks_are_empty_only_in_components() {
        let src = "<script src=\"./x.js\"/>\n<p>it's</p>\n<script>f();</script>";
        assert_eq!(scripts_in(src, Lang::Vue).0, ["f();"]);
        // HTML ignores the slash, so the first element ends at the first closing tag.
        assert_eq!(scripts_in(src, Lang::Html).0.len(), 1);
        let style = "<style src=\"./a.css\"/>\n<STYLE>.a { top: 0 }</STYLE>\n<style>.b { top: 1px }</style>";
        let styles = extract_styles(style.as_bytes(), Lang::Vue);
        assert_eq!(text(style, styles), [".a { top: 0 }", ".b { top: 1px }"]);
    }

    #[test]
    fn script_attributes_select_the_dialect() {
        for (tag, expected) in [
            ("<script>", Dialect::JavaScript),
            ("<script lang=\"jsx\">", Dialect::JavaScript),
            ("<script data-lang=\"ts\">", Dialect::JavaScript),
            ("<script setup lang=\"ts\">", Dialect::TypeScript),
            ("<script lang=ts>", Dialect::TypeScript),
            ("<script type=\"text/typescript\">", Dialect::TypeScript),
            ("<script lang=\"tsx\">", Dialect::Tsx),
            ("<SCRIPT LANG = 'tsx'>", Dialect::Tsx),
        ] {
            let src = format!("{tag}f();</script>");
            assert_eq!(scripts_in(&src, Lang::Vue).1, expected, "{tag}");
        }
    }
}
