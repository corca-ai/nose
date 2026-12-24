use super::*;

#[test]
fn rust_patterns_bind_and_test_by_position() {
    assert_lowering_cases(
        Lang::Rust,
        &[
            LoweringCase {
                construct: "outer tuple binding after a nested loop",
                source: "fn f(xs: V, ys: V) -> i32 {\n    let mut t = 0;\n    for (a, b) in xs {\n        for (c, d) in ys {\n            t += c + d;\n        }\n        t += a * 3 + b * 5;\n    }\n    t\n}\n",
                same: &["fn f(xs: V, ys: V) -> i32 {\n    let mut t = 0;\n    for (i, j) in xs {\n        for (c, d) in ys {\n            t += c + d;\n        }\n        t += i * 3 + j * 5;\n    }\n    t\n}\n"],
                different: &["fn f(xs: V, ys: V) -> i32 {\n    let mut t = 0;\n    for (a, b) in xs {\n        for (c, d) in ys {\n            t += c + d;\n        }\n        t += b * 3 + a * 5;\n    }\n    t\n}\n"],
            },
        ],
    );
}

#[test]
fn rust_refutable_patterns_keep_their_tests() {
    assert_lowering_cases(
        Lang::Rust,
        &[
            LoweringCase {
                construct: "let-else branch",
                source: "fn f(v: Option<i32>, b: i32) -> i32 { let Some(x) = v else { return b * 2 }; x + b }",
                same: &[
                    "fn g(w: Option<i32>, d: i32) -> i32 { let Some(y) = w else { return d * 2 }; y + d }",
                ],
                different: &[
                    "fn f(v: Option<i32>, b: i32) -> i32 { let Some(x) = v else { return b * 3 }; x + b }",
                    "fn f(v: Result<i32, i32>, b: i32) -> i32 { let Err(x) = v else { return b * 2 }; x + b }",
                ],
            },
            LoweringCase {
                construct: "wildcard in a tuple binding",
                source: "fn f(p: (i32, i32)) -> i32 { let (x, _) = p; x * 2 }",
                same: &[
                    "fn g(q: (i32, i32)) -> i32 { let (y, _) = q; y * 2 }",
                    "fn g(q: (i32, i32)) -> i32 { let y = q.0; y * 2 }",
                ],
                different: &["fn f(p: (i32, i32)) -> i32 { let (_, x) = p; x * 2 }"],
            },
            LoweringCase {
                construct: "every name of a tuple binding",
                source: "fn f(p: (i32, i32)) -> i32 { let (x, y) = p; x * 2 + y }",
                same: &["fn g(q: (i32, i32)) -> i32 { let (a, b) = q; a * 2 + b }"],
                different: &["fn f(p: (i32, i32)) -> i32 { let (y, x) = p; x * 2 + y }"],
            },
            LoweringCase {
                construct: "a tuple binding evaluates its value once and before binding",
                source: "fn f(a: i32, b: i32) -> i32 { let (a, b) = (b, a); a * 2 + b }",
                same: &["fn g(c: i32, d: i32) -> i32 { let (c, d) = (d, c); c * 2 + d }"],
                different: &["fn f(a: i32, b: i32) -> i32 { let a = b; let b = a; a * 2 + b }"],
            },
            LoweringCase {
                construct: "loop pattern",
                source: "fn f(xs: Vec<(i32, i32)>) { for (i, _) in xs { go(i); } }",
                same: &["fn g(ys: Vec<(i32, i32)>) { for (j, _) in ys { go(j); } }"],
                different: &["fn f(xs: Vec<(i32, i32)>) { for (_, i) in xs { go(i); } }"],
            },
            LoweringCase {
                construct: "closure parameter pattern",
                source: "fn f(xs: Vec<(i32, i32)>) -> i32 { go(xs, |(i, _)| i + 1) }",
                same: &["fn g(ys: Vec<(i32, i32)>) -> i32 { go(ys, |(j, _)| j + 1) }"],
                different: &["fn f(xs: Vec<(i32, i32)>) -> i32 { go(xs, |(_, i)| i + 1) }"],
            },
            LoweringCase {
                construct: "payload of a constructor pattern",
                source: "fn f(v: Option<i32>) -> i32 { match v { Some(0) => 1, _ => 2 } }",
                same: &["fn g(w: Option<i32>) -> i32 { match w { Some(0) => 1, _ => 2 } }"],
                different: &[
                    "fn f(v: Option<i32>) -> i32 { match v { Some(5) => 1, _ => 2 } }",
                    "fn f(v: Option<i32>) -> i32 { match v { Some(x) => 1, _ => 2 } }",
                ],
            },
            LoweringCase {
                construct: "constant payload",
                source: "fn f(v: Option<Option<i32>>) -> i32 { match v { Some(None) => 1, _ => 2 } }",
                same: &["fn g(w: Option<Option<i32>>) -> i32 { match w { Some(None) => 1, _ => 2 } }"],
                different: &[
                    "fn f(v: Option<Option<i32>>) -> i32 { match v { Some(x) => 1, _ => 2 } }",
                    "fn f(v: Option<Option<i32>>) -> i32 { match v { Some(Some(x)) => 1, _ => 2 } }",
                ],
            },
            LoweringCase {
                construct: "field of a struct pattern",
                source: "fn f(p: P) -> i32 { match p { P { a: 1, .. } => 1, _ => 2 } }",
                same: &["fn g(q: P) -> i32 { match q { P { a: 1, .. } => 1, _ => 2 } }"],
                different: &[
                    "fn f(p: P) -> i32 { match p { P { a: 2, .. } => 1, _ => 2 } }",
                    "fn f(p: P) -> i32 { match p { P { b: 1, .. } => 1, _ => 2 } }",
                ],
            },
            LoweringCase {
                construct: "wildcard in a tuple or slice pattern",
                source: "fn f(a: i32, b: i32) -> i32 { match (a, b) { (0, _) => 1, _ => 2 } }",
                same: &[
                    "fn g(c: i32, d: i32) -> i32 { match (c, d) { (0, _) => 1, _ => 2 } }",
                    "fn g(c: i32, d: i32) -> i32 { if c == 0 { 1 } else { 2 } }",
                ],
                different: &[
                    "fn f(a: i32, b: i32) -> i32 { match (a, b) { (_, 0) => 1, _ => 2 } }",
                ],
            },
            LoweringCase {
                construct: "slice pattern",
                source: "fn f(a: &[i32]) -> i32 { match a { [1, _] => 1, _ => 2 } }",
                same: &["fn g(b: &[i32]) -> i32 { match b { [1, _] => 1, _ => 2 } }"],
                different: &["fn f(a: &[i32]) -> i32 { match a { [_, 1] => 1, _ => 2 } }"],
            },
            LoweringCase {
                construct: "let of a struct literal binds the declared name",
                source: "fn f(a: i32, b: i32) -> i32 { let p = P { a, b }; a * 2 + b }",
                same: &["fn g(c: i32, d: i32) -> i32 { c * 2 + d }"],
                different: &["fn f(a: i32, b: i32) -> i32 { let P { a, b } = P { a: b, b: a }; a * 2 + b }"],
            },
        ],
    );
}

