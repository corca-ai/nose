use super::*;
use nose_il::{Interner, Lang, UnitKind};

/// One unit per entry: file, first and last line, language, value, type digest.
fn units(rows: &[(&str, u32, u32, Lang, u64, u64)]) -> Vec<UnitFeat> {
    let interner = Interner::new();
    let source = b"def f(x):\n    return x * x + 7\n";
    let il =
        nose_frontend::lower_source(nose_il::FileId(0), "f.py", source, Lang::Python, &interner);
    let options = crate::DetectOptions {
        min_tokens: 1,
        min_lines: 1,
        ..Default::default()
    };
    let il = il.unwrap();
    rows.iter()
        .map(|&(path, start, end, lang, value, meaning)| {
            let mut unit = crate::units_of_file(&il, &interner, &options).remove(0);
            unit.path = path.into();
            (unit.start_line, unit.end_line) = (start, end);
            unit.lang = lang;
            unit.exact_safe = true;
            unit.value = vec![value; 4];
            unit.unread.meaning = meaning;
            unit
        })
        .collect()
}

#[test]
fn a_similar_member_does_not_hide_an_equal_pair() {
    let units = units(&[
        ("a", 1, 9, Lang::Java, 1, 5),
        ("b", 1, 9, Lang::Java, 1, 5),
        ("c", 1, 9, Lang::Java, 2, 5),
        ("d", 1, 9, Lang::Java, 1, 6),
    ]);
    let claims = claims(&[0, 1, 2, 3], &units);
    assert_eq!(claims.similar, Some(vec![0, 1, 2, 3]));
    assert_eq!(claims.exact, [[0, 1]]);
}

#[test]
fn functions_speak_for_their_bodies() {
    let mut units = units(&[
        ("a", 1, 9, Lang::Java, 1, 5),
        ("b", 1, 9, Lang::Java, 1, 5),
        ("a", 2, 8, Lang::Java, 1, 0),
        ("b", 1, 9, Lang::Java, 1, 0),
    ]);
    units[2].kind = UnitKind::Block;
    units[3].kind = UnitKind::Block;
    let claims = claims(&[0, 1, 2, 3], &units);
    assert_eq!(claims.similar, None);
    assert_eq!(claims.exact, [[0, 1]]);
}

#[test]
fn another_language_agrees_with_each_type_but_the_types_stay_apart() {
    let units = units(&[
        ("a", 1, 9, Lang::Java, 1, 5),
        ("b", 1, 9, Lang::Java, 1, 6),
        ("c", 1, 9, Lang::Python, 1, 0),
    ]);
    let split = claims(&[0, 1, 2], &units);
    assert_eq!(split.similar, Some(vec![0, 1, 2]));
    assert_eq!(split.exact, [[0, 2], [1, 2]]);
    let whole = claims(&[0, 2], &units);
    assert_eq!(whole.similar, None);
    assert_eq!(whole.exact, [[0, 2]]);
}
