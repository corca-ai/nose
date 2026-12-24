use super::*;

#[test]
fn swift_conditions_and_branches_are_kept() {
    assert_lowering_cases(
        Lang::Swift,
        &[
            LoweringCase {
                construct: "else branch",
                source: "func f(_ a: Bool, _ b: Int) -> Int {
                    var r = b * 2
                    if a { r = r + 1 } else { r = r - 7 }
                    return r
                }",
                same: &["func g(_ c: Bool, _ d: Int) -> Int {
                    var s = d * 2
                    if c {
                        s = s + 1
                    } /* otherwise */ else {
                        s = s - 7
                    }
                    return s
                }"],
                different: &[
                    "func f(_ a: Bool, _ b: Int) -> Int {
                        var r = b * 2
                        if a { r = r + 1 }
                        return r
                    }",
                    "func f(_ a: Bool, _ b: Int) -> Int {
                        var r = b * 2
                        if a { r = r + 1 } else { r = r - 8 }
                        return r
                    }",
                    "func f(_ a: Bool, _ b: Int) -> Int {
                        var r = b * 2
                        if a { r = r + 1 } else if b > 3 { r = r - 7 }
                        return r
                    }",
                ],
            },
            LoweringCase {
                construct: "empty then branch",
                source: "func f(_ a: Bool, _ b: Int) -> Int {
                    if a { } else { return b * 2 }
                    return b + 7
                }",
                same: &["func g(_ c: Bool, _ d: Int) -> Int {
                    if c { } else { return d * 2 }
                    return d + 7
                }"],
                different: &["func f(_ a: Bool, _ b: Int) -> Int {
                    if a { return b * 2 }
                    return b + 7
                }"],
            },
            LoweringCase {
                construct: "guard",
                source: "func f(_ a: Int, _ b: Int) -> Int {
                    guard a > b else { return 7 }
                    return a + b * 2
                }",
                same: &["func g(_ c: Int, _ d: Int) -> Int {
                    if !(c > d) { return 7 }
                    return c + d * 2
                }"],
                different: &["func f(_ a: Int, _ b: Int) -> Int {
                    if a > b { return 7 }
                    return a + b * 2
                }"],
            },
        ],
    );
}

#[test]
fn swift_comma_conditions_are_kept() {
    assert_lowering_cases(
        Lang::Swift,
        &[
            LoweringCase {
                construct: "comma conditions",
                source: "func f(_ a: Int, _ b: Int) -> Int {
                    if a > b, b > 1 { return a * 2 }
                    return a + b
                }",
                same: &["func g(_ c: Int, _ d: Int) -> Int {
                    if c > d && d > 1 { return c * 2 }
                    return c + d
                }"],
                different: &[
                    "func f(_ a: Int, _ b: Int) -> Int {
                        if a > b { return a * 2 }
                        return a + b
                    }",
                    "func f(_ a: Int, _ b: Int) -> Int {
                        if a > b, b < 5 { return a * 2 }
                        return a + b
                    }",
                ],
            },
            LoweringCase {
                construct: "conditions after an optional binding",
                source: "func f(_ a: Int?, _ b: Int) -> Int {
                    if let x = a, x > b { return x + b }
                    return b * 2
                }",
                same: &["func g(_ c: Int?, _ d: Int) -> Int {
                    if let x = c, x > d { return x + d }
                    return d * 2
                }"],
                different: &[
                    "func f(_ a: Int?, _ b: Int) -> Int {
                        if let x = a, x < b { return x + b }
                        return b * 2
                    }",
                    "func f(_ a: Int?, _ b: Int?) -> Int {
                        if let x = b, x > b { return x + b }
                        return b * 2
                    }",
                ],
            },
        ],
    );
}

