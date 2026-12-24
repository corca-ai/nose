use super::*;

#[test]
fn go_switch_arms_keep_their_order_and_exits() {
    assert_lowering_cases(
        Lang::Go,
        &[
            LoweringCase {
                construct: "default written first",
                source: "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nswitch a {\ndefault:\n return b * 7\ncase 1:\n return b + 1\ncase 2:\n return b * 2\n}\n}",
                same: &[
                    "package p\nfunc g(c int, d int, ys []int, t string, u any) int {\nif c == 1 { return d + 1 } else if c == 2 { return d * 2 } else { return d * 7 }\n}",
                ],
                different: &[
                    "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nreturn b * 7\n}",
                    "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nswitch a {\ndefault:\n return b * 7\ncase 1:\n return b + 1\n}\n}",
                ],
            },
            LoweringCase {
                construct: "switch initializer",
                source: "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nswitch z := a + b; z {\ncase 1:\n return b + 1\ndefault:\n return z * 7\n}\n}",
                same: &[
                    "package p\nfunc g(c int, d int, ys []int, t string, u any) int {\nz := c + d\nif z == 1 { return d + 1 } else { return z * 7 }\n}",
                ],
                different: &[
                    "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nswitch z := a - b; z {\ncase 1:\n return b + 1\ndefault:\n return z * 7\n}\n}",
                ],
            },
            LoweringCase {
                construct: "break of a switch in a loop",
                source: "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nr := 0\nfor _, x := range xs {\n switch x {\n case 0:\n  break\n default:\n  r += x * 2\n }\n}\nreturn r\n}",
                same: &[
                    "package p\nfunc g(c int, d int, ys []int, t string, u any) int {\nr := 0\nfor _, x := range ys {\n if x == 0 {} else { r += x * 2 }\n}\nreturn r\n}",
                ],
                different: &[
                    "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nr := 0\nfor _, x := range xs {\n if x == 0 { break } else { r += x * 2 }\n}\nreturn r\n}",
                ],
            },
            LoweringCase {
                construct: "labeled jump",
                source: "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nr := 0\nouter:\nfor _, y := range xs {\n for _, x := range xs {\n  if x > a { continue outer }\n  r += x * y\n }\n}\nreturn r\n}",
                same: &[],
                different: &[
                    "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nr := 0\nfor _, y := range xs {\n for _, x := range xs {\n  if x > a { continue }\n  r += x * y\n }\n}\nreturn r\n}",
                ],
            },
        ],
    );
}

#[test]
fn go_assignments_read_all_operands_first() {
    assert_lowering_cases(
        Lang::Go,
        &[
            LoweringCase {
                construct: "swap",
                source: "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nxs[a], xs[b] = xs[b], xs[a]\nreturn a * b\n}",
                same: &[
                    "package p\nfunc g(c int, d int, ys []int, t string, u any) int {\nt := ys[d]\nu := ys[c]\nys[c] = t\nys[d] = u\nreturn c * d\n}",
                ],
                different: &[
                    "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nxs[a] = xs[b]\nxs[b] = xs[a]\nreturn a * b\n}",
                ],
            },
            LoweringCase {
                construct: "independent pair",
                source: "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nx, y := a + 1, b * 2\nreturn x * y\n}",
                same: &[
                    "package p\nfunc g(c int, d int, ys []int, t string, u any) int {\nx := c + 1\ny := d * 2\nreturn x * y\n}",
                ],
                different: &[
                    "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nx, y := b * 2, a + 2\nreturn x * y\n}",
                ],
            },
            LoweringCase {
                construct: "results of one call",
                source: "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\n_, y, _ := o.g(s)\nreturn y * 2 + 1\n}",
                same: &[
                    "package p\nfunc g(c int, d int, ys []int, t string, u any) int {\n_, z, _ := u.g(t)\nreturn z * 2 + 1\n}",
                ],
                different: &[
                    "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\n_, _, y := o.g(s)\nreturn y * 2 + 1\n}",
                ],
            },
            LoweringCase {
                construct: "comma-ok type assertion",
                source: "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nv, ok := o.(int)\nif ok { return v * 3 }\nreturn a - b\n}",
                same: &[
                    "package p\nfunc g(c int, d int, ys []int, t string, u any) int {\nw, is := u.(int)\nif is { return w * 3 }\nreturn c - d\n}",
                ],
                different: &[
                    "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nv, ok := o.(int8)\nif ok { return v * 3 }\nreturn a - b\n}",
                ],
            },
        ],
    );
}

