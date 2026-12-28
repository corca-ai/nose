//! The names in the decorators of a Python function.
use super::*;

/// The outer names in the decorators above the function that starts at `start`, or `None` if they
/// are not found.
pub(super) fn names(source: &[u8], start: usize) -> Option<Vec<(String, Use)>> {
    // The file may be far longer than the decorators, so only their lines become text.
    let lines = source.get(..start)?.rsplit(|&byte| byte == b'\n');
    let lines = lines.map(|line| std::str::from_utf8(line).unwrap_or("").trim());
    // From the function upwards, `open` counts the brackets of the last decorator that is not whole.
    let (mut part, mut open) = (Vec::new(), 0);
    let mut whole = 0;
    for line in lines.filter(|line| !line.is_empty() && !line.starts_with('#')) {
        let count = |brackets: [u8; 3]| line.bytes().filter(|it| brackets.contains(it)).count();
        open += count(*b")]}") as isize - count(*b"([{") as isize;
        part.push(line);
        if open == 0 {
            if !line.starts_with('@') {
                break;
            }
            whole = part.len();
        }
    }
    if whole == 0 || open != 0 {
        return None;
    }
    part.truncate(whole);
    part.reverse();
    let text = part.join("\n");
    let is_code = every_name::code(Lang::Python, &text);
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