#[test]
fn swift_loop_conditions_and_filters_are_kept() {
    assert_lowering_cases(
        Lang::Swift,
        &[
            LoweringCase {
                construct: "while conditions",
                source: "func f(_ a: Int, _ b: Int) -> Int {
                    var i = a
                    while i > b, i > 1 { i = i / 2 }
                    return i
                }",
                same: &["func g(_ c: Int, _ d: Int) -> Int {
                    var j = c
                    while j > d && j > 1 { j = j / 2 }
                    return j
                }"],
                different: &["func f(_ a: Int, _ b: Int) -> Int {
                    var i = a
                    while i > b { i = i / 2 }
                    return i
                }"],
            },
            LoweringCase {
                construct: "for where",
                source: "func f(_ xs: [Int]) -> Int {
                    var t = 0
                    for x in xs where x > 2 { t += x * 3 }
                    return t
                }",
                same: &["func g(_ ys: [Int]) -> Int {
                    var u = 0
                    for y in ys { if y > 2 { u += y * 3 } }
                    return u
                }"],
                different: &["func f(_ xs: [Int]) -> Int {
                    var t = 0
                    for x in xs { t += x * 3 }
                    return t
                }"],
            },
            LoweringCase {
                construct: "for case",
                source: "func f(_ xs: [Int?]) -> Int {
                    var t = 0
                    for case let x? in xs { t += x * 3 }
                    return t
                }",
                same: &["func g(_ ys: [Int?]) -> Int {
                    var u = 0
                    for case let x? in ys { u += x * 3 }
                    return u
                }"],
                different: &["func f(_ xs: [Int?]) -> Int {
                    var t = 0
                    for x in xs { t += x * 3 }
                    return t
                }"],
            },
        ],
    );
}

#[test]
fn swift_switches_and_loops_keep_their_exits() {
    assert_lowering_cases(
        Lang::Swift,
        &[
            LoweringCase {
                construct: "break in a switch leaves the switch, not the loop",
                source: "func f(_ xs: [Int]) -> Int {
                    var n = 0
                    for x in xs { switch x { case 0: break; default: n += x } }
                    return n
                }",
                same: &["func g(_ ys: [Int]) -> Int {
                    var m = 0
                    for y in ys { if y == 0 { } else { m += y } }
                    return m
                }"],
                different: &["func f(_ xs: [Int]) -> Int {
                    var n = 0
                    for x in xs { if x == 0 { break } else { n += x } }
                    return n
                }"],
            },
            LoweringCase {
                construct: "fallthrough",
                source: "func f(_ x: Int) -> Int {
                    var n = 0
                    switch x { case 1: n += 1; fallthrough
                    case 2: n += 2
                    default: break }
                    return n
                }",
                same: &["func g(_ y: Int) -> Int {
                    var m = 0
                    switch y { case 1: m += 1; fallthrough
                    case 2: m += 2
                    default: break }
                    return m
                }"],
                different: &["func f(_ x: Int) -> Int {
                    var n = 0
                    switch x { case 1: n += 1
                    case 2: n += 2
                    default: break }
                    return n
                }"],
            },
            LoweringCase {
                construct: "where on a case",
                source: "func f(_ x: Int, _ c: Bool) -> Int { switch x { case 1 where c: return 2; default: return 3 } }",
                same: &[
                    "func g(_ y: Int, _ d: Bool) -> Int { switch y { case 1 where d: return 2; default: return 3 } }",
                    "func g(_ y: Int, _ d: Bool) -> Int { if y == 1 && d { return 2 } else { return 3 } }",
                ],
                different: &[
                    "func f(_ x: Int, _ c: Bool) -> Int { switch x { case 1: return 2; default: return 3 } }",
                    "func f(_ x: Int, _ c: Bool) -> Int { if x == 1 || x == c { return 2 } else { return 3 } }",
                ],
            },
            LoweringCase {
                construct: "repeat runs its body first",
                source: "func f(_ a: Int) -> Int { var i = a; repeat { i += 2 } while i < 9; return i }",
                same: &["func g(_ b: Int) -> Int { var j = b; repeat { j += 2 } while j < 9; return j }"],
                different: &[
                    "func f(_ a: Int) -> Int { var i = a; while i < 9 { i += 2 }; return i }",
                    "func f(_ a: Int) -> Int { var i = a; repeat { i += 2 } while i < 8; return i }",
                ],
            },
        ],
    );
}

