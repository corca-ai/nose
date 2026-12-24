use super::*;

#[test]
fn js_switch_arms_keep_their_order_and_exits() {
    assert_lowering_cases(
        Lang::JavaScript,
        &[
            LoweringCase {
                construct: "switch whose arms return",
                source: "function f(a, b, xs) { switch (a) { case 1: return b + 1; case 2: return b * 2; default: return b - 3; } }",
                same: &[
                    "function g(c, d, ys) { if (c === 1) { return d + 1; } else if (c === 2) { return d * 2; } else { return d - 3; } }",
                    "function g(c, d, ys) { switch (c) { default: return d - 3; case 1: return d + 1; case 2: return d * 2; } }",
                ],
                different: &[
                    "function g(c, d, ys) { switch (c) { case 1: return d + 1; case 3: return d * 2; default: return d - 3; } }",
                ],
            },
            LoweringCase {
                construct: "grouped labels",
                source: "function f(a, b, xs) { switch (a) { case 1: case 2: return b + 1; default: return b * 7; } }",
                same: &[
                    "function g(c, d, ys) { if (c === 1 || c === 2) { return d + 1; } return d * 7; }",
                ],
                different: &[
                    "function f(a, b, xs) { switch (a) { case 1: return b + 1; default: return b * 7; } }",
                    "function f(a, b, xs) { switch (a) { case 1: break; case 2: return b + 1; default: return b * 7; } }",
                ],
            },
            LoweringCase {
                construct: "arm that ends in break",
                source: "function f(a, b, xs) { let r = 0; switch (a) { case 1: r = b + 1; break; default: r = b * 7; } return r * 5; }",
                same: &[
                    "function g(c, d, ys) { let s = 0; if (c === 1) { s = d + 1; } else { s = d * 7; } return s * 5; }",
                ],
                different: &[
                    "function f(a, b, xs) { let r = 0; switch (a) { case 1: r = b + 1; default: r = b * 7; } return r * 5; }",
                ],
            },
            LoweringCase {
                construct: "empty arm",
                source: "function f(a, b, xs) { let r = 1; switch (a) { case 1: break; case 2: r = b * 3; } return r * 5; }",
                same: &[
                    "function g(c, d, ys) { let s = 1; if (c === 1) {} else if (c === 2) { s = d * 3; } return s * 5; }",
                ],
                different: &[
                    "function f(a, b, xs) { let r = 1; switch (a) { case 1: case 2: r = b * 3; } return r * 5; }",
                ],
            },
            LoweringCase {
                construct: "break of a switch in a loop",
                source: "function f(a, b, xs) { let r = 0; for (const x of xs) { switch (x) { case 0: break; default: r += x * 2; } } return r; }",
                same: &[
                    "function g(c, d, ys) { let s = 0; for (const y of ys) { if (y === 0) {} else { s += y * 2; } } return s; }",
                ],
                different: &[
                    "function f(a, b, xs) { let r = 0; for (const x of xs) { if (x === 0) { break; } else { r += x * 2; } } return r; }",
                ],
            },
            LoweringCase {
                construct: "strict comparison with a null label",
                source: "function f(a, b, xs) { switch (a) { case null: return b + 1; default: return b * 7; } }",
                same: &["function g(c, d, ys) { if (c === null) { return d + 1; } return d * 7; }"],
                different: &[
                    "function f(a, b, xs) { if (a == null) { return b + 1; } return b * 7; }",
                ],
            },
        ],
    );
}

