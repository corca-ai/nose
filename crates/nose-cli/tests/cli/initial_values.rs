//! Exact claims about outer variables with equal initial values, and about functions
//! that return more than one value.
use super::outer_names::check;

/// `aa` and `bb` do the same with `P` and with `Q`.
fn python(setup: &str, body: &str) -> String {
    let other = body.replace('P', "Q");
    format!("{setup}\n\ndef aa(x):\n    {body}\n\ndef bb(x):\n    {other}\n")
}

fn javascript(setup: &str, body: &str) -> String {
    let other = body.replace('P', "Q");
    format!("{setup}\nfunction aa(x) {{ {body} }}\nfunction bb(x) {{ {other} }}\n")
}

#[test]
fn two_collections_that_start_equal_are_two_collections() {
    let filled = |more: &str| {
        let setup = format!("P = [1, 2, 3]\nQ = [1, 2, 3]\n{more}");
        python(&setup, "return P[x] + x * 2")
    };
    check(
        "initial_python",
        "a.py",
        &[
            (
                false,
                python("P = []\nQ = []", "P.append(x)\n    return x + 1"),
            ),
            (false, python("P = []\nQ = []", "return len(P) + x * 2")),
            (true, filled("")),
            (false, filled("P.append(4)")),
            (false, filled("del P[0]")),
            (false, filled("R = P")),
            (false, filled("def g():\n    return P")),
            (false, filled("def g():\n    P.foo()")),
            (false, filled("def g():\n    a = P\n    a.append(5)")),
        ],
    );
    let filled = |more: &str| {
        let setup = format!("const P = [1, 2, 3], Q = [1, 2, 3];\n{more}");
        javascript(&setup, "return P[x] + x * 2;")
    };
    check(
        "initial_javascript",
        "a.js",
        &[
            (
                false,
                javascript("const P = [], Q = [];", "P.push(x); return x + 1;"),
            ),
            (
                false,
                javascript("const P = {}, Q = {};", "return P[x] + x * 2;"),
            ),
            (true, filled("")),
            (false, filled("delete P[0];")),
            (false, filled("function g() { P.push(5); }")),
        ],
    );
}

#[test]
fn a_swift_var_is_no_constant() {
    let class = |fields: &str, body: &str| {
        let other = body.replace('P', "Q");
        format!(
            "class A {{\n {fields}\n func aa(_ x: Int) -> Int {{\n  {body}\n }}\n \
             func bb(_ x: Int) -> Int {{\n  {other}\n }}\n}}\n"
        )
    };
    let lists = "var P: [Int] = []\n var Q: [Int] = []";
    check(
        "initial_swift",
        "a.swift",
        &[
            (false, class(lists, "P.append(x + 1); return x")),
            (false, class(lists, "return P.count + x * 2")),
            (false, class("var P = 0\n var Q = 0", "return P + x * 2")),
            (true, class("let P = 7\n let Q = 7", "return P + x * 2")),
        ],
    );
}

#[test]
fn every_value_that_go_returns_counts() {
    let pair = |a: &str, b: &str| {
        let function = |name: &str, body: &str| {
            format!("func {name}(e *E, x int) (int, bool) {{\n {body}\n}}\n")
        };
        format!("package p\n{}{}", function("aa", a), function("bb", b))
    };
    check(
        "go_return",
        "a.go",
        &[
            (true, pair("return e.a + x, e.ok", "return x + e.a, e.ok")),
            (false, pair("return e.a + x, e.ok", "return e.a + x, e.no")),
            (false, pair("return e.a + x, true", "return e.a + x, false")),
            (
                false,
                pair(
                    "if x > 3 { return e.a, true }; return x + 5, true",
                    "if x > 3 { return e.a, true }; return x + 5, false",
                ),
            ),
        ],
    );
}
