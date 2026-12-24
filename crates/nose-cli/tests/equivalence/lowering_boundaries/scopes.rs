//! An inner variable that hides an outer one of the same name is a variable of its own.

use super::*;

#[test]
fn rust_inner_variables_do_not_change_the_outer_one() {
    assert_lowering_cases(
        Lang::Rust,
        &[
            LoweringCase {
                construct: "match arm",
                source: "fn f(a: i32, b: i32, xs: Vec<(i32, i32)>) -> i32 {\n    let v = a;\n    let mut s = 0;\n    s += match b { 0 => 1, v => v * 2 };\n    s + v\n}\n",
                same: &["fn f(a: i32, b: i32, xs: Vec<(i32, i32)>) -> i32 {\n    let v = a;\n    let mut s = 0;\n    s += match b { 0 => 1, w => w * 2 };\n    s + v\n}\n"],
                different: &["fn f(a: i32, b: i32, xs: Vec<(i32, i32)>) -> i32 {\n    let mut v = a;\n    let mut s = 0;\n    s += match b { 0 => 1, w => { v = w; v * 2 } };\n    s + v\n}\n"],
            },
            LoweringCase {
                construct: "block",
                source: "fn f(a: i32, b: i32, xs: Vec<(i32, i32)>) -> i32 {\n    let v = a;\n    let mut s = 0;\n    if s > b { let v = b; s += v * 3; }\n    s + v\n}\n",
                same: &["fn f(a: i32, b: i32, xs: Vec<(i32, i32)>) -> i32 {\n    let v = a;\n    let mut s = 0;\n    if s > b { let w = b; s += w * 3; }\n    s + v\n}\n"],
                different: &["fn f(a: i32, b: i32, xs: Vec<(i32, i32)>) -> i32 {\n    let mut v = a;\n    let mut s = 0;\n    if s > b { v = b; s += v * 3; }\n    s + v\n}\n"],
            },
            LoweringCase {
                construct: "value of the outer one",
                source: "fn f(a: i32, b: i32, xs: Vec<(i32, i32)>) -> i32 {\n    let v = a;\n    let mut s = 0;\n    if s > b { s += v; let v = b; s += v * 3; }\n    s + v\n}\n",
                same: &["fn f(a: i32, b: i32, xs: Vec<(i32, i32)>) -> i32 {\n    let v = a;\n    let mut s = 0;\n    if s > b { s += v; let w = b; s += w * 3; }\n    s + v\n}\n"],
                different: &["fn f(a: i32, b: i32, xs: Vec<(i32, i32)>) -> i32 {\n    let v = a;\n    let mut s = 0;\n    if s > b { let w = b; s += w; s += w * 3; }\n    s + v\n}\n"],
            },
            LoweringCase {
                construct: "two inner scopes",
                source: "fn f(a: i32, b: i32, xs: Vec<(i32, i32)>) -> i32 {\n    let v = a;\n    let mut s = 0;\n    if s > b { let v = b; if v > 1 { let v = s; s += v; } s += v * 3; }\n    s + v\n}\n",
                same: &["fn f(a: i32, b: i32, xs: Vec<(i32, i32)>) -> i32 {\n    let v = a;\n    let mut s = 0;\n    if s > b { let w = b; if w > 1 { let u = s; s += u; } s += w * 3; }\n    s + v\n}\n"],
                different: &["fn f(a: i32, b: i32, xs: Vec<(i32, i32)>) -> i32 {\n    let v = a;\n    let mut s = 0;\n    if s > b { let mut w = b; if w > 1 { w = s; s += w; } s += w * 3; }\n    s + v\n}\n"],
            },
            LoweringCase {
                construct: "loop",
                source: "fn f(a: i32, b: i32, xs: Vec<(i32, i32)>) -> i32 {\n    let v = a;\n    let mut s = 0;\n    for (v, _) in xs { s += v; }\n    s + v\n}\n",
                same: &["fn f(a: i32, b: i32, xs: Vec<(i32, i32)>) -> i32 {\n    let v = a;\n    let mut s = 0;\n    for (w, _) in xs { s += w; }\n    s + v\n}\n"],
                different: &["fn f(a: i32, b: i32, xs: Vec<(i32, i32)>) -> i32 {\n    let mut v = a;\n    let mut s = 0;\n    for (w, _) in xs { v = w; s += v; }\n    s + v\n}\n"],
            },
            LoweringCase {
                construct: "closure",
                source: "fn f(a: i32, b: i32, xs: Vec<(i32, i32)>) -> i32 {\n    let v = a;\n    let mut s = 0;\n    s += xs.iter().map(|(v, _)| v * 3).sum::<i32>();\n    s + v\n}\n",
                same: &[],
                different: &["fn f(a: i32, b: i32, xs: Vec<(i32, i32)>) -> i32 {\n    let mut v = a;\n    let mut s = 0;\n    s += xs.iter().map(|(w, _)| { v = w; v * 3 }).sum::<i32>();\n    s + v\n}\n"],
            },
            LoweringCase {
                construct: "declaration in a closure",
                source: "fn f(a: i32, b: i32, xs: Vec<(i32, i32)>) -> i32 {\n    let v = a;\n    let mut s = 0;\n    s += xs.iter().map(|w| { let v = w.0; v * 3 + w.1 }).sum::<i32>();\n    s + v\n}\n",
                same: &["fn f(a: i32, b: i32, xs: Vec<(i32, i32)>) -> i32 {\n    let v = a;\n    let mut s = 0;\n    s += xs.iter().map(|w| { let u = w.0; u * 3 + w.1 }).sum::<i32>();\n    s + v\n}\n"],
                different: &["fn f(a: i32, b: i32, xs: Vec<(i32, i32)>) -> i32 {\n    let mut v = a;\n    let mut s = 0;\n    s += xs.iter().map(|w| { v = w.0; v * 3 + w.1 }).sum::<i32>();\n    s + v\n}\n"],
            },
        ],
    );
}

