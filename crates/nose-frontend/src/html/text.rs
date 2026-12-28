//! Template text shared by the markup dialects: the spelling of expressions, the whitespace
//! that renders, and the header of a repeat or conditional block.

use crate::lower::Lowering;
use nose_il::{NodeId, NodeKind, Payload, Span};

/// What a piece of text touches, which decides whether whitespace on that side renders.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Edge {
    /// A line boundary: a block-level element, or the inside of a container.
    Block,
    /// An element that styles or links running text, or an expression in it.
    Text,
    /// Any other element that flows with text: an image, a form control, a component.
    Inline,
    /// The inside edge of a [`Edge::Text`] element or of a template block. A line break here
    /// is formatting; a plain space is not.
    Inside,
}

impl Edge {
    /// The edge an element shows to its siblings.
    pub(crate) fn outside(tag: &str) -> Self {
        match tag {
            "a" | "abbr" | "b" | "bdi" | "bdo" | "cite" | "code" | "data" | "del" | "dfn"
            | "em" | "font" | "i" | "ins" | "kbd" | "mark" | "q" | "s" | "samp" | "small"
            | "span" | "strong" | "sub" | "sup" | "time" | "u" | "var" => Self::Text,
            "address" | "article" | "aside" | "blockquote" | "body" | "br" | "caption"
            | "center" | "col" | "colgroup" | "dd" | "details" | "dialog" | "div" | "dl" | "dt"
            | "fieldset" | "figcaption" | "figure" | "footer" | "form" | "h1" | "h2" | "h3"
            | "h4" | "h5" | "h6" | "head" | "header" | "hgroup" | "hr" | "html" | "legend"
            | "li" | "link" | "main" | "menu" | "meta" | "nav" | "ol" | "optgroup" | "option"
            | "p" | "pre" | "search" | "section" | "summary" | "table" | "tbody" | "td"
            | "template" | "tfoot" | "th" | "thead" | "title" | "tr" | "ul" => Self::Block,
            _ => Self::Inline,
        }
    }

    /// The edge an element shows to its own content.
    pub(crate) fn inside(tag: &str) -> Self {
        match Self::outside(tag) {
            Self::Text => Self::Inside,
            _ => Self::Block,
        }
    }
}

/// Text as it renders between `before` and `after`: ASCII whitespace collapses to one space,
/// and a space at an edge stays only where it separates the text from what follows on the same
/// line. No-break and other Unicode spaces are content.
pub(crate) fn flow_text(raw: &str, before: Edge, after: Edge) -> Option<String> {
    let words = raw.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
    let renders = |space: &str, edge: Edge| match edge {
        Edge::Block => false,
        Edge::Inside => !space.is_empty() && !space.contains('\n'),
        // Between two boxes a line break is taken for formatting, beside a word it is not.
        Edge::Inline if words.is_empty() => !space.contains('\n'),
        Edge::Text | Edge::Inline => !space.is_empty(),
    };
    if words.is_empty() {
        let separates = !raw.is_empty() && renders(raw, before) && renders(raw, after);
        return separates.then(|| " ".to_string());
    }
    let is_space = |c: char| c.is_ascii_whitespace();
    let lead = &raw[..raw.len() - raw.trim_start_matches(is_space).len()];
    let tail = &raw[raw.trim_end_matches(is_space).len()..];
    let space = |renders: bool| if renders { " " } else { "" };
    let (lead, tail) = (space(renders(lead, before)), space(renders(tail, after)));
    Some(unshield(&format!("{lead}{words}{tail}")))
}

/// Lower rendered text, with every character reference as a node of its own.
pub(crate) fn add_text(lo: &mut Lowering, text: &str, span: Span, out: &mut Vec<NodeId>) {
    let mut add = |run: &str| {
        if !run.is_empty() {
            let run = Payload::Name(lo.sym(run));
            out.push(lo.add(NodeKind::HtmlText, run, span, &[]));
        }
    };
    let mut from = 0;
    for (at, _) in text.match_indices('&') {
        let name = &text[at + 1..];
        let end = name.find(|c: char| !c.is_ascii_alphanumeric() && c != '#');
        if let Some(end) = end.filter(|&end| end > 0 && name[end..].starts_with(';')) {
            let after = at + end + 2;
            // The spelling of a literal brace, see `literal_braces`.
            if &text[at..after] != LITERAL_BRACE {
                add(&text[from..at]);
                add(&text[at..after]);
                from = after;
            }
        }
    }
    add(&text[from..]);
}