#[test]
fn rust_values_keep_their_operators() {
    assert_lowering_cases(
        Lang::Rust,
        &[
            LoweringCase {
                construct: "cast",
                source: "fn f(a: i32, b: i32) -> i64 { (a * b) as i64 }",
                same: &["fn g(c: i32, d: i32) -> i64 { (c * d) as /* wide */ i64 }"],
                different: &[
                    "fn f(a: i32, b: i32) -> i32 { a * b }",
                    "fn f(a: i32, b: i32) -> i64 { (a * b) as u8 }",
                ],
            },
            LoweringCase {
                construct: "break value",
                source: "fn f(a: i32) -> i32 { let mut i = a; loop { i += 1; if i > 9 { break i * 2; } } }",
                same: &[
                    "fn g(b: i32) -> i32 { let mut j = b; loop { j += 1; if j > 9 { break j * 2; } } }",
                ],
                different: &[
                    "fn f(a: i32) -> i32 { let mut i = a; loop { i += 1; if i > 9 { break i * 3; } } }",
                ],
            },
            LoweringCase {
                construct: "loop label",
                source: "fn f(a: i32) { 'o: loop { loop { if a > 1 { break 'o; } go(a); } } }",
                same: &["fn g(b: i32) { 'o: loop { loop { if b > 1 { break 'o; } go(b); } } }"],
                different: &["fn f(a: i32) { 'o: loop { loop { if a > 1 { break; } go(a); } } }"],
            },
            LoweringCase {
                construct: "continue label",
                source: "fn f(a: i32) { 'o: loop { loop { if a > 1 { continue 'o; } go(a); } } }",
                same: &["fn g(b: i32) { 'o: loop { loop { if b > 1 { continue 'o; } go(b); } } }"],
                different: &["fn f(a: i32) { 'o: loop { loop { if a > 1 { continue; } go(a); } } }"],
            },
            LoweringCase {
                construct: "struct literal",
                source: "fn f(x: i32, y: i32) -> P { P { a: x, b: y } }",
                same: &["fn g(u: i32, v: i32) -> P { P { a: u, b: v } }"],
                different: &[
                    "fn f(x: i32, y: i32) -> Q { Q { a: x, b: y } }",
                    "fn f(x: i32, y: i32) -> P { P { b: x, a: y } }",
                    "fn f(x: i32, y: P) -> P { P { a: x, ..y } }",
                ],
            },
            LoweringCase {
                construct: "repeat expression",
                source: "fn f(a: i32) -> Vec<i32> { vec![a; 3] }",
                same: &["fn g(b: i32) -> Vec<i32> { vec![b; 3] }"],
                different: &["fn f(a: i32) -> Vec<i32> { vec![a, 3] }"],
            },
            LoweringCase {
                construct: "array repeat expression",
                source: "fn f(a: usize) -> [usize; 3] { [a; 3] }",
                same: &["fn g(b: usize) -> [usize; 3] { [b; 3] }"],
                different: &["fn f(a: usize) -> [usize; 2] { [a, 3] }"],
            },
            LoweringCase {
                construct: "macro argument tokens",
                source: "fn f(a: i32, b: i32) -> Vec<i32> { vec![a - b, -a] }",
                same: &["fn g(c: i32, d: i32) -> Vec<i32> { vec![c - d /* less */, -c] }"],
                different: &[
                    "fn f(a: i32, b: i32) -> Vec<i32> { vec![a, b, a] }",
                    "fn f(a: i32, b: i32) -> Vec<i32> { vec![a + b, -a] }",
                ],
            },
        ],
    );
}