#[test]
fn swift_operands_keep_their_operators_and_positions() {
    assert_lowering_cases(
        Lang::Swift,
        &[
            LoweringCase {
                construct: "optional chaining",
                source: "func f(_ x: C?) -> Int? { return x?.y.z }",
                same: &["func g(_ w: C?) -> Int? { return w?.y.z }"],
                different: &[
                    "func f(_ x: C?) -> Int? { return x.y.z }",
                    "func f(_ x: C?) -> Int? { return x.y?.z }",
                ],
            },
            LoweringCase {
                construct: "optional subscript and call",
                source: "func f(_ x: [Int]?, _ h: H) -> Int? { return h.go(x?[0]) }",
                same: &["func g(_ w: [Int]?, _ k: H) -> Int? { return k.go(w?[0]) }"],
                different: &[
                    "func f(_ x: [Int]?, _ h: H) -> Int? { return h.go(x[0]) }",
                    "func f(_ x: [Int]?, _ h: H) -> Int? { return h?.go(x?[0]) }",
                ],
            },
            LoweringCase {
                construct: "inout argument",
                source: "func f(_ a: Int, _ h: H) { h.go(&a) }",
                same: &["func g(_ b: Int, _ k: H) { k.go(&b) }"],
                different: &["func f(_ a: Int, _ h: H) { h.go(a) }"],
            },
            LoweringCase {
                construct: "one-sided range",
                source: "func f(_ a: [Int], _ n: Int) -> [Int] { return a[n...] }",
                same: &["func g(_ b: [Int], _ m: Int) -> [Int] { return b[m...] }"],
                different: &[
                    "func f(_ a: [Int], _ n: Int) -> [Int] { return a[n] }",
                    "func f(_ a: [Int], _ n: Int) -> [Int] { return a[...n] }",
                ],
            },
            LoweringCase {
                construct: "upper bound of a one-sided range",
                source: "func f(_ a: [Int], _ n: Int) -> [Int] { return a[...n] }",
                same: &["func g(_ b: [Int], _ m: Int) -> [Int] { return b[...m] }"],
                different: &["func f(_ a: [Int], _ n: Int) -> [Int] { return a[..<n] }"],
            },
            LoweringCase {
                construct: "tuple binding",
                source: "func f(_ p: (Int, Int)) -> Int { let (x, _) = p; return x * 2 }",
                same: &[
                    "func g(_ q: (Int, Int)) -> Int { let (y, _) = q; return y * 2 }",
                    "func g(_ q: (Int, Int)) -> Int { let y = q.0; return y * 2 }",
                ],
                different: &["func f(_ p: (Int, Int)) -> Int { let (_, x) = p; return x * 2 }"],
            },
            LoweringCase {
                construct: "loop tuple binding",
                source: "func f(_ a: [(Int, Int)], _ h: H) { for (x, _) in a { h.go(x) } }",
                same: &["func g(_ b: [(Int, Int)], _ k: H) { for (y, _) in b { k.go(y) } }"],
                different: &["func f(_ a: [(Int, Int)], _ h: H) { for (_, x) in a { h.go(x) } }"],
            },
            LoweringCase {
                construct: "loop case binding",
                source: "func f(_ a: [E], _ h: H) { for case .some(let x) in a { h.go(x) } }",
                same: &["func g(_ b: [E], _ k: H) { for case .some(let y) in b { k.go(y) } }"],
                different: &[
                    "func f(_ a: [E], _ h: H) { for case .other(let x) in a { h.go(x) } }",
                ],
            },
        ],
    );
}

#[test]
fn swift_catch_patterns_are_kept() {
    assert_lowering_cases(
        Lang::Swift,
        &[LoweringCase {
            construct: "catch pattern",
            source: "func f(_ a: A) { do { try a.run(1) } catch E.gone { a.x(2) } catch { a.y(3) } }",
            same: &[
                "func g(_ b: A) { do { try b.run(1) } catch E.gone { b.x(2) } catch let e { b.y(3) } }",
            ],
            different: &[
                "func f(_ a: A) { do { try a.run(1) } catch E.lost { a.x(2) } catch { a.y(3) } }",
                "func f(_ a: A) { do { try a.run(1) } catch { a.x(2); a.y(3) } }",
            ],
        }],
    );
}

