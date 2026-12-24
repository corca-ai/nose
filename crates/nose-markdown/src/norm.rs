//! Normalization + tokenization for the character-n-gram substrate.
//!
//! Ported from the validated survey prototype (docs/markdown-dup-detection-algorithm-survey
//! -2026-06-18.md, harness `tmp/md-dup/src/lib.py`). The substrate is character n-grams of
//! NORMALIZED prose, which is what makes detection script-agnostic with no per-language
//! segmenter (word-token IR collapses on no-space scripts; char-grams do not).
//!
//! Normalization steps (each preserves rendered meaning for the fuzzy channel; none of these
//! folds is ever used to claim two texts are *identical* — see the honesty contract):
//!   strip Markdown markup → fullwidth→halfwidth fold → lowercase → collapse whitespace.
//! NOTE: full NFC/NFKC is a measured follow-up (would add `unicode-normalization`); the
//! fullwidth fold covers the dominant CJK width-variant case found in the corpus.

use crate::code;
use regex::Regex;
use std::sync::LazyLock;

static IMG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"!\[([^\]]*)\]\([^)]*\)").unwrap());
static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[([^\]]*)\]\([^)]*\)").unwrap());
static HEADING_HASH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^#{1,6}\s+").unwrap());
static EMPH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\*\*|__|\*|_|~~)").unwrap());
static LIST_MARK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*([-*+]|\d+\.)\s+").unwrap());
static BLOCKQUOTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\s*>\s?").unwrap());
// GFM table separator row (`|---|:--:|`): pure scaffolding, no content.
static TABLE_SEP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^[ \t|:-]*-[ \t|:-]*$").unwrap());
static WS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());
static DASHES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"-+").unwrap());
static CELL_EDGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t]*\|[ \t]*").unwrap());

/// True for characters from no-space scripts (CJK, Hangul, Thai) where there are no word
/// boundaries — these are tokenized per-character so char-grams capture local context.
pub fn is_nospace_char(c: char) -> bool {
    let o = c as u32;
    (0x3040..=0x30FF).contains(&o)   // Hiragana, Katakana
        || (0x3400..=0x9FFF).contains(&o) // CJK Unified Ideographs (+ ext A)
        || (0xF900..=0xFAFF).contains(&o) // CJK compat
        || (0xAC00..=0xD7A3).contains(&o) // Hangul syllables
        || (0x0E00..=0x0E7F).contains(&o) // Thai
}

/// Fold fullwidth ASCII forms (U+FF01..U+FF5E) and the ideographic space to their
/// halfwidth equivalents, so e.g. fullwidth `！` and `!` hash identically.
fn fold_width(s: &str) -> String {
    s.chars()
        .map(|c| {
            let o = c as u32;
            if (0xFF01..=0xFF5E).contains(&o) {
                char::from_u32(o - 0xFEE0).unwrap_or(c)
            } else if o == 0x3000 {
                ' '
            } else {
                c
            }
        })
        .collect()
}

/// Normalize a chunk of Markdown into the prose token stream the substrate operates on.
/// When `strip_md` is false, only width-fold + lowercase + whitespace-collapse is applied.
pub fn normalize_text(raw: &str, strip_md: bool) -> String {
    let mut t = raw.to_string();
    if strip_md {
        // Code between backtick fences is no prose. Code between tildes stays: whole manuals
        // write their examples that way, and copies of those are worth reporting too.
        t = code::map_prose(
            &t,
            |fence| fence.contains("```"),
            |block| {
                let block = IMG.replace_all(block, " ${1} ");
                let block = LINK.replace_all(&block, " ${1} ");
                code::map_spans(&block, |_| " ".to_string())
            },
        );
        t = HEADING_HASH.replace_all(&t, "").into_owned();
        t = BLOCKQUOTE.replace_all(&t, "").into_owned();
        t = LIST_MARK.replace_all(&t, "").into_owned();
        t = EMPH.replace_all(&t, "").into_owned();
        // Strip GFM table scaffolding: separator rows entirely, and cell-delimiter pipes
        // to spaces. Table pipes/separators are format, not content — keeping them makes
        // every table near-identical and drives over-merge across templated docs.
        t = TABLE_SEP.replace_all(&t, " ").into_owned();
        t = t.replace('|', " ");
    }
    let t = fold_width(&t).to_lowercase();
    WS.replace_all(t.trim(), " ").into_owned()
}