#[test]
fn rust_comments_do_not_replace_operands() {
    assert_lowering_cases(
        Lang::Rust,
        &[
            LoweringCase {
                construct: "parentheses",
                source: "fn f(a: i32, b: i32) -> i32 { (a + b) * 2 }",
                same: &["fn g(c: i32, d: i32) -> i32 { (/* sum */ c + d) * 2 }"],
                different: &["fn g(c: i32, d: i32) -> i32 { (/* sum */ c - d) * 2 }"],
            },
            LoweringCase {
                construct: "return, negation and else",
                source: "fn f(a: bool, b: i32) -> i32 { if !a { return b * 2; } else { go(b); } b }",
                same: &[
                    "fn g(c: bool, d: i32) -> i32 {
                        if !/* not */c { return /* twice */ d * 2; } else /* otherwise */ { go(d); }
                        d
                    }",
                ],
                different: &[
                    "fn g(c: bool, d: i32) -> i32 { if !c { return /* twice */ d * 3; } else { go(d); } d }",
                ],
            },
        ],
    );
}

/// `COUNT = 1` in an `unsafe fn` is a store to a `static mut`.
#[test]
fn rust_stores_to_statics_are_kept() {
    assert_lowering_cases(
        Lang::Rust,
        &[
            LoweringCase {
                construct: "store to a static",
                source: "unsafe fn f(a: R, n: i32) { a.go(n * 3); COUNT = 1; a.stop(7); }",
                same: &["unsafe fn g(b: R, m: i32) { b.go(m * 3); COUNT = 1; b.stop(7); }"],
                different: &[
                    "unsafe fn f(a: R, n: i32) { a.go(n * 3); a.stop(7); }",
                    "unsafe fn f(a: R, n: i32) { a.go(n * 3); TOTAL = 1; a.stop(7); }",
                    "unsafe fn f(a: R, n: i32) { a.go(n * 3); let count = 1; a.stop(7); }",
                ],
            },
            LoweringCase {
                construct: "locals in unsafe code are still renamed",
                source: "unsafe fn f(a: R) -> i32 { let mut t = 1; for (i, w) in a { t = i + w * 2; } a.each(|k| { t += k; }); t }",
                same: &["unsafe fn g(b: R) -> i32 { let mut s = 1; for (j, v) in b { s = j + v * 2; } b.each(|x| { s += x; }); s }"],
                different: &["unsafe fn f(a: R) -> i32 { let mut t = 1; for (i, w) in a { t = w + i * 2; } a.each(|k| { t += k; }); t }"],
            },
        ],
    );
}