/// `closed = true` is a store to a property unless the function declares `closed`.
#[test]
fn swift_stores_to_undeclared_names_are_kept() {
    assert_lowering_cases(
        Lang::Swift,
        &[
            LoweringCase {
                construct: "store to a property",
                source: "func f(_ a: Res) { a.go(3); closed = true; a.stop(7) }",
                same: &["func g(_ b: Res) { b.go(3); closed = true; b.stop(7) }"],
                different: &[
                    "func f(_ a: Res) { a.go(3); a.stop(7) }",
                    "func f(_ a: Res) { a.go(3); opened = true; a.stop(7) }",
                    "func f(_ a: Res) { a.go(3); let closed = true; a.stop(7) }",
                ],
            },
            LoweringCase {
                construct: "compound store in a closure",
                source: "func f(_ a: Res) { a.each { e in count += e.size } }",
                same: &["func g(_ b: Res) { b.each { x in count += x.size } }"],
                different: &["func f(_ a: Res) { a.each { e in total += e.size } }"],
            },
            LoweringCase {
                construct: "property that is read and cleared",
                source: "func f(_ a: Res) { if res != nil { res.close(1); res = nil } }",
                same: &["func g(_ b: Res) { if res != nil { res.close(1); res = nil } }"],
                different: &["func f(_ res: Res) { if res != nil { res.close(1) } }"],
            },
            LoweringCase {
                construct: "locals are still renamed",
                source: "func f(_ a: Res) -> Int { var t = 0; for (i, v) in a { t = i + v * 2 }; return t }",
                same: &["func g(_ b: Res) -> Int { var s = 0; for (j, w) in b { s = j + w * 2 }; return s }"],
                different: &["func f(_ a: Res) -> Int { var t = 0; for (i, v) in a { t = v + i * 2 }; return t }"],
            },
        ],
    );
}

/// The grammar groups most of these differently from Swift.
#[test]
fn swift_operators_follow_the_precedence_of_the_language() {
    assert_lowering_cases(
        Lang::Swift,
        &[
            LoweringCase {
                construct: "&& and ||",
                source: "func f(a: T, b: T, c: T, d: T) -> T { return a && b || c }",
                same: &["func f(a: T, b: T, c: T, d: T) -> T { return (a && b) || c }"],
                different: &["func f(a: T, b: T, c: T, d: T) -> T { return a && (b || c) }"],
            },
            LoweringCase {
                construct: "& and ==",
                source: "func f(a: T, b: T, c: T, d: T) -> T { return a & b == c }",
                same: &["func f(a: T, b: T, c: T, d: T) -> T { return (a & b) == c }"],
                different: &["func f(a: T, b: T, c: T, d: T) -> T { return a & (b == c) }"],
            },
            LoweringCase {
                construct: "<< and *",
                source: "func f(a: T, b: T, c: T, d: T) -> T { return a * b << c }",
                same: &["func f(a: T, b: T, c: T, d: T) -> T { return a * (b << c) }"],
                different: &["func f(a: T, b: T, c: T, d: T) -> T { return (a * b) << c }"],
            },
            LoweringCase {
                construct: "?? and ==",
                source: "func f(a: T, b: T, c: T, d: T) -> T { return a ?? b == c }",
                same: &[],
                different: &["func f(a: T, b: T, c: T, d: T) -> T { return a ?? (b == c) }"],
            },
            LoweringCase {
                construct: "comparison in parentheses",
                source: "func f(a: T, b: T, c: T, d: T) -> T { return a == (b && c) }",
                same: &[],
                different: &["func f(a: T, b: T, c: T, d: T) -> T { return a == b && c }"],
            },
            LoweringCase {
                construct: "minus",
                source: "func f(a: T, b: T, c: T, d: T) -> T { return -a + b }",
                same: &["func f(a: T, b: T, c: T, d: T) -> T { return (-a) + b }"],
                different: &["func f(a: T, b: T, c: T, d: T) -> T { return -(a + b) }"],
            },
            LoweringCase {
                construct: "prefix before a chain",
                source: "func f(a: T, b: T, c: T, d: T) -> T { return -a.b(c).d }",
                same: &[],
                different: &[
                    "func f(a: T, b: T, c: T, d: T) -> T { return (-a).b(c).d }",
                    "func f(a: T, b: T, c: T, d: T) -> T { return (-a.b(c)).d }",
                ],
            },
            LoweringCase {
                construct: "prefix before parentheses",
                source: "func f(a: T, b: T, c: T, d: T) -> T { return -(a | b) }",
                same: &[],
                different: &["func f(a: T, b: T, c: T, d: T) -> T { return ~(a | b) }"],
            },
            LoweringCase {
                construct: "conditional",
                source: "func f(a: T, b: T, c: T, d: T) -> T { return a ? b : c ? b : d }",
                same: &["func f(a: T, b: T, c: T, d: T) -> T { return a ? b : (c ? b : d) }"],
                different: &["func f(a: T, b: T, c: T, d: T) -> T { return (a ? b : c) ? b : d }"],
            },
            LoweringCase {
                construct: "overflow operators",
                source: "func f(a: T, b: T, c: T, d: T) -> T { return a &* b &+ c }",
                same: &["func f(a: T, b: T, c: T, d: T) -> T { return (a &* b) &+ c }"],
                different: &["func f(a: T, b: T, c: T, d: T) -> T { return a &* (b &+ c) }"],
            },
            LoweringCase {
                construct: "chain of a custom operator",
                source: "func f(a: T, b: T, c: T, d: T) -> T { return a |> b |> c }",
                same: &[],
                different: &[
                    "func f(a: T, b: T, c: T, d: T) -> T { return a |> (b |> c) }",
                    "func f(a: T, b: T, c: T, d: T) -> T { return (a |> b) |> c }",
                ],
            },
            LoweringCase {
                construct: "mixed custom operators",
                source: "func f(a: T, b: T, c: T, d: T) -> T { return a |> b == c }",
                same: &[],
                different: &[
                    "func f(a: T, b: T, c: T, d: T) -> T { return a |> (b == c) }",
                    "func f(a: T, b: T, c: T, d: T) -> T { return (a |> b) == c }",
                ],
            },
        ],
    );
}