/// Offset of the private-use characters that stand for whitespace inside an expression, which
/// [`flow_text`] must not collapse.
const SHIELD: u32 = 0xE000;

fn unshield(text: &str) -> String {
    text.chars()
        .map(|c| match (c as u32).checked_sub(SHIELD) {
            Some(space @ 0..=0x20) => char::from(space as u8),
            _ => c,
        })
        .collect()
}

/// Spell the `{…}` expressions in a template's text alike, and keep the spaces in their strings.
pub(super) fn spell_expressions(text: &str, open: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    while let Some(found) = text[from..].find(open) {
        let start = from + found;
        let end = closing_brace(text, start);
        out.push_str(&text[from..start]);
        out.extend(compact_expression(&text[start..end]).chars().map(|c| {
            let shielded = c.is_ascii_whitespace().then_some(SHIELD + c as u32);
            shielded.and_then(char::from_u32).unwrap_or(c)
        }));
        from = end;
    }
    out.push_str(&text[from..]);
    out
}

/// A literal brace is spelled as its entity, so that it never reads as an expression.
pub(crate) fn literal_braces(text: &str) -> String {
    text.replace('{', LITERAL_BRACE)
}

const LITERAL_BRACE: &str = "&lbrace;";

/// One spelling for a template expression: outside strings, whitespace stays only where it
/// keeps two words or two operators apart. Source with comments is left as it is.
pub(crate) fn compact_expression(source: &str) -> String {
    squeeze(source, must_stay_apart)
}

/// Markup inside an expression: whitespace may render, so a run of it becomes one space.
pub(crate) fn squeeze_markup(source: &str) -> String {
    squeeze(source, |_, _| true)
}

fn squeeze(source: &str, stay_apart: fn(char, char) -> bool) -> String {
    let mut out = String::with_capacity(source.len());
    let mut quote = None;
    let mut escaped = false;
    let mut space = false;
    let mut last = ' ';
    for c in source.trim().chars() {
        if quote.is_none() && c.is_ascii_whitespace() {
            space = true;
            continue;
        }
        if quote.is_none() && last == '/' && matches!(c, '/' | '*') && !space {
            return source.trim().to_string();
        }
        if std::mem::take(&mut space) && stay_apart(last, c) {
            out.push(' ');
        }
        out.push(c);
        last = c;
        match quote {
            Some(_) if escaped => escaped = false,
            Some(_) if c == '\\' => escaped = true,
            Some(open) if c == open => quote = None,
            None if matches!(c, '"' | '\'' | '`') => quote = Some(c),
            _ => {}
        }
    }
    out
}

pub(crate) fn must_stay_apart(left: char, right: char) -> bool {
    let word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$');
    (word(left) && word(right))
        || (left == right && matches!(left, '+' | '-'))
        || matches!((left, right), ('?', '.') | ('/', '/' | '*'))
}

/// The header of a repeat, spelled alike for `v-for="(x, i) in xs"`, `{#each xs as x, i}`, and
/// `xs.map((x, i) => …)`.
pub(crate) fn repeat_header(iterable: &str, binding: &str) -> String {
    let binding = compact_expression(binding);
    let inner = binding
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'))
        .unwrap_or(&binding);
    format!("each {} as {inner}", compact_expression(iterable))
}

/// The header of a `v-for` expression.
pub(super) fn vue_repeat_header(expression: &str) -> String {
    let split = [" in ", " of "]
        .iter()
        .filter_map(|word| expression.split_once(word))
        .min_by_key(|(binding, _)| binding.len());
    match split {
        Some((binding, iterable)) => repeat_header(iterable, binding),
        None => compact_expression(expression),
    }
}

/// `each xs as x, i (key)`; the key is bookkeeping, like `:key` and `key=`.
fn svelte_repeat_header(expression: &str) -> String {
    let Some((iterable, binding)) = expression.rsplit_once(" as ") else {
        return format!("each {}", compact_expression(expression));
    };
    let mut depth = 0;
    let key = binding.char_indices().find_map(|(at, c)| match c {
        '{' | '[' => {
            depth += 1;
            None
        }
        '}' | ']' => {
            depth -= 1;
            None
        }
        '(' if depth == 0 => Some(at),
        _ => None,
    });
    repeat_header(iterable, &binding[..key.unwrap_or(binding.len())])
}