#[test]
fn swift_inner_variables_do_not_change_the_outer_one() {
    assert_lowering_cases(
        Lang::Swift,
        &[
            LoweringCase {
                construct: "block",
                source: "func f(a: Int, b: Int, xs: [Int]) -> Int {\n    let v = a\n    var s = 0\n    if s > b { let v = b; s += v * 3 }\n    return s + v\n}\n",
                same: &["func f(a: Int, b: Int, xs: [Int]) -> Int {\n    let v = a\n    var s = 0\n    if s > b { let u = b; s += u * 3 }\n    return s + v\n}\n"],
                different: &["func f(a: Int, b: Int, xs: [Int]) -> Int {\n    var v = a\n    var s = 0\n    if s > b { v = b; s += v * 3 }\n    return s + v\n}\n"],
            },
            LoweringCase {
                construct: "loop",
                source: "func f(a: Int, b: Int, xs: [Int]) -> Int {\n    let v = a\n    var s = 0\n    for (_, v) in xs.enumerated() { s += v }\n    return s + v\n}\n",
                same: &["func f(a: Int, b: Int, xs: [Int]) -> Int {\n    let v = a\n    var s = 0\n    for (_, u) in xs.enumerated() { s += u }\n    return s + v\n}\n"],
                different: &["func f(a: Int, b: Int, xs: [Int]) -> Int {\n    var v = a\n    var s = 0\n    for (_, u) in xs.enumerated() { v = u; s += v }\n    return s + v\n}\n"],
            },
            LoweringCase {
                construct: "if let",
                source: "func f(a: Int, b: Int, xs: [Int]) -> Int {\n    let v = a\n    var s = 0\n    if let v = g(v) { s += v } else { s -= v }\n    return s + v\n}\n",
                same: &[],
                different: &["func f(a: Int, b: Int, xs: [Int]) -> Int {\n    var v = a\n    var s = 0\n    if let u = g(v) { v = u; s += v } else { s -= v }\n    return s + v\n}\n"],
            },
            LoweringCase {
                construct: "declaration in a closure",
                source: "func f(a: Int, b: Int, xs: [Int]) -> Int {\n    let v = a\n    var s = 0\n    s += xs.map { w in let v = w * 2; return v * 3 + w }.count\n    return s + v\n}\n",
                same: &["func f(a: Int, b: Int, xs: [Int]) -> Int {\n    let v = a\n    var s = 0\n    s += xs.map { w in let u = w * 2; return u * 3 + w }.count\n    return s + v\n}\n"],
                different: &["func f(a: Int, b: Int, xs: [Int]) -> Int {\n    var v = a\n    var s = 0\n    s += xs.map { w in v = w * 2; return v * 3 + w }.count\n    return s + v\n}\n"],
            },
        ],
    );
}

