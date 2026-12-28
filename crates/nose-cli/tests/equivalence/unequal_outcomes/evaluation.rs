//! Effects, tests and reads that happen in another order, in another loop or not at all.

use super::*;

/// `=== same: why` or `=== different: why`, then the functions `f` and `g`.
#[test]
fn effects_tests_and_reads_keep_their_order() {
    let text = include_str!("../../fixtures/evaluation_order.txt");
    let cases = text.split("=== ").skip(1);
    let (same, different): (Vec<Pair>, Vec<Pair>) = cases
        .map(|case| {
            let (title, source) = case.split_once('\n').unwrap();
            (title, Lang::Python, source)
        })
        .partition(|(title, ..)| title.starts_with("same: "));
    assert_pairs(&different, false);
    assert_pairs(&same, true);
}

#[test]
fn text_outside_the_tree_shows_the_variables_it_names() {
    assert_pairs(
        &[
            (
                "an anonymous class reads a local variable",
                Lang::Java,
                r#"class T {
  void f(C c, int k) { final int r = k + 1; c.post(new Runnable() { public void run() { c.drop(r); } }); }
  void g(C c, int k) { final int r = k + 2; c.post(new Runnable() { public void run() { c.drop(r); } }); }
}"#,
            ),
            (
                "a type names a constant",
                Lang::Go,
                r#"package p
func f(x int) int { const n = 3; type T struct { q [n]int }; var m T; return use(m, x) }
func g(x int) int { const n = 4; type T struct { q [n]int }; var m T; return use(m, x) }
"#,
            ),
            (
                "an attribute names a constant",
                Lang::Rust,
                r#"fn f(x: u32) -> u32 { const V: &str = "1"; #[command(version = V)] struct A {} let m = help::<A>(x); check(m, x) }
fn g(x: u32) -> u32 { const V: &str = "2"; #[command(version = V)] struct A {} let m = help::<A>(x); check(m, x) }
"#,
            ),
        ],
        false,
    );
    assert_pairs(
        &[
            (
                "the same class and variable",
                Lang::Java,
                r#"class T {
  void f(C c, int k) { final int r = k + 1; c.post(new Runnable() { public void run() { c.drop(r); } }); }
  void g(C c, int k) { final int r = 1 + k; c.post(new Runnable() { public void run() { c.drop(r); } }); }
}"#,
            ),
            (
                "the name of a type is no variable",
                Lang::C,
                r#"typedef struct { int n; } item;
void f(void *p) { item *it = (item *)p; drop(it->n); drop_all(it); }
void g(void *p) { item *it; it = (item *)p; drop(it->n); drop_all(it); }
"#,
            ),
        ],
        true,
    );
}

/// Each level once took twice as long as the one inside it, so a regression shows up as a hang.
#[test]
fn nested_calls_that_change_their_arguments_are_read_once() {
    let nested = (0..40).fold("a".to_string(), |inner, _| format!("{inner}.next(&b)"));
    let source = |last: &str| format!("func {last}(a T, b int) int {{ return {nested}.{last} }}\n");
    let source = format!("package p\n{}{}", source("f"), source("g"));
    let interner = Interner::new();
    let read = |name: &str| value_fp_named(&interner, &source, Lang::Go, name);
    assert_ne!(read("f"), read("g"));
}
