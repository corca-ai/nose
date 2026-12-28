//! `exact` compares when calls run, also if their results are kept in variables first.
use super::outer_names::{check, claimed};

fn python(a: &str, b: &str) -> String {
    let body = |text: &str| text.replace("; ", "\n    ");
    format!(
        "from m import f, g, h\ndef aa(x, o):\n    {}\n\ndef bb(x, o):\n    {}\n",
        body(a),
        body(b)
    )
}

#[test]
fn calls_in_another_order_are_not_exact() {
    let pairs = [
        (
            "a = g(x); b = h(x); return f(a, b)",
            "b = h(x); a = g(x); return f(a, b)",
        ),
        (
            "a = o.g(x); b = o.h(x); return f(a, b)",
            "b = o.h(x); a = o.g(x); return f(a, b)",
        ),
        (
            "return [f(g(x), h(x)), 1]",
            "b = h(x); a = g(x); return [f(a, b), 1]",
        ),
        ("a = g(x); return [h(x), a, 1]", "return [h(x), g(x), 1]"),
        (
            "a = g(x); h(x); return [a, 1, 2]",
            "h(x); a = g(x); return [a, 1, 2]",
        ),
    ];
    let cases = pairs.map(|(a, b)| (false, python(a, b)));
    check("call_order_differs", "a.py", &cases);
}

#[test]
fn a_kept_result_in_the_same_order_is_exact() {
    let pairs = [
        (
            "return [f(g(x), h(x)), 1]",
            "a = g(x); b = h(x); return [f(a, b), 1]",
        ),
        ("return f(g(x)), 1", "a = g(x); return (f(a), 1)"),
        (
            "a = g(x); b = x * 2; return f(a, b)",
            "b = x * 2; a = g(x); return f(a, b)",
        ),
        (
            "a = [x, o]; b = g(x); return [a, b, 1]",
            "b = g(x); a = [x, o]; return [a, b, 1]",
        ),
    ];
    let cases = pairs.map(|(a, b)| (true, python(a, b)));
    check("call_order_equal", "a.py", &cases);
}

#[test]
fn a_go_string_length_is_in_bytes() {
    let go = |kind: &str| {
        format!("package p\nfunc aa(s {kind}) int {{\n\tn := len(s)\n\treturn n*3 + 1\n}}\n")
    };
    let python =
        |kind: &str| format!("def bb(s: {kind}) -> int:\n    n = len(s)\n    return n * 3 + 1\n");
    let equal = |tag, a: &str, b: &str| claimed(tag, &[("a.go", &go(a)), ("b.py", &python(b))]);
    assert!(!equal("go_string_length", "string", "str"));
    assert!(equal("go_slice_length", "[]int", "list"));
    let two = format!(
        "{}{}",
        go("string"),
        go("string").replace("package p", "").replace("aa", "bb")
    );
    check("go_string_lengths", "a.go", &[(true, two)]);
}