/// The guard of an arm runs with the names that its pattern binds.
#[test]
fn rust_guards_read_the_names_of_their_pattern() {
    assert_lowering_cases(
        Lang::Rust,
        &[
            LoweringCase {
                construct: "name in a guard",
                source: "fn f(w: i32, h: i32) -> i32 { match w { x if x > 100 => 3, x if x > 10 => 2, _ => 1 } }",
                same: &[
                    "fn f(w: i32, h: i32) -> i32 { match w { y if y > 100 => 3, z if z > 10 => 2, _ => 1 } }",
                    "fn f(w: i32, h: i32) -> i32 { if w > 100 { 3 } else if w > 10 { 2 } else { 1 } }",
                ],
                different: &["fn f(w: i32, h: i32) -> i32 { match h { x if x > 100 => 3, x if x > 10 => 2, _ => 1 } }"],
            },
            LoweringCase {
                construct: "position of a name in a guard",
                source: "fn f(p: (i32, i32)) -> i32 { match p { (x, y) if x > y * 2 => 3, _ => 1 } }",
                same: &["fn f(p: (i32, i32)) -> i32 { match p { (a, b) if a > b * 2 => 3, _ => 1 } }"],
                different: &["fn f(p: (i32, i32)) -> i32 { match p { (y, x) if x > y * 2 => 3, _ => 1 } }"],
            },
            LoweringCase {
                construct: "outer variable in a guard",
                source: "fn f(n: i32, x: i32) -> i32 { match n { x if x > 9 => 1, _ => 0 } }",
                same: &[],
                different: &["fn f(n: i32, x: i32) -> i32 { match n { y if x > 9 => 1, _ => 0 } }"],
            },
        ],
    );
}

/// `if let` and `while let` bind names for the later parts of the condition and for the body.
#[test]
fn rust_let_conditions_bind_their_names() {
    assert_lowering_cases(
        Lang::Rust,
        &[
            LoweringCase {
                construct: "name in the body",
                source: "fn f(o: (i32, i32, i32), y: i32, a: R) { if let (x, _, 1) = o { a.go(x); } }",
                same: &["fn f(o: (i32, i32, i32), y: i32, a: R) { if let (v, _, 1) = o { a.go(v); } }"],
                different: &[
                    "fn f(o: (i32, i32, i32), y: i32, a: R) { if let (_, x, 1) = o { a.go(x); } }",
                    "fn f(o: (i32, i32, i32), y: i32, a: R) { if let (x, _, 1) = o { a.go(y); } }",
                ],
            },
            LoweringCase {
                construct: "name in a later condition",
                source: "fn f(o: (i32, i32), p: P, a: R) { if let (x, 1) = o && let (y, 2) = p.at(x) && y > x { a.go(3); } }",
                same: &["fn f(o: (i32, i32), p: P, a: R) { if let (u, 1) = o && let (v, 2) = p.at(u) && v > u { a.go(3); } }"],
                different: &["fn f(o: (i32, i32), p: P, a: R) { if let (x, 1) = o && let (y, 2) = p.at(x) && x > y { a.go(3); } }"],
            },
            LoweringCase {
                construct: "while let",
                source: "fn f(o: Q, y: i32, a: R) { while let (x, 1) = o.pop() { a.go(x); } }",
                same: &["fn f(o: Q, y: i32, a: R) { while let (v, 1) = o.pop() { a.go(v); } }"],
                different: &["fn f(o: Q, y: i32, a: R) { while let (x, 1) = o.pop() { a.go(y); } }"],
            },
        ],
    );
}

#[test]
fn rust_parameter_patterns_keep_their_positions() {
    assert_lowering_cases(
        Lang::Rust,
        &[
            LoweringCase {
                construct: "tuple",
                source: "fn f((x, _): (i32, i32), k: i32) -> i32 { x * k + 1 }",
                same: &[
                    "fn f((v, _): (i32, i32), k: i32) -> i32 { v * k + 1 }",
                    "fn f(p: (i32, i32), k: i32) -> i32 { let (x, _) = p; x * k + 1 }",
                ],
                different: &[
                    "fn f((_, x): (i32, i32), k: i32) -> i32 { x * k + 1 }",
                    "fn f(x: i32, k: i32) -> i32 { x * k + 1 }",
                ],
            },
            LoweringCase {
                construct: "struct",
                source: "fn f(P { x, y }: P, k: i32) -> i32 { x * k - y }",
                same: &["fn f(P { x: a, y: b }: P, k: i32) -> i32 { a * k - b }"],
                different: &["fn f(P { x: y, y: x }: P, k: i32) -> i32 { x * k - y }"],
            },
        ],
    );
}

#[test]
fn rust_explicit_types_of_a_method_are_kept() {
    assert_lowering_cases(
        Lang::Rust,
        &[
            LoweringCase {
                construct: "parse",
                source: "fn f(t: &str) -> R { t.parse::<i8>() }",
                same: &["fn f(s: &str) -> R { return s.parse::< i8 >(); }"],
                different: &["fn f(t: &str) -> R { t.parse::<i32>() }"],
            },
            LoweringCase {
                construct: "sum",
                source: "fn f(xs: &[i32]) -> i32 { xs.iter().map(|x| x * 2).sum::<i32>() }",
                same: &["fn f(xs: &[i32]) -> i32 { xs.iter().map(|x| x * 2).sum() }"],
                different: &[
                    "fn f(xs: &[i32]) -> i32 { xs.iter().map(|x| x * 2).product::<i32>() }",
                ],
            },
        ],
    );
}