#[test]
fn go_expressions_keep_their_types_and_operands() {
    assert_lowering_cases(
        Lang::Go,
        &[
            LoweringCase {
                construct: "type assertion",
                source: "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nreturn o.(int) * a + b\n}",
                same: &[
                    "package p\nfunc g(c int, d int, ys []int, t string, u any) int {\nreturn u.(int) * c + d\n}",
                ],
                different: &[
                    "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nreturn o.(int8) * a + b\n}",
                ],
            },
            LoweringCase {
                construct: "conversion",
                source: "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nreturn len([]rune(s)) * a\n}",
                same: &[
                    "package p\nfunc g(c int, d int, ys []int, t string, u any) int {\nreturn len([]rune(t)) * c\n}",
                ],
                different: &[
                    "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nreturn len([]byte(s)) * a\n}",
                    "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nreturn len(s) * a\n}",
                ],
            },
            LoweringCase {
                construct: "variadic argument",
                source: "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nreturn o.g(a, xs...) * 3\n}",
                same: &[
                    "package p\nfunc g(c int, d int, ys []int, t string, u any) int {\nreturn u.g(c, ys...) * 3\n}",
                ],
                different: &[
                    "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nreturn o.g(a, xs) * 3\n}",
                ],
            },
            LoweringCase {
                construct: "range index",
                source: "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nr := 0\nfor i := range xs { r += i * a }\nreturn r\n}",
                same: &[
                    "package p\nfunc g(c int, d int, ys []int, t string, u any) int {\nr := 0\nfor i, _ := range ys { r += i * c }\nreturn r\n}",
                ],
                different: &[
                    "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nr := 0\nfor _, i := range xs { r += i * a }\nreturn r\n}",
                ],
            },
            LoweringCase {
                construct: "octal literal",
                source: "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nreturn a * 010 + b\n}",
                same: &[
                    "package p\nfunc g(c int, d int, ys []int, t string, u any) int {\nreturn c * 8 + d\n}",
                ],
                different: &[
                    "package p\nfunc f(a int, b int, xs []int, s string, o any) int {\nreturn a * 10 + b\n}",
                ],
            },
        ],
    );
}

/// `closed = true` is a store to a package variable unless the function declares `closed`.
#[test]
fn go_stores_to_undeclared_names_are_kept() {
    assert_lowering_cases(
        Lang::Go,
        &[
            LoweringCase {
                construct: "store to a package variable",
                source: "package p\nfunc f(a *R) { a.Go(3); closed = true; a.Stop(7) }",
                same: &["package p\nfunc g(b *R) { b.Go(3); closed = true; b.Stop(7) }"],
                different: &[
                    "package p\nfunc f(a *R) { a.Go(3); a.Stop(7) }",
                    "package p\nfunc f(a *R) { a.Go(3); opened = true; a.Stop(7) }",
                    "package p\nfunc f(a *R) { a.Go(3); closed := true; a.Stop(7) }",
                ],
            },
            LoweringCase {
                construct: "several stores in a closure",
                source: "package p\nfunc f(a *R) { a.Each(func(e E) { n, m = e.Two(); k++ }) }",
                same: &["package p\nfunc g(b *R) { b.Each(func(x E) { n, m = x.Two(); k += 1 }) }"],
                different: &["package p\nfunc f(a *R) { a.Each(func(e E) { m, n = e.Two(); k++ }) }"],
            },
            LoweringCase {
                construct: "a block declares the same name",
                source: "package p\nfunc f(a *R) { if x := a.Q(); x > 1 { a.Go(x) }; x = 4 }",
                same: &["package p\nfunc g(b *R) { if y := b.Q(); y > 1 { b.Go(y) }; x = 4 }"],
                different: &[
                    "package p\nfunc f(a *R) { if x := a.Q(); x > 1 { a.Go(x) } }",
                    "package p\nfunc f(a *R) { if y := a.Q(); y > 1 { a.Go(y) }; y = 4 }",
                ],
            },
            LoweringCase {
                construct: "locals are still renamed",
                source: "package p\nfunc f(a []int) (t int) { for _, v := range a { t = t + v*2 }; return t }",
                same: &["package p\nfunc g(b []int) (s int) { for _, w := range b { s = s + w*2 }; return s }"],
                different: &["package p\nfunc f(a []int) (t int) { for _, v := range a { t = t + v*3 }; return t }"],
            },
        ],
    );
}

#[test]
fn go_literals_keep_their_field_names() {
    assert_lowering_cases(
        Lang::Go,
        &[
            LoweringCase {
                construct: "field called like a parameter",
                source: "package p\nfunc f(a, n int) C { return C{a: n * 2} }",
                same: &["package p\nfunc g(a, k int) C { return C{a: k * 2} }"],
                different: &["package p\nfunc f(b, n int) C { return C{b: n * 2} }"],
            },
            LoweringCase {
                construct: "field of an elided type",
                source: "package p\nfunc f(a, n int) []C { return []C{{a: n}} }",
                same: &["package p\nfunc g(a, k int) []C { return []C{{a: k}} }"],
                different: &["package p\nfunc f(b, n int) []C { return []C{{b: n}} }"],
            },
            LoweringCase {
                construct: "map key",
                source: "package p\nfunc f(a, b int) map[int]int { return map[int]int{a: b * 2} }",
                same: &["package p\nfunc g(x, y int) map[int]int { return map[int]int{x: y * 2} }"],
                different: &[
                    "package p\nfunc f(a, b int) map[int]int { return map[int]int{b: b * 2} }",
                ],
            },
        ],
    );
}
