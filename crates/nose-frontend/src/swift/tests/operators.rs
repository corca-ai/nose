use super::*;

fn lowered(expression: &str) -> String {
    let source = format!("func f(a: T, b: T, c: T, d: T) -> T {{\n    return {expression}\n}}\n");
    let (il, interner) = il_with_interner(&source);
    il.to_sexpr(il.root, &interner)
}

/// The grammar groups most of these differently from Swift.
#[test]
fn operators_are_grouped_by_the_precedence_of_the_language() {
    for (plain, grouped) in [
        ("a && b || c", "(a && b) || c"),
        ("a || b && c", "a || (b && c)"),
        ("a & b == c", "(a & b) == c"),
        ("a * b << c", "a * (b << c)"),
        ("a | b * c", "a | (b * c)"),
        ("a - b - c", "(a - b) - c"),
        ("a ..< b + c", "a ..< (b + c)"),
        ("a ?? b == c", "(a ?? b) == c"),
        ("a ?? b ?? c", "a ?? (b ?? c)"),
        ("a &* b &+ c", "(a &* b) &+ c"),
        ("a == b ? c : d || a", "(a == b) ? c : (d || a)"),
        ("a ? b : c ? d : a", "a ? b : (c ? d : a)"),
        ("a ? nil : b", "a ? (nil) : (b)"),
        ("-a + b", "(-a) + b"),
        ("-a * b ?? c", "((-a) * b) ?? c"),
        ("!a == b && c", "((!a) == b) && c"),
        ("-a.b(c).d", "-(a.b(c).d)"),
        ("!a[b]", "!(a[b])"),
        ("-(a).b", "-(a.b)"),
        ("a + -(b + c) * d", "a + ((-(b + c)) * d)"),
        ("!(a ?? b).c", "!((a ?? b).c)"),
        ("a &+= b ? c : d", "a &+= (b ? c : d)"),
    ] {
        assert_eq!(lowered(plain), lowered(grouped), "{plain}");
    }
}

#[test]
fn parentheses_stop_the_grouping_of_operators() {
    for (plain, grouped) in [
        ("a && b || c", "a && (b || c)"),
        ("a == b && c", "a == (b && c)"),
        ("a - b - c", "a - (b - c)"),
        ("a ? b : c ? d : a", "(a ? b : c) ? d : a"),
        ("-a + b", "-(a + b)"),
        ("-a.b", "(-a).b"),
        ("!a.b(c)", "(!a).b(c)"),
        ("-(a + b)", "~(a + b)"),
        ("B<C>.self", "B<C?>.self"),
        ("a |> b |> c", "a |> (b |> c)"),
        ("a |> b |> c", "(a |> b) |> c"),
        ("a |> b == c", "a |> (b == c)"),
        ("a |> b == c", "(a |> b) == c"),
    ] {
        assert_ne!(lowered(plain), lowered(grouped), "{plain} and {grouped}");
    }
}

/// `nil` is an unnamed token in the grammar.
#[test]
fn nil_is_a_value_in_every_position() {
    for (with_nil, without) in [
        ("(nil, a)", "a"),
        ("a.map { x in nil }", "a.map { x in }"),
        ("\"\\(nil)\"", "\"\\(a)\""),
    ] {
        assert_ne!(lowered(with_nil), lowered(without), "{with_nil}");
    }
    for (one, other) in [
        ("a.map { x in nil }", "a.map { x in return nil }"),
        ("(nil)", "nil"),
    ] {
        assert_eq!(lowered(one), lowered(other), "{one}");
    }
}

/// `&-` and `&-=` have the same node kind.
#[test]
fn only_a_compound_assignment_stores_to_a_property() {
    let is_outer_place = |expression| lowered(expression).contains("\\global");
    assert!(is_outer_place("n &-= a"));
    assert!(!is_outer_place("n &- a"));
}

/// The grammar reads these generic arguments as comparisons.
#[test]
fn a_misread_generic_argument_stays_together() {
    for expression in ["a != B<C>.self", "a != B<C?>.self"] {
        let il = lowered(expression);
        assert!(il.contains("(return\n        (binop Ne"), "{il}");
    }
}
