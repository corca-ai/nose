//! Loops whose index does not visit every element, or whose bound is not a length.

use super::*;

pub(super) const INDEX_RANGES: &[Pair] = &[
    (
        "len_which",
        Lang::Python,
        r#"def f(xs, ys):
    s = 0
    for i in range(len(xs)):
        s += xs[i] * ys[i]
    return s
def g(xs, ys):
    s = 0
    for i in range(len(ys)):
        s += xs[i] * ys[i]
    return s"#,
    ),
    (
        "cond_induction",
        Lang::Python,
        r#"def f(xs):
    s = 0
    i = 0
    while i < len(xs):
        s += xs[i]
        i += 1
    return s
def g(xs):
    s = 0
    i = 0
    while i < len(xs):
        s += xs[i]
        if xs[i] > 0:
            i += 1
    return s"#,
    ),
    (
        "r_skip_ws",
        Lang::JavaScript,
        r#"function f(s, xs) {
  let i = 0;
  let n = 0;
  while (i < xs.length) {
    n += xs[i];
    if (xs[i] === s) { i += 1; }
  }
  return n;
}
function g(s, xs) {
  let i = 0;
  let n = 0;
  while (i < xs.length) {
    n += xs[i];
    i += 1;
  }
  return n;
}"#,
    ),
    (
        "js_prefix_len",
        Lang::JavaScript,
        r#"function f(xs, n) { let s = 0; for (let i = 0; i < n; i++) s += xs[i]; return s; }
function g(xs, n) { let s = 0; for (const x of xs) s += x; return s; }"#,
    ),
    (
        "py_prefix_sum_n",
        Lang::Python,
        r#"def f(xs, n):
    s = 0
    i = 0
    while i < n:
        s += xs[i]
        i += 1
    return s
def g(xs, n):
    s = 0
    for x in xs:
        s += x
    return s"#,
    ),
    (
        "java_prefix_n",
        Lang::Java,
        r#"class T {
  static int f(int[] a, int n) { int s = 0; for (int i = 0; i < n; i++) { s += a[i]; } return s; }
  static int g(int[] a, int n) { int s = 0; for (int x : a) { s += x; } return s; }
}"#,
    ),
    (
        "split_len_other",
        Lang::Python,
        r#"def f(xs, ys):
    s = 0
    for y in ys:
        s += y
    return s
def g(xs, ys):
    s = 0
    for i in range(len(xs)):
        s += ys[i]
    return s"#,
    ),
    (
        "split_enum_other",
        Lang::Python,
        r#"def f(xs, ys):
    s = 0
    for i, x in enumerate(xs):
        s += ys[i]
    return s
def g(xs, ys):
    s = 0
    for y in ys:
        s += y
    return s"#,
    ),
    (
        "split_continue_before_step",
        Lang::JavaScript,
        r#"function f(xs) { let s = 0; let i = 0; while (i < xs.length) { s += xs[i]; if (xs[i] > 3) { if (s < 9) { s += 1; continue; } s += 2; } i += 1; } return s; }
function g(xs) { let s = 0; let i = 0; while (i < xs.length) { s += xs[i]; if (xs[i] > 3) { if (s < 9) { s += 1; } else { s += 2; } } i += 1; } return s; }"#,
    ),
    (
        "split_c_bound",
        Lang::C,
        r#"int f(int n, int m, int *a, int *b) { int s = 0; for (int i = 0; i < n; i++) { s += a[i] * b[i]; } return s; }
int g(int n, int m, int *a, int *b) { int s = 0; for (int i = 0; i < m; i++) { s += a[i] * b[i]; } return s; }"#,
    ),
];
