//! Python computes a default value once and keeps it with the function: `def f(x, seen=[])`.
//! Two such functions do not share what they keep, so one cannot stand for the other.
use super::*;

/// The functions with a default value that can change or that is computed.
pub(super) fn kept_by_function(il: &Il) -> Vec<Span> {
    let source = il
        .source
        .as_deref()
        .filter(|_| il.meta.lang == Lang::Python);
    let Some(source) = source.map(|source| source.bytes()) else {
        return Vec::new();
    };
    let functions = il.nodes.iter().filter(|node| node.kind == NodeKind::Func);
    let spans = functions.map(|node| node.span);
    let keeps = |span: &Span| {
        let text = source.get(span.start_byte as usize..span.end_byte as usize);
        text.is_some_and(keeps_default)
    };
    spans.filter(keeps).collect()
}

/// Reads the parameters of `def name(..)` and looks for a bracket in a default value.
fn keeps_default(function: &[u8]) -> bool {
    if !function.starts_with(b"def") && !function.starts_with(b"async") {
        return false;
    }
    let (mut depth, mut in_default) = (0, false);
    let mut quote = None;
    let mut last = b' ';
    let mut bytes = function.iter().copied();
    while let Some(byte) = bytes.next() {
        match (quote, byte) {
            (Some(_), b'\\') => drop(bytes.next()),
            (Some(open), _) if open == byte => quote = None,
            (Some(_), _) => {}
            (None, b'"' | b'\'') => quote = Some(byte),
            (None, b'#') => drop(bytes.by_ref().find(|&byte| byte == b'\n')),
            (None, b'(' | b'[' | b'{') => {
                // `(0, 0)` is a constant unless it holds something else.
                let is_tuple = byte == b'('
                    && !matches!(last, b')' | b']' | b'_')
                    && !last.is_ascii_alphanumeric();
                if in_default && !is_tuple {
                    return true;
                }
                depth += 1;
            }
            (None, b')' | b']' | b'}') => {
                depth -= 1;
                if depth == 0 {
                    return false;
                }
            }
            (None, b'=') if depth == 1 => in_default = true,
            (None, b',') if depth == 1 => in_default = false,
            _ => {}
        }
        if !byte.is_ascii_whitespace() {
            last = byte;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::keeps_default;

    #[test]
    fn a_default_with_a_bracket_is_kept() {
        for kept in [
            "def f(x, y=[]): pass",
            "def f(x, *, y: List[int] = {}): pass",
            "def f(x, y=(0, [])): pass",
            "def f(x, y=(0, g(1))): pass",
            "async def f(x='(', # (\n y=g(1)): pass",
        ] {
            assert!(keeps_default(kept.as_bytes()), "{kept}");
        }
        for plain in [
            "def f(x, y=3): return [y]",
            "def f(x: List[int], y=None, z: Dict[str, int] = None): return g(x=[])",
            "def f(x='[', y=\"\\\"(\"): pass",
            "def f(x, y=(0, 0), z=1): pass",
        ] {
            assert!(!keeps_default(plain.as_bytes()), "{plain}");
        }
    }
}