#[test]
fn go_inner_variables_do_not_change_the_outer_one() {
    assert_lowering_cases(
        Lang::Go,
        &[
            LoweringCase {
                construct: "block",
                source: "package p\n\nvar x int\n\nfunc f(a int, b int, xs []int) int {\n\tv := a\n\ts := 0\n\tif s > b {\n\t\tv := b\n\t\ts += v * 3\n\t}\n\treturn s + v\n}\n",
                same: &["package p\n\nvar x int\n\nfunc f(a int, b int, xs []int) int {\n\tv := a\n\ts := 0\n\tif s > b {\n\t\tw := b\n\t\ts += w * 3\n\t}\n\treturn s + v\n}\n"],
                different: &["package p\n\nvar x int\n\nfunc f(a int, b int, xs []int) int {\n\tv := a\n\ts := 0\n\tif s > b {\n\t\tv = b\n\t\ts += v * 3\n\t}\n\treturn s + v\n}\n"],
            },
            LoweringCase {
                construct: "if statement with a declaration",
                source: "package p\n\nvar x int\n\nfunc f(a int, b int, xs []int) int {\n\tv := a\n\ts := 0\n\tif v := b * 2; v > 3 {\n\t\ts += v\n\t}\n\treturn s + v\n}\n",
                same: &["package p\n\nvar x int\n\nfunc f(a int, b int, xs []int) int {\n\tv := a\n\ts := 0\n\tif w := b * 2; w > 3 {\n\t\ts += w\n\t}\n\treturn s + v\n}\n"],
                different: &["package p\n\nvar x int\n\nfunc f(a int, b int, xs []int) int {\n\tv := a\n\ts := 0\n\tif v = b * 2; v > 3 {\n\t\ts += v\n\t}\n\treturn s + v\n}\n"],
            },
            LoweringCase {
                construct: "store to a package variable",
                source: "package p\n\nvar x int\n\nfunc f(a int, b int, xs []int) int {\n\tv := a\n\ts := 0\n\tif s > b {\n\t\tx := b\n\t\ts += x * 3\n\t}\n\tx = b\n\treturn s + v\n}\n",
                same: &["package p\n\nvar x int\n\nfunc f(a int, b int, xs []int) int {\n\tv := a\n\ts := 0\n\tif s > b {\n\t\tw := b\n\t\ts += w * 3\n\t}\n\tx = b\n\treturn s + v\n}\n"],
                different: &["package p\n\nvar x int\n\nfunc f(a int, b int, xs []int) int {\n\tv := a\n\ts := 0\n\tif s > b {\n\t\tx := b\n\t\ts += x * 3\n\t}\n\treturn s + v\n}\n", "package p\n\nvar x int\n\nfunc f(a int, b int, xs []int) int {\n\tv := a\n\ts := 0\n\tif s > b {\n\t\tx := b\n\t\ts += x * 3\n\t}\n\tx = a\n\treturn s + v\n}\n"],
            },
        ],
    );
}