/// A stretch of text cut at its Svelte block markers.
pub(super) enum Piece<'a> {
    Text(&'a str),
    Open { kind: &'static str, header: String },
    Branch(String),
    Close,
}

pub(super) fn svelte_pieces(text: &str) -> Vec<Piece<'_>> {
    let mut pieces = Vec::new();
    let mut from = 0;
    let mut at = 0;
    while let Some(found) = text[at..].find('{') {
        let open = at + found;
        at = open + 1;
        // `{{#if}}` belongs to another template language.
        if text[..open].ends_with('{') {
            continue;
        }
        if svelte_word(&text[at..]).is_none() {
            continue;
        }
        let end = closing_brace(text, open);
        let inside = &text[at..end];
        let inside = inside.strip_suffix('}').unwrap_or(inside);
        if let Some(marker) = svelte_marker(inside) {
            pieces.push(Piece::Text(&text[from..open]));
            pieces.push(marker);
            from = end;
            at = end;
        }
    }
    pieces.push(Piece::Text(&text[from..]));
    pieces
}

/// The sigil and the word that make the text after a brace a block marker, and what follows them.
fn svelte_word(inside: &str) -> Option<(char, &str, &str)> {
    let sigil = inside.chars().next()?;
    let body = &inside[sigil.len_utf8()..];
    let word_end = body
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(body.len());
    let (word, rest) = body.split_at(word_end);
    let is_marker = match sigil {
        '#' | '/' => matches!(word, "each" | "if" | "await" | "key"),
        ':' => matches!(word, "else" | "then" | "catch"),
        _ => false,
    };
    is_marker.then_some((sigil, word, rest))
}

fn svelte_marker(inside: &str) -> Option<Piece<'static>> {
    let (sigil, word, rest) = svelte_word(inside)?;
    match (sigil, word) {
        ('#', "each") => Some(Piece::Open {
            kind: "repeat",
            header: svelte_repeat_header(rest),
        }),
        ('#', "if") => Some(Piece::Open {
            kind: "if",
            header: compact_expression(rest),
        }),
        ('#', _) => Some(Piece::Open {
            kind: "if",
            header: compact_expression(inside),
        }),
        (':', _) => Some(Piece::Branch(compact_expression(inside))),
        _ => Some(Piece::Close),
    }
}

/// End of the braced group opening at `open`, or of the text when it is not closed.
fn closing_brace(text: &str, open: usize) -> usize {
    let mut depth = 0;
    let mut quote = None;
    for (at, c) in text[open..].char_indices() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'' | '`') if depth > 0 => quote = Some(c),
            (None, '{') => depth += 1,
            (None, '}') => {
                depth -= 1;
                if depth == 0 {
                    return open + at + 1;
                }
            }
            _ => {}
        }
    }
    text.len()
}

/// A literal attribute value: verbatim, except where the value is a list of tokens. In Svelte
/// (`expressions`) it may hold expressions, or be one: `x="{y}"` is `x={y}`.
pub(crate) fn attribute_value(name: &str, value: &str, expressions: bool) -> String {
    let is_list = matches!(
        name,
        "class"
            | "rel"
            | "d"
            | "points"
            | "sizes"
            | "srcset"
            | "headers"
            | "aria-labelledby"
            | "aria-describedby"
    );
    if expressions && value.contains('{') {
        return unshield(&spell_expressions(value, "{"));
    }
    if is_list {
        literal_braces(&value.split_ascii_whitespace().collect::<Vec<_>>().join(" "))
    } else {
        literal_braces(value)
    }
}