/// `nil` is an unnamed token in the grammar.
#[test]
fn swift_nil_is_kept() {
    assert_lowering_cases(
        Lang::Swift,
        &[
            LoweringCase {
                construct: "tuple",
                source: "func f(a: T, b: T, c: T, d: T) -> T { return (nil, a) }",
                same: &[],
                different: &["func f(a: T, b: T, c: T, d: T) -> T { return a }", "func f(a: T, b: T, c: T, d: T) -> T { return (a, nil) }"],
            },
            LoweringCase {
                construct: "closure",
                source: "func f(a: T, b: T, c: T, d: T) -> T { return a.map { x in nil } }",
                same: &["func f(a: T, b: T, c: T, d: T) -> T { return a.map { x in return nil } }"],
                different: &["func f(a: T, b: T, c: T, d: T) -> T { return a.map { x in } }"],
            },
            LoweringCase {
                construct: "pattern",
                source: "func f(a: T, b: T, c: T) -> T { switch a { case nil: return b; default: return c } }",
                same: &[],
                different: &["func f(a: T, b: T, c: T) -> T { switch b { case nil: return b; default: return c } }"],
            },
        ],
    );
}

/// `n &+= y` on a property is a store that callers can see, like `n += y`.
#[test]
fn swift_overflow_assignments_to_properties_are_kept() {
    assert_lowering_cases(
        Lang::Swift,
        &[LoweringCase {
            construct: "property",
            source: "final class C { func f(x: Int, y: Int) -> Int { n &+= y; return x * 3 + y } }",
            same: &[],
            different: &[
                "final class C { func f(x: Int, y: Int) -> Int { m &+= y; return x * 3 + y } }",
                "final class C { func f(x: Int, y: Int) -> Int { n &-= y; return x * 3 + y } }",
                "final class C { func f(x: Int, y: Int) -> Int { ; return x * 3 + y } }",
            ],
        }],
    );
}