#[test]
fn js_inner_variables_do_not_change_the_outer_one() {
    assert_lowering_cases(
        Lang::JavaScript,
        &[
            LoweringCase {
                construct: "block",
                source: "let x;\nfunction f(a, b, xs) {\n  let v = a;\n  let s = 0;\n  if (s > b) { let v = b; s += v * 3; }\n  return s + v;\n}\n",
                same: &["let x;\nfunction f(a, b, xs) {\n  let v = a;\n  let s = 0;\n  if (s > b) { let w = b; s += w * 3; }\n  return s + v;\n}\n"],
                different: &["let x;\nfunction f(a, b, xs) {\n  let v = a;\n  let s = 0;\n  if (s > b) { v = b; s += v * 3; }\n  return s + v;\n}\n"],
            },
            LoweringCase {
                construct: "`var` belongs to the function",
                source: "let x;\nfunction f(a, b, xs) {\n  var v = a;\n  let s = 0;\n  if (s > b) { var v = b; s += v * 3; }\n  return s + v;\n}\n",
                same: &["let x;\nfunction f(a, b, xs) {\n  var v = a;\n  let s = 0;\n  if (s > b) { v = b; s += v * 3; }\n  return s + v;\n}\n"],
                different: &["let x;\nfunction f(a, b, xs) {\n  var v = a;\n  let s = 0;\n  if (s > b) { let v = b; s += v * 3; }\n  return s + v;\n}\n"],
            },
            LoweringCase {
                construct: "store to a variable around the function",
                source: "let x;\nfunction f(a, b, xs) {\n  let v = a;\n  let s = 0;\n  if (s > b) { let x = b; s += x * 3; }\n  x = b;\n  return s + v;\n}\n",
                same: &["let x;\nfunction f(a, b, xs) {\n  let v = a;\n  let s = 0;\n  if (s > b) { let w = b; s += w * 3; }\n  x = b;\n  return s + v;\n}\n"],
                different: &["let x;\nfunction f(a, b, xs) {\n  let v = a;\n  let s = 0;\n  if (s > b) { let x = b; s += x * 3; }\n  return s + v;\n}\n", "let x;\nfunction f(a, b, xs) {\n  let v = a;\n  let s = 0;\n  if (s > b) { let x = b; s += x * 3; }\n  x = a;\n  return s + v;\n}\n"],
            },
            LoweringCase {
                construct: "declaration in a closure",
                source: "function f(a, b, xs) {\n  let v = a;\n  let s = 0;\n  s += xs.map(w => { let v = w * 2; return v * 3 + w; }).length;\n  return s + v;\n}\n",
                same: &["function f(a, b, xs) {\n  let v = a;\n  let s = 0;\n  s += xs.map(w => { let u = w * 2; return u * 3 + w; }).length;\n  return s + v;\n}\n", "function f(a, b, xs) {\n  let v = a;\n  let s = 0;\n  s += xs.map(w => { var v = w * 2; return v * 3 + w; }).length;\n  return s + v;\n}\n"],
                different: &["function f(a, b, xs) {\n  let v = a;\n  let s = 0;\n  s += xs.map(w => { v = w * 2; return v * 3 + w; }).length;\n  return s + v;\n}\n"],
            },
        ],
    );
}

/// The order of operands and branches is part of a copy, and the code around the copy must not
/// change it.
#[test]
fn a_copy_keeps_its_order_whether_or_not_its_variable_hides_an_outer_one() {
    let interner = Interner::new();
    let shapes = |copy: &str, last: &str| {
        let source = format!(
            "fn f(a: i32, b: i32, c: i32) -> i32 {{\n    let v = g(a);\n    k(v);\n    let mut s = 0;\n    if c > 0 {{ let mut v = b; v += c; {copy} }}\n    s + {last}\n}}\n"
        );
        let file = FileId(0);
        let il = nose_frontend::lower_source(file, "t", source.as_bytes(), Lang::Rust, &interner);
        let il = normalize(&il.unwrap(), &interner, &NormalizeOptions::default());
        let mut shapes = Vec::new();
        let mut pending = vec![first_func(&il)];
        while let Some(node) = pending.pop() {
            let it = il.node(node);
            // The last line differs on purpose.
            if it.span.start_line < 6 {
                shapes.push(nose_normalize::shape_tag(it.kind, it.payload, &interner));
            }
            pending.extend(il.children(node).iter().rev());
        }
        shapes
    };
    // The order comes from hashes, so one name alone proves little.
    for callee in ["p", "q", "r", "t", "u", "w", "x", "y"] {
        for copy in [
            "if a == b { CALLEE(v); } else { CALLEE(a); }",
            "if CALLEE(v) == CALLEE(a) { s += 1; }",
            "s += (v | CALLEE(a)) + (v | c);",
        ] {
            let copy = copy.replace("CALLEE", callee);
            assert_eq!(shapes(&copy, "v"), shapes(&copy, "b"), "{copy}");
        }
    }
}
