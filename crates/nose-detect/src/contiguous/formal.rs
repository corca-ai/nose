use super::Stream;

// Compare literal lines, including indentation, without pretending to know
// the semantics of a proof. Each word contributes one position to the size
// floor. The line digest prevents a suffix from hiding a changed guard.
pub(super) fn stream(mut s: Stream) -> Stream {
    let Some(text) = s.source.as_ref().and_then(|source| source.text().ok()) else {
        return s;
    };
    let comment = if s.lang == nose_il::Lang::Lean {
        "--"
    } else {
        r"\*"
    };
    for (index, line) in text.lines().enumerate() {
        let number = index as u32 + 1;
        let code = !line.trim().is_empty() && !line.trim_start().starts_with(comment);
        let tag = nose_il::stable_symbol_hash(line);
        for pos in 0..line.split_whitespace().count().max(1) {
            s.tags.push(tag.wrapping_add(pos as u64));
            s.start.push(number);
            s.end.push(number);
            s.op.push(code);
        }
    }
    s
}
