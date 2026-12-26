//! Pairs whose rewrites once erased a difference that a caller can see, next to pairs that
//! must keep converging. Each source holds the functions `f` and `g` of one pair.

use super::*;

#[path = "unequal_outcomes/callbacks.rs"]
mod callbacks;
#[path = "unequal_outcomes/derived_values.rs"]
mod derived_values;
#[path = "unequal_outcomes/evaluation.rs"]
mod evaluation;
#[path = "unequal_outcomes/loop_sources.rs"]
mod loop_sources;
#[path = "unequal_outcomes/operands.rs"]
mod operands;
#[path = "unequal_outcomes/rebinding.rs"]
mod rebinding;

type Pair = (&'static str, Lang, &'static str);

fn assert_pairs(pairs: &[Pair], converge: bool) {
    let i = Interner::new();
    let wrong: Vec<&str> = pairs
        .iter()
        .filter(|&&(_, lang, src)| {
            let f = value_fp_named(&i, src, lang, "f");
            assert!(!f.is_empty(), "an empty fingerprint proves nothing: {src}");
            (f == value_fp_named(&i, src, lang, "g")) != converge
        })
        .map(|&(name, ..)| name)
        .collect();
    assert!(wrong.is_empty(), "expected converge={converge}: {wrong:?}");
}

#[test]
fn continue_runs_the_update_of_a_for_loop() {
    assert_pairs(
        &[
            (
                "while that skips the step",
                Lang::C,
                "int f(int *a, int n) { int s = 0; for (int i = 0; i < n; i++) { if (a[i] < 0) { s += 1; continue; } s += a[i]; } return s; }
                 int g(int *a, int n) { int s = 0; int i = 0; while (i < n) { if (a[i] < 0) { s += 1; continue; } s += a[i]; i++; } return s; }",
            ),
            (
                "continue in a try",
                Lang::JavaScript,
                "function f(a, n, r) { for (let i = 0; i < n; i++) { try { if (r.skip(a[i])) continue; r.save(a[i]); } catch (e) { r.fail(e); } } return n; }
                 function g(a, n, r) { let i = 0; while (i < n) { try { if (r.skip(a[i])) continue; r.save(a[i]); } catch (e) { r.fail(e); } i++; } return n; }",
            ),
            (
                "the inner loop owns the continue",
                Lang::Java,
                "class T { static int f(int[] a, int n) { int s = 0; for (int i = 0; i < n; i++) { for (int x : a) { if (x < i) continue; s += x; } s *= 2; } return s; }
                 static int g(int[] a, int n) { int s = 0; for (int i = 0; i < n; i++) { for (int x : a) { if (x < i) continue; s += x; } s *= 3; } return s; } }",
            ),
        ],
        false,
    );
    assert_pairs(
        &[
            (
                "else branch",
                Lang::JavaScript,
                "function f(a, n, log) { let s = 0; for (let i = 0; i < n; i++) { if (a[i] < 0) { log(a[i]); continue; } s += a[i]; } return s; }
                 function g(a, n, log) { let s = 0; for (let i = 0; i < n; i++) { if (a[i] < 0) { log(a[i]); } else { s += a[i]; } } return s; }",
            ),
            (
                "for-each",
                Lang::Java,
                "class T { static int f(int[] a) { int s = 0; for (int i = 0; i < a.length; i++) { if (a[i] < 0) continue; if (a[i] > 9) continue; s += a[i]; } return s; }
                 static int g(int[] a) { int s = 0; for (int x : a) { if (x < 0) continue; if (x > 9) continue; s += x; } return s; } }",
            ),
            (
                "guard around the rest",
                Lang::Go,
                "package p\nfunc f(a []int, n int) int { s := 0; for i := 0; i < n; i++ { if a[i] == 7 { continue }; s += a[i] }; return s }
                 func g(a []int, n int) int { s := 0; for i := 0; i < n; i++ { if a[i] != 7 { s += a[i] } }; return s }",
            ),
        ],
        true,
    );
}

#[test]
fn a_boolean_result_is_not_its_condition_or_a_number() {
    assert_pairs(
        &[
            (
                "python ternary",
                Lang::Python,
                "def f(x, y):\n    return True if x + y else False\ndef g(x, y):\n    return x + y\n",
            ),
            (
                "typescript ternary",
                Lang::TypeScript,
                "function f(a: string, b: string) { return (a.length - b.length) ? true : false; }
                 function g(a: string, b: string) { return a.length - b.length; }",
            ),
            (
                "c ternary",
                Lang::C,
                "bool f(int a, int b) { return a & b ? true : false; }
                 int g(int a, int b) { return a & b; }",
            ),
            (
                "javascript search that returns numbers",
                Lang::JavaScript,
                "function f(xs, k) { for (const x of xs) { if (x === k) return 1; } return 0; }
                 function g(xs, k) { for (const x of xs) { if (x === k) return true; } return false; }",
            ),
        ],
        false,
    );
    assert_pairs(
        &[
            (
                "comparison",
                Lang::Python,
                "def f(a: int, b: int):\n    return True if a < b else False\ndef g(a: int, b: int):\n    return a < b\n",
            ),
            (
                "java condition",
                Lang::Java,
                "class T { boolean f(S s) { return s.ready() ? true : false; } boolean g(S s) { return s.ready(); } }",
            ),
            (
                "negation converts",
                Lang::JavaScript,
                "function f(a, b) { return a & b ? false : true; } function g(a, b) { return !(a & b); }",
            ),
            (
                "c search that returns numbers",
                Lang::C,
                "int f(int *xs, int n) { for (int i = 0; i < n; i++) { if (xs[i] == 0) { return 1; } } return 0; }
                 bool g(int *xs, int n) { for (int i = 0; i < n; i++) { if (xs[i] == 0) { return true; } } return false; }",
            ),
        ],
        true,
    );
}

#[test]
fn callback_bodies_keep_every_statement() {
    assert_pairs(callbacks::APART, false);
    assert_pairs(callbacks::EQUAL, true);
}

#[test]
fn operands_with_effects_keep_their_order() {
    assert_pairs(operands::APART, false);
    assert_pairs(operands::EQUAL, true);
}

#[test]
fn defaults_lengths_and_constants_keep_what_decides_them() {
    assert_pairs(derived_values::APART, false);
    assert_pairs(derived_values::EQUAL, true);
}

#[test]
fn a_loop_result_names_what_is_iterated() {
    assert_pairs(loop_sources::APART, false);
    assert_pairs(loop_sources::EQUAL, true);
}

#[test]
fn a_read_stays_on_its_side_of_a_rebinding() {
    assert_pairs(rebinding::APART, false);
    assert_pairs(rebinding::EQUAL, true);
}

/// The value that `x` has after `fill(&x)` differs from the one before, but is no larger a
/// computation. Counting it as one made boilerplate a shared sub-computation of `near`.
#[test]
fn a_reference_argument_does_not_make_a_value_heavier() {
    let source =
        "int f(int q) { int x = 0; one(&x); two(&x); three(&x); four(&x); return use(x); }";
    let interner = Interner::new();
    let il =
        nose_frontend::lower_source(FileId(0), "t", source.as_bytes(), Lang::C, &interner).unwrap();
    let il = normalize(&il, &interner, &NormalizeOptions::default());
    let anchors = nose_normalize::value_anchors(&il, first_func(&il), &interner);
    assert_eq!(anchors.len(), 0);
}