/// Concatenate the verbatim contents of fenced code blocks (kept separate from prose
/// because code and prose have different n-gram distributions — code/prose split).
pub fn extract_code(raw: &str) -> String {
    code::fenced_code(raw)
}

/// The text of a chunk as a reader sees it, the basis of an `exact` claim: words with their
/// case, inline code, and link targets. Only the spelling of the markup is unified: bullet and
/// emphasis characters, heading depth, table padding, and line wrapping. Fenced code is left
/// to [`extract_code`].
pub(crate) fn rendered_text(raw: &str) -> String {
    let text = code::map_prose(
        raw,
        |_| true,
        |block| {
            let block = HEADING_HASH.replace_all(block, "# ");
            let block = LIST_MARK.replace_all(&block, |mark: &regex::Captures| {
                let numbered = mark[1].starts_with(|c: char| c.is_ascii_digit());
                if numbered {
                    "1. "
                } else {
                    "- "
                }
            });
            let block = TABLE_SEP.replace_all(&block, |row: &regex::Captures| {
                DASHES.replace_all(&row[0], "-").into_owned()
            });
            let block = CELL_EDGE.replace_all(&block, "|");
            unify_emphasis(&block)
        },
    );
    WS.replace_all(text.trim(), " ").into_owned()
}

/// Spell `_emphasis_` as `*emphasis*`, but not the underscore of `snake_case` or of code.
fn unify_emphasis(block: &str) -> String {
    let mut out = String::with_capacity(block.len());
    let mut before = None;
    let mut chars = block.chars().peekable();
    let mut code = false;
    while let Some(c) = chars.next() {
        code ^= c == '`';
        let in_word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        let emphasis = c == '_' && !code && !(in_word(before) && in_word(chars.peek().copied()));
        out.push(if emphasis { '*' } else { c });
        before = Some(c);
    }
    out
}

/// Script-aware word tokens: spaced scripts → words; no-space scripts → per-character.
pub fn word_tokens(norm: &str) -> Vec<String> {
    word_token_slices(norm).map(str::to_string).collect()
}

/// The same token boundaries without allocating strings, also used by admission.
pub(crate) fn word_token_slices(norm: &str) -> impl Iterator<Item = &str> {
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\w+").unwrap());
    WORD.find_iter(norm).flat_map(|m| {
        let w = m.as_str();
        let per_character = w.chars().any(is_nospace_char);
        w.split_inclusive(move |_| per_character)
    })
}

/// Character n-grams over the normalized string (the universal substrate). Operates on
/// Unicode scalar values, not bytes, so multibyte scripts are not split mid-character.
pub fn char_ngrams(norm: &str) -> Vec<String> {
    let chars: Vec<char> = norm.chars().collect();
    gram_slices(&chars)
        .map(|gram| gram.iter().collect())
        .collect()
}

/// One gram per position, or the whole text if it is shorter than any.
pub(crate) fn gram_slices(chars: &[char]) -> impl Iterator<Item = &[char]> {
    let short = !chars.is_empty() && chars.len() < gram_size_at(chars);
    (0..chars.len())
        .filter_map(|at| chars[at..].get(..gram_size_at(&chars[at..])))
        .chain(short.then_some(chars))
}

