//! The cached binding lookup must answer exactly like the rule it replaced,
//! which rescanned the source prefix for every question.
use crate::js_ts::globals::file_prefix_has_binding_ident;
use crate::lower::Lowering;
use nose_il::{contains_js_identifier, is_js_identifier_continue, FileId, Interner, Lang};

fn old_rule(src: &[u8], end: usize, ident: &str) -> Option<bool> {
    if std::str::from_utf8(src).is_ok_and(|text| !old_contains_binding(text, ident)) {
        return Some(false);
    }
    let prefix = std::str::from_utf8(&src[..end]).ok()?;
    Some(old_contains_binding(prefix, ident))
}

fn old_contains_binding(text: &str, ident: &str) -> bool {
    let bounded = |idx: usize| !text[..idx].ends_with(is_js_identifier_continue);
    let starts_with_ident = |rest: &str| {
        rest.strip_prefix(ident)
            .is_some_and(|after| !after.starts_with(is_js_identifier_continue))
    };
    let keyword = ["const", "let", "var", "function", "class"]
        .iter()
        .any(|kw| {
            text.match_indices(kw).any(|(idx, _)| {
                let rest = &text[idx + kw.len()..];
                let name = rest.trim_start();
                let pattern = name.split('=').next().unwrap_or(name);
                bounded(idx)
                    && rest.starts_with(char::is_whitespace)
                    && (starts_with_ident(name)
                        || (name.starts_with(['{', '[']) && contains_js_identifier(pattern, ident)))
            })
        });
    let import = text.match_indices("import").any(|(idx, _)| {
        let rest = text[idx + "import".len()..].trim_start();
        let named = ["{ ", "{", ", ", " as "]
            .iter()
            .any(|before| rest.contains(&format!("{before}{ident}")));
        bounded(idx) && (starts_with_ident(rest) || named)
    });
    keyword || import
}

/// Compare every offset where a node can start, and offsets inside names too.
fn assert_same_answers(src: &[u8]) {
    let interner = Interner::new();
    for ident in ["Map", "Array"] {
        let lo = Lowering::new(FileId(0), src, Lang::TypeScript, &interner);
        let text = std::str::from_utf8(src);
        for end in (0..=src.len()).filter(|&end| text.map_or(true, |t| t.is_char_boundary(end))) {
            assert_eq!(
                file_prefix_has_binding_ident(&lo, end, ident),
                old_rule(src, end, ident),
                "{ident} before byte {end} of {:?}",
                String::from_utf8_lossy(src)
            );
        }
    }
}

#[test]
fn cached_binding_lookup_matches_the_prefix_rescan() {
    let tricky: [&[u8]; 12] = [
        b"",
        b"const MapLike = 1; Map; const Map = 2; Map",
        b"const MapLike = 1; new Map()",
        b"let { a, MapLike, Map } = x; Map",
        b"for (const { a } of xs) { Map; Array } y = 1; Map",
        b"const { a = Map, Array } = x; Array",
        b"import { MapLike } from 'a'; Map",
        b"reimport { Map }; import x from 'b'; f(x, Map); import Map from 'c'",
        b"/* const Map */ `let Array${Map}` // var\r\n\r\n Map",
        "const \u{3000}Map = 1; const é = '한글'; import 한, Array".as_bytes(),
        b"Map; // caf\xe9\nconst Map = 1; Map",
        b"const Map\xe9 = 1; const Array = 2",
    ];
    for src in tricky {
        assert_same_answers(src);
    }

    let pieces: [&[u8]; 24] = [
        b"const",
        b"let",
        b"var",
        b"function",
        b"class",
        b"import",
        b" ",
        b" ",
        b"\r\n",
        b"Map",
        b"Map",
        b"Array",
        b"Like",
        b"$",
        b"{",
        b"{ ",
        b"[",
        b"}",
        b", ",
        b" as ",
        b"=",
        b"//",
        "é\u{3000}".as_bytes(),
        b"\xff",
    ];
    let mut state = 0x9e37_79b9_u32;
    for _ in 0..1000 {
        let mut src = Vec::new();
        for _ in 0..16 {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            // Draw the invalid byte rarely, so most sources stay valid UTF-8.
            let pick = state as usize % (pieces.len() * 8);
            src.extend_from_slice(pieces[if pick == 0 { 23 } else { pick % 23 }]);
        }
        assert_same_answers(&src);
    }
}