/// Split at `separator`, except inside strings and parentheses, as in `url(data:a;b)`.
pub(super) fn split_top_level(text: &str, separator: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut from = 0;
    let mut depth = 0u32;
    let mut quote = None;
    let mut escaped = false;
    for (at, c) in text.char_indices() {
        match (quote, c) {
            _ if std::mem::take(&mut escaped) => {}
            (_, '\\') => escaped = true,
            (Some(open), _) => quote = quote.filter(|_| c != open),
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') => depth = depth.saturating_sub(1),
            (None, _) if c == separator && depth == 0 => {
                parts.push(&text[from..at]);
                from = at + c.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&text[from..]);
    parts
}

/// The value of a spread attribute. It overrides the attributes before it and is overridden by
/// those after it, so it names the former.
pub(crate) fn spread_value<'a>(expression: &str, earlier: impl Iterator<Item = &'a str>) -> String {
    let mut earlier = earlier.collect::<Vec<_>>();
    earlier.sort_unstable();
    format!(
        "{} over {}",
        compact_expression(expression),
        earlier.join(" ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitespace_renders_only_beside_text() {
        use Edge::{Block, Inline, Inside, Text};
        for (raw, before, after, expected) in [
            ("\n  Read ", Block, Text, Some("Read ")),
            ("Read\n  ", Block, Text, Some("Read ")),
            (" a \n b ", Block, Block, Some("a b")),
            (" x ", Inside, Inside, Some(" x ")),
            ("\n x\n ", Inside, Inside, Some("x")),
            (" ", Text, Text, Some(" ")),
            ("\n  ", Inline, Inline, None),
            (" ", Inline, Text, Some(" ")),
            ("\n  ", Block, Text, None),
            ("", Text, Text, None),
            (
                "a\u{a0}\u{a0}b\u{3000}",
                Block,
                Block,
                Some("a\u{a0}\u{a0}b\u{3000}"),
            ),
        ] {
            assert_eq!(
                flow_text(raw, before, after).as_deref(),
                expected,
                "{raw:?}"
            );
        }
    }

    #[test]
    fn expressions_have_one_spelling() {
        for (source, expected) in [
            (" a  &&\n b ", "a&&b"),
            ("typeof  x", "typeof x"),
            ("a + +b", "a+ +b"),
            ("t( 'a  b' )", "t('a  b')"),
            (r#"f("\"  x") + 1"#, r#"f("\"  x")+1"#),
            ("a ? .5 : b", "a? .5:b"),
            ("a // b\n + c", "a // b\n + c"),
            ("'//' + a", "'//'+a"),
        ] {
            assert_eq!(compact_expression(source), expected, "{source:?}");
        }
    }

    #[test]
    fn expressions_keep_their_strings_and_differ_from_literal_braces() {
        let flow = |text: &str| flow_text(text, Edge::Block, Edge::Block).unwrap();
        let spelled = |text: &str| flow(&spell_expressions(text, "{"));
        assert_eq!(spelled(" a  {t( 'x  y' )}  b "), "a {t('x  y')} b");
        assert_ne!(spelled("{x}"), flow(&literal_braces("{x}")));
        assert_eq!(attribute_value("title", "{ x }", true), "{x}");
        assert_ne!(attribute_value("title", "{x}", false), "{x}");
        assert_eq!(attribute_value("class", " a  b ", false), "a b");
        assert_eq!(attribute_value("value", " a  b ", false), " a  b ");
    }

    #[test]
    fn repeat_headers_agree_across_dialects() {
        let expected = "each rows.all as x,i";
        assert_eq!(repeat_header("rows.all", "(x, i)"), expected);
        assert_eq!(vue_repeat_header("(x, i) in rows.all"), expected);
        assert_eq!(svelte_repeat_header(" rows.all as x, i (x.id)"), expected);
        assert_eq!(
            svelte_repeat_header(" rows as { id, f: [g] } (id)"),
            vue_repeat_header("{id, f: [g]} of rows")
        );
    }

    #[test]
    fn declarations_split_outside_strings_and_urls() {
        assert_eq!(
            split_top_level(r#"a: url(data:x;b);c: "\";" ;d"#, ';'),
            ["a: url(data:x;b)", r#"c: "\";" "#, "d"]
        );
    }

    #[test]
    fn svelte_blocks_are_cut_out_of_text() {
        let spell = |text: &str| {
            svelte_pieces(text)
                .iter()
                .map(|piece| match piece {
                    Piece::Text(text) => format!("[{text}]"),
                    Piece::Open { kind, header } => format!("<{kind} {header}>"),
                    Piece::Branch(header) => format!("<{header}>"),
                    Piece::Close => "</>".to_string(),
                })
                .collect::<String>()
        };
        assert_eq!(
            spell("a {#if f({x: '}'})}b{:else if  c}d{/if} {e}"),
            "[a ]<if f({x:'}'})>[b]<:else if c>[d]</>[ {e}]"
        );
        assert_eq!(spell("{#each a as { b }}"), "[]<repeat each a as {b}>[]");
        assert_eq!(
            spell("{{#if x}} {#snippet y()}"),
            "[{{#if x}} {#snippet y()}]"
        );
    }
}