/// Size of the gram at the start of `chars`: 3 where that touches a no-space script (CJK/Thai),
/// else 5 (the measured Latin/CJK optima from the survey). The choice depends on nothing but
/// the passage itself, so a passage has the same grams in every document, whatever the mix of
/// scripts around it.
fn gram_size_at(chars: &[char]) -> usize {
    if chars.iter().take(3).any(|&c| is_nospace_char(c)) {
        3
    } else {
        5
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_markdown_and_lowercases() {
        let s = "# Hello World\n\nSome **bold** and `code` and [a link](http://x).";
        let n = normalize_text(s, true);
        assert!(n.contains("hello world"));
        assert!(n.contains("bold")); // emphasis markers gone, word kept
        assert!(n.contains("a link")); // link text kept, url dropped
        assert!(!n.contains("http")); // url dropped
        assert!(!n.contains('#') && !n.contains('*') && !n.contains('`'));
    }

    #[test]
    fn formatting_only_change_is_invariant() {
        let a = normalize_text("- item one\n- item two", true);
        let b = normalize_text("* item one\n* item two", true); // bullet marker swap
        assert_eq!(a, b);
        let c = normalize_text("**x** and _y_", true);
        let d = normalize_text("__x__ and *y*", true); // emphasis style swap
        assert_eq!(c, d);
    }

    #[test]
    fn fullwidth_folds_to_halfwidth() {
        // fullwidth "ABC!" → "abc!"
        let n = normalize_text("ＡＢＣ！", true);
        assert_eq!(n, "abc!");
    }

    #[test]
    fn cjk_tokenizes_per_character() {
        let toks = word_tokens("안녕하세요");
        assert_eq!(toks.len(), 5); // each Hangul syllable a token
        assert_eq!(char_ngrams("안녕하세요 세계")[0], "안녕하");
        assert_eq!(char_ngrams("hello world this is latin prose")[0], "hello");
    }

    #[test]
    fn char_ngrams_are_unicode_safe() {
        let g = char_ngrams("héllo w");
        assert_eq!(g[0], "héllo"); // 5 scalar values, not bytes
        assert_eq!(g.len(), 3);
        assert_eq!(char_ngrams("hé"), ["hé"]);
        assert!(char_ngrams("").is_empty());
    }

    #[test]
    fn a_passage_has_the_same_grams_beside_any_script() {
        let passage = "서버를 재시작한 뒤 restart the worker 상태를 확인합니다";
        let latin = format!("{passage} {}", "and then some english prose ".repeat(20));
        let hangul = format!("{passage} {}", "그리고 다음 단계를 진행합니다 ".repeat(20));
        let (latin, hangul) = (char_ngrams(&latin), char_ngrams(&hangul));
        for gram in char_ngrams(passage) {
            assert!(latin.contains(&gram) && hangul.contains(&gram), "{gram}");
        }
    }

    #[test]
    fn rendered_text_unifies_only_the_spelling_of_markup() {
        for (a, b) in [
            ("- one\n- two", "* one\n+ two"),
            ("**x** and _y_", "__x__ and *y*"),
            ("## A\n\ntext\nwrapped", "# A\ntext wrapped"),
            ("| a | b |\n|---|---|", "|a|b|\n| ----- | - |"),
            ("1. a\n2. b", "1. a\n1. b"),
        ] {
            assert_eq!(rendered_text(a), rendered_text(b), "{a:?}");
        }
        for (a, b) in [
            ("run `rm -rf x`", "run `ls`"),
            ("see [a](b)", "see [a](c)"),
            ("Polish", "polish"),
            ("snake_case", "snake*case"),
            ("**x**", "x"),
        ] {
            assert_ne!(rendered_text(a), rendered_text(b), "{a:?}");
        }
    }

    #[test]
    fn extract_code_keeps_code_separate() {
        let s = "intro\n```rust\nlet x = 1;\n```\noutro";
        let code = extract_code(s);
        assert!(code.contains("let x = 1;"));
        let prose = normalize_text(s, true);
        assert!(prose.contains("intro") && prose.contains("outro"));
        assert!(!prose.contains("let x")); // code dropped from prose
    }

    #[test]
    fn strips_table_scaffolding() {
        let n = normalize_text("| Method | GET |\n|---|---|\n| Path | /x |", true);
        assert!(!n.contains('|'), "pipes removed: {n}");
        assert!(!n.contains("---"), "separator removed: {n}");
        assert!(n.contains("method") && n.contains("get") && n.contains("path"));
        // Two tables with identical scaffolding but different content do NOT collapse to equal.
        let a = normalize_text("| k | v |\n|---|---|\n| Method | GET |", true);
        let b = normalize_text("| k | v |\n|---|---|\n| Method | POST |", true);
        assert_ne!(a, b);
    }
}