#[test]
fn js_loops_and_jumps_keep_their_shape() {
    assert_lowering_cases(
        Lang::JavaScript,
        &[
            LoweringCase {
                construct: "do-while",
                source: "function f(a, b, xs) { do { a = a * 2 + b; } while (a < 100); return a; }",
                same: &[
                    "function g(c, d, ys) { do { c = c * 2 + d; } while (c < 100); return c; }",
                ],
                different: &[
                    "function f(a, b, xs) { while (a < 100) { a = a * 2 + b; } return a; }",
                    "function f(a, b, xs) { do { a = a * 2 + b; } while (a < 200); return a; }",
                ],
            },
            LoweringCase {
                construct: "labeled jump out of an outer loop",
                source: "function f(a, b, xs) { let r = 0; outer: for (const x of xs) { for (const y of xs) { if (y > a) continue outer; r += x * y; } } return r; }",
                same: &[],
                different: &[
                    "function f(a, b, xs) { let r = 0; for (const x of xs) { for (const y of xs) { if (y > a) continue; r += x * y; } } return r; }",
                ],
            },
            LoweringCase {
                construct: "label of the innermost loop",
                source: "function f(a, b, xs) { let r = 0; only: for (const x of xs) { if (x > a) break only; r += x * 2; } return r; }",
                same: &[
                    "function g(c, d, ys) { let s = 0; for (const y of ys) { if (y > c) break; s += y * 2; } return s; }",
                ],
                different: &[
                    "function f(a, b, xs) { let r = 0; for (const x of xs) { if (x > a) continue; r += x * 2; } return r; }",
                ],
            },
        ],
    );
}

#[test]
fn js_comments_do_not_replace_operands() {
    assert_lowering_cases(
        Lang::JavaScript,
        &[
            LoweringCase {
                construct: "comment before an operand",
                source: "function f(a, b, xs) { return (/* total */ a + b) * 3; }",
                same: &["function g(c, d, ys) { return (c + d) * 3; }"],
                different: &["function f(a, b, xs) { return (/* total */ a - b) * 3; }"],
            },
            LoweringCase {
                construct: "comment in a condition",
                source: "function f(a, b, xs) { if (/* why */ a > b) { return a * 3; } return b + 2; }",
                same: &["function g(c, d, ys) { if (c > d) { return c * 3; } return d + 2; }"],
                different: &[
                    "function f(a, b, xs) { if (/* why */ a < b) { return a * 3; } return b + 2; }",
                ],
            },
            LoweringCase {
                construct: "comment after else",
                source: "function f(a, b, xs) { if (a > b) { return a * 3; } else /* why */ { return b + 2; } }",
                same: &[
                    "function g(c, d, ys) { if (c > d) { return c * 3; } else { return d + 2; } }",
                ],
                different: &[
                    "function f(a, b, xs) { if (a > b) { return a * 3; } else /* why */ { return b + 4; } }",
                ],
            },
        ],
    );
}

#[test]
fn js_calls_and_chains_keep_their_operands() {
    assert_lowering_cases(
        Lang::JavaScript,
        &[
            LoweringCase {
                construct: "optional chain",
                source: "function f(a, b, xs) { return a?.b.c + b * 2; }",
                same: &["function g(c, d, ys) { return c?.b.c + d * 2; }"],
                different: &[
                    "function f(a, b, xs) { return a.b.c + b * 2; }",
                    "function f(a, b, xs) { return a.b?.c + b * 2; }",
                ],
            },
            LoweringCase {
                construct: "optional call",
                source: "function f(a, b, xs) { return a?.foo(b * 2); }",
                same: &["function g(c, d, ys) { return c?.foo(d * 2); }"],
                different: &[
                    "function f(a, b, xs) { return a.foo(b * 2); }",
                    "function f(a, b, xs) { return a.foo?.(b * 2); }",
                ],
            },
            LoweringCase {
                construct: "spread argument",
                source: "function f(a, b, xs) { return a.foo(b * 2, ...xs); }",
                same: &["function g(c, d, ys) { return c.foo(d * 2, ...ys); }"],
                different: &["function f(a, b, xs) { return a.foo(b * 2, xs); }"],
            },
            LoweringCase {
                construct: "tagged template",
                source: "function f(a, b, xs) { return a.sql`x${b * 2}y`; }",
                same: &["function g(c, d, ys) { return c.sql`x${d * 2}y`; }"],
                different: &[
                    "function f(a, b, xs) { return a.sql`x${b * 2}z`; }",
                    "function f(a, b, xs) { return a.sql(`x${b * 2}y`); }",
                ],
            },
            LoweringCase {
                construct: "value of a postfix update",
                source: "function f(a, b, xs) { return xs[a++] * 3 + b; }",
                same: &["function g(c, d, ys) { return ys[c++] * 3 + d; }"],
                different: &["function f(a, b, xs) { return xs[++a] * 3 + b; }"],
            },
            LoweringCase {
                construct: "discarded update",
                source: "function f(a, b, xs) { a++; b--; return a * b; }",
                same: &[
                    "function g(c, d, ys) { ++c; --d; return c * d; }",
                    "function g(c, d, ys) { c += 1; d -= 1; return c * d; }",
                ],
                different: &["function f(a, b, xs) { a++; b++; return a * b; }"],
            },
            LoweringCase {
                construct: "legacy octal literal",
                source: "function f(a, b, xs) { return a * 010 + b; }",
                same: &["function g(c, d, ys) { return c * 8 + d; }"],
                different: &["function f(a, b, xs) { return a * 10 + b; }"],
            },
        ],
    );
}

