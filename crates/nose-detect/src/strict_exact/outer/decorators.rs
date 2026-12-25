//! The names in the decorators of a Python function.
use super::*;

/// The outer names in the decorators above the function that starts at `start`, or `None` if they
/// are not found.
pub(super) fn names(source: &[u8], start: usize) -> Option<Vec<(String, Use)>> {
    let before = std::str::from_utf8(source.get(..start)?).ok()?;
    let lines = before.trim_end_matches([' ', '\t']).lines().rev();
    let lines = lines.map(str::trim);
    let is_whole = |text: &str| {
        let count = |brackets: [char; 3]| text.matches(brackets).count();
        count(['(', '[', '{']) == count([')', ']', '}'])
    };
    // From the function upwards, `part` is the end of a decorator so far.
    let (mut text, mut part) = (String::new(), String::new());
    for line in lines.filter(|line| !line.is_empty() && !line.starts_with('#')) {
        part = format!("{line}\n{part}");
        if is_whole(&part) {
            if !line.starts_with('@') {
                break;
            }
            text = std::mem::take(&mut part) + &text;
        }
    }
    if text.is_empty() || !is_whole(&part) {
        return None;
    }
    let is_code = every_name::code(&text);
    let names = same_source::words(&text).filter(|&(at, word)| {
        let after = text[at + word.len()..].trim_start();
        let is_keyword = after.starts_with('=') && !after.starts_with("==");
        let is_prefix = text[at + word.len()..].starts_with(['"', '\'']);
        is_code[at]
            && !text[..at].ends_with('.')
            && !is_keyword
            && !is_prefix
            && !word.starts_with(|c: char| c.is_ascii_digit())
    });
    Some(
        names
            .map(|(_, word)| (word.to_string(), Use::Read))
            .collect(),
    )
}
