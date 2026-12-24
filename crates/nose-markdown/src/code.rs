//! Where a Markdown document holds code: fenced blocks and inline spans.
//!
//! Unit splitting, prose normalization, and code extraction all use this one scanner, so that
//! they agree on what is prose: a `# comment` in a shell block is no heading, and an unpaired
//! backtick cannot swallow the text up to the next one.

use regex::Regex;
use std::sync::LazyLock;

/// What may precede a fence on its line: indentation, quote marks, and list markers.
static CONTAINER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\s>]*(?:(?:[-*+]|\d{1,9}[.)])\s+)*").unwrap());
/// A line that starts another block, which ends any inline span.
static BLOCK_START: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(?:$|#{1,6}\s|(?:[-*+]|\d{1,9}[.)])\s)").unwrap());

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum LineKind {
    Prose,
    /// The first or last line of a fenced block.
    Fence,
    Code,
}

struct Fence {
    marker: char,
    len: usize,
}

impl Fence {
    fn opened_by(line: &str) -> Option<Fence> {
        let line = &line[CONTAINER.find(line)?.end()..];
        let marker = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
        let info = line.trim_start_matches(marker);
        let len = line.len() - info.len();
        // "```a``` b" is a line with an inline span.
        (len >= 3 && !(marker == '`' && info.contains('`'))).then_some(Fence { marker, len })
    }

    fn is_closed_by(&self, line: &str) -> bool {
        let line = line.trim_start_matches(|c: char| c.is_whitespace() || c == '>');
        let rest = line.trim_start_matches(self.marker);
        // A fence in a commented-out passage may share its last line with the comment's end.
        line.len() - rest.len() >= self.len && matches!(rest.trim(), "" | "-->")
    }
}

/// Classify every line of a document or of one of its sections. A fence that is never closed
/// opens no block here, so a stray marker does not hide the rest of the document.
pub(crate) fn classify_lines(lines: &[&str]) -> Vec<LineKind> {
    let mut kinds = vec![LineKind::Prose; lines.len()];
    // The shortest fence of backticks and of tildes that no later line closes. This keeps the
    // search for closing lines linear.
    let mut unclosed = [usize::MAX; 2];
    let mut at = 0;
    while at < lines.len() {
        let open = at;
        at += 1;
        let Some(fence) = Fence::opened_by(lines[open]) else {
            continue;
        };
        let unclosed = &mut unclosed[usize::from(fence.marker == '~')];
        if fence.len >= *unclosed {
            continue;
        }
        let Some(inside) = lines[at..].iter().position(|line| fence.is_closed_by(line)) else {
            *unclosed = fence.len;
            continue;
        };
        let close = at + inside;
        kinds[open] = LineKind::Fence;
        kinds[at..close].fill(LineKind::Code);
        kinds[close] = LineKind::Fence;
        at = close + 1;
    }
    kinds
}

/// Rewrite the prose blocks of a document. Each fenced block that `drop` accepts by its first
/// line becomes a paragraph break; any other is rewritten like prose.
pub(crate) fn map_prose(
    raw: &str,
    drop: impl Fn(&str) -> bool,
    mut rewrite: impl FnMut(&str) -> String,
) -> String {
    let lines = raw.lines().collect::<Vec<_>>();
    let (mut in_fence, mut dropped) = (false, false);
    let mut out = String::with_capacity(raw.len());
    let mut block = String::new();
    for (line, kind) in lines.iter().zip(classify_lines(&lines)) {
        if kind != LineKind::Prose || BLOCK_START.is_match(line) {
            out.push_str(&rewrite(&std::mem::take(&mut block)));
        }
        if kind == LineKind::Fence {
            in_fence = !in_fence;
            if in_fence {
                dropped = drop(line);
            }
        }
        if kind != LineKind::Prose && dropped {
            out.push('\n');
        } else {
            block.push_str(line);
            block.push('\n');
        }
    }
    out.push_str(&rewrite(&block));
    out
}

/// The contents of the fenced blocks, without the indentation of the block itself.
pub(crate) fn fenced_code(raw: &str) -> String {
    let lines = raw.lines().collect::<Vec<_>>();
    let mut out = String::new();
    let mut indent = 0;
    for (line, kind) in lines.iter().zip(classify_lines(&lines)) {
        match kind {
            LineKind::Prose => {}
            LineKind::Fence => {
                indent = CONTAINER.find(line).map_or(0, |prefix| prefix.end());
            }
            LineKind::Code => {
                let own = line
                    .bytes()
                    .take(indent)
                    .take_while(|b| matches!(b, b' ' | b'\t' | b'>'))
                    .count();
                out.push_str(line[own..].trim_end());
                out.push('\n');
            }
        }
    }
    out
}

/// Rewrite the inline code spans of one block. A span ends at the next run of as many
/// backticks as it starts with.
pub(crate) fn map_spans(block: &str, rewrite: impl Fn(&str) -> String) -> String {
    let mut out = String::with_capacity(block.len());
    let mut rest = block;
    while let Some(open) = rest.find('`') {
        let escaped = rest[..open].ends_with('\\');
        let len = if escaped { 1 } else { run_len(&rest[open..]) };
        let after = &rest[open + len..];
        match closing_run(after, len).filter(|_| !escaped) {
            Some(end) => {
                out.push_str(&rest[..open]);
                out.push_str(&rewrite(&after[..end]));
                rest = &after[end + len..];
            }
            None => {
                out.push_str(&rest[..open + len]);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn run_len(text: &str) -> usize {
    text.bytes().take_while(|&b| b == b'`').count()
}

fn closing_run(text: &str, len: usize) -> Option<usize> {
    let mut from = 0;
    while let Some(found) = text[from..].find('`') {
        let at = from + found;
        let run = run_len(&text[at..]);
        if run == len {
            return Some(at);
        }
        from = at + run;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str) -> String {
        let lines = source.lines().collect::<Vec<_>>();
        let letter = |kind: &LineKind| match kind {
            LineKind::Prose => 'p',
            LineKind::Fence => 'f',
            LineKind::Code => 'c',
        };
        classify_lines(&lines).iter().map(letter).collect()
    }

    #[test]
    fn fences_close_with_their_own_marker() {
        for (source, expected) in [
            ("a\n```sh\n# b\n```\nc", "pfcfp"),
            ("````\n```\nx\n```\n````\nc", "fcccfp"),
            ("~~~\n```\n~~~\nc", "fcfp"),
            ("1. a\n   ```\n   b\n   ```\n2. c", "pfcfp"),
            ("- ```\n  b\n  ```", "fcf"),
            ("> ```\n> b\n> ```\nc", "fcfp"),
            ("```\nb\n``` c\n`````", "fccf"),
            ("<!-- a\n```\nb\n``` -->\nc", "pfcfp"),
            // Not closed, or not a fence.
            ("```sh\n# b", "pp"),
            ("```a``` b\nc\n```", "ppp"),
            ("``\nb\n``", "ppp"),
        ] {
            assert_eq!(kinds(source), expected, "{source:?}");
        }
    }

    #[test]
    fn unclosed_fences_stay_cheap() {
        let source = "```sh\n~~~sh\n````sh\n".repeat(40_000);
        assert!(kinds(&source).chars().all(|kind| kind == 'p'));
    }

    #[test]
    fn spans_close_with_a_run_of_equal_length() {
        for (block, expected) in [
            ("a `b` c", "a <b> c"),
            ("a ``b ` c`` d", "a <b ` c> d"),
            ("a ` b `` c", "a ` b `` c"),
            ("a \\` b `c` d", "a \\` b <c> d"),
            ("a `b\nc` d", "a <b\nc> d"),
        ] {
            assert_eq!(map_spans(block, |code| format!("<{code}>")), expected);
        }
    }

    #[test]
    fn fenced_code_drops_the_indentation_of_its_block() {
        let nested = "- a\n\n  ```py\n  if b:\n      c\n  ```\n";
        let top = "```py\nif b:\n    c\n```\n";
        assert_eq!(fenced_code(nested), "if b:\n    c\n");
        assert_eq!(fenced_code(nested), fenced_code(top));
    }
}