/// `closed = true` is a store to a variable around the function unless the function declares it.
#[test]
fn js_stores_to_undeclared_names_are_kept() {
    for lang in [Lang::JavaScript, Lang::TypeScript] {
        assert_lowering_cases(
            lang,
            &[
                LoweringCase {
                    construct: "store to a module variable",
                    source: "function f(a) { a.go(3); closed = true; a.stop(7); }",
                    same: &["function g(b) { b.go(3); closed = true; b.stop(7); }"],
                    different: &[
                        "function f(a) { a.go(3); a.stop(7); }",
                        "function f(a) { a.go(3); opened = true; a.stop(7); }",
                        "function f(a) { a.go(3); let closed = true; a.stop(7); }",
                    ],
                },
                LoweringCase {
                    construct: "compound store in a closure",
                    source: "function f(a) { a.each((e) => { count += e.size; }); }",
                    same: &["function g(b) { b.each((x) => { count += x.size; }); }"],
                    different: &["function f(a) { a.each((e) => { total += e.size; }); }"],
                },
                LoweringCase {
                    construct: "update of a module variable",
                    source: "function f(a) { a.go(3); calls++; }",
                    same: &["function g(b) { b.go(3); calls += 1; }"],
                    different: &["function f(a) { a.go(3); }", "function f(a) { a.go(3); fails++; }"],
                },
                LoweringCase {
                    construct: "for-await",
                    source: "async function f(a, b) { for await (const x of a) { b.v = x * 2; } }",
                    same: &["async function g(c, d) { for await (const y of c) { d.v = y * 2; } }"],
                    different: &["async function f(a, b) { for (const x of a) { b.v = x * 2; } }"],
                },
                LoweringCase {
                    construct: "a block declares the same name",
                    source: "function f(a) { for (const x of a) { x.go(3); } x = 4; }",
                    same: &["function g(b) { for (const y of b) { y.go(3); } x = 4; }"],
                    different: &[
                        "function f(a) { for (const x of a) { x.go(3); } }",
                        "function f(a) { for (const y of a) { y.go(3); } y = 4; }",
                    ],
                },
                LoweringCase {
                    construct: "a `var` in a block belongs to the function",
                    source: "function f(a) { if (a.q()) { var x = 2; a.go(x); } x = 4; a.go(x); }",
                    same: &["function g(b) { if (b.q()) { var y = 2; b.go(y); } y = 4; b.go(y); }"],
                    different: &["function f(a) { if (a.q()) { let x = 2; a.go(x); } x = 4; a.go(x); }"],
                },
                LoweringCase {
                    construct: "locals are still renamed",
                    source: "function f(a) { let t = 0, u; for (const v of a) { t = t + v * 2; } u = t; return u; }",
                    same: &["function g(b) { let s = 0, r; for (const w of b) { s = s + w * 2; } r = s; return r; }"],
                    different: &["function f(a) { let t = 0, u; for (const v of a) { t = t + v * 3; } u = t; return u; }"],
                },
            ],
        );
    }
}
