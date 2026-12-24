//! Splitting CSS source text into the tokens that a style depends on.

/// The tokens of a declaration's value, split at whitespace outside strings and parentheses.
/// A comma or slash belongs to the token before it, however it is spaced: `a , b` is `a,` `b`.
/// Strings and URLs keep their exact spelling; comments are left out.
pub(crate) fn value_tokens(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut token = String::new();
    let mut depth = 0u32;
    let mut space = false;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some(after) = skip_comment(rest) {
            rest = after;
            space = true;
            continue;
        }
        if c.is_whitespace() {
            space = true;
            rest = &rest[c.len_utf8()..];
            continue;
        }
        let is_separator = depth == 0 && matches!(c, ',' | '/');
        if std::mem::take(&mut space) && !token.is_empty() {
            if depth > 0 {
                token.push(' ');
            } else if !is_separator && token != "!" {
                tokens.push(std::mem::take(&mut token));
            }
        }
        let len = match c {
            '"' | '\'' => string_len(rest, c),
            '\\' => c.len_utf8() + rest[1..].chars().next().map_or(0, char::len_utf8),
            '(' if ends_with_url(&token) => url_len(rest),
            _ => c.len_utf8(),
        };
        token.push_str(&rest[..len]);
        rest = &rest[len..];
        match c {
            // A whole `(…)` was read for a URL.
            '(' if len == 1 => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if is_separator => tokens.push(std::mem::take(&mut token)),
            _ => {}
        }
    }
    if !token.is_empty() {
        tokens.push(token);
    }
    if let Some(last) = tokens.last_mut() {
        if let Some(value) = last.to_ascii_lowercase().strip_suffix("!important") {
            last.truncate(value.len());
            if last.is_empty() {
                tokens.pop();
            }
            tokens.push("!important".to_string());
        }
    }
    tokens
}

/// `text` without comments, and with each run of whitespace as one space.
pub(super) fn head_text(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some(after) = skip_comment(rest) {
            out.push(' ');
            rest = after;
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    super::normalize_ws(&out)
}

/// The text after the comment that `text` starts with.
fn skip_comment(text: &str) -> Option<&str> {
    let body = text.strip_prefix("/*")?;
    Some(body.split_once("*/").map_or("", |(_, after)| after))
}

/// Length of the string literal that `text` starts with.
fn string_len(text: &str, quote: char) -> usize {
    let mut escaped = false;
    for (at, c) in text.char_indices().skip(1) {
        if std::mem::take(&mut escaped) {
            continue;
        }
        if c == quote {
            return at + 1;
        }
        escaped = c == '\\';
    }
    text.len()
}

fn ends_with_url(token: &str) -> bool {
    let start = token.len().saturating_sub(3);
    token
        .get(start..)
        .is_some_and(|name| name.eq_ignore_ascii_case("url"))
}

/// Length of the `(…)` of a URL, whose content is not made of tokens.
fn url_len(text: &str) -> usize {
    let mut at = 1;
    while let Some(c) = text[at..].chars().next() {
        at += match c {
            ')' => return at + 1,
            '"' | '\'' => string_len(&text[at..], c),
            '\\' => 1 + text[at + 1..].chars().next().map_or(0, char::len_utf8),
            _ => c.len_utf8(),
        };
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_split_into_tokens() {
        for (text, expected) in [
            ("1px 2px", vec!["1px", "2px"]),
            ("a , b,c", vec!["a,", "b,", "c"]),
            ("12px/1.5 Arial", vec!["12px/", "1.5", "Arial"]),
            ("12px / 1.5  Arial", vec!["12px/", "1.5", "Arial"]),
            ("\"a   b\" 'c'", vec!["\"a   b\"", "'c'"]),
            ("calc( 1px  + 2px )", vec!["calc( 1px + 2px )"]),
            ("url(a  b/c,d) x", vec!["url(a  b/c,d)", "x"]),
            ("url(data:a;b,c)", vec!["url(data:a;b,c)"]),
            ("red /* x, y */ blue", vec!["red", "blue"]),
            ("0 ! important", vec!["0", "!important"]),
            ("0!IMPORTANT", vec!["0", "!important"]),
            ("\"\\\" ,\" b", vec!["\"\\\" ,\"", "b"]),
            ("", vec![]),
        ] {
            assert_eq!(value_tokens(text), expected, "{text}");
        }
    }

    #[test]
    fn heads_lose_comments_and_spacing() {
        assert_eq!(head_text("@media  a /* b */ ,\n c"), "@media a , c");
    }
}
