//! Nested iterations over one source, whose elements are not the same element.

use super::*;

pub(super) const NESTED_SOURCES: &[Pair] = &[
    (
        "elem_nested_pairs",
        Lang::Python,
        r#"def f(xs):
    n = 0
    for a in xs:
        for b in xs:
            if a.key < b.key:
                n += 1
    return n
def g(xs):
    n = 0
    for a in xs:
        for b in xs:
            if a.key < a.key:
                n += 1
    return n"#,
    ),
    (
        "elem_nested_same",
        Lang::Python,
        r#"def f(xs):
    s = 0
    for a in xs:
        for b in xs:
            s += a * b
    return s
def g(xs):
    s = 0
    for a in xs:
        for b in xs:
            s += a * a
    return s"#,
    ),
    (
        "split_c_transpose",
        Lang::C,
        r#"int f(int **a, int **b, int n) { int s = 0; for (int i = 0; i < n; i++) { for (int j = 0; j < n; j++) { s += a[i][j] * b[i][j]; } } return s; }
int g(int **a, int **b, int n) { int s = 0; for (int i = 0; i < n; i++) { for (int j = 0; j < n; j++) { s += a[i][j] * b[j][i]; } } return s; }"#,
    ),
    (
        "split_js_transpose",
        Lang::JavaScript,
        r#"function f(a, b, k, n) { let s = 0; for (let i = 0; i < n; i++) { for (let j = 0; j < n; j++) { s += a[i][j] * b[i][j]; } } return s; }
function g(a, b, k, n) { let s = 0; for (let i = 0; i < n; i++) { for (let j = 0; j < n; j++) { s += a[i][j] * b[j][i]; } } return s; }"#,
    ),
    (
        "split_py_range_transpose",
        Lang::Python,
        r#"def f(a, b, n):
    s = 0
    for i in range(n):
        for j in range(n):
            s += a[i][j] * b[i][j]
    return s
def g(a, b, n):
    s = 0
    for i in range(n):
        for j in range(n):
            s += a[i][j] * b[j][i]
    return s"#,
    ),
    (
        "split_comp_pairs",
        Lang::Python,
        r#"def f(xs):
    return [(a.key, b.key) for a in xs for b in xs]
def g(xs):
    return [(a.key, a.key) for a in xs for b in xs]"#,
    ),
    (
        "split_loop_comp",
        Lang::Python,
        r#"def f(xs):
    out = []
    for a in xs:
        out.append([a.key * b.size for b in xs])
    return out
def g(xs):
    out = []
    for a in xs:
        out.append([b.key * b.size for b in xs])
    return out"#,
    ),
    (
        "split_loop_over_mapped",
        Lang::Python,
        r#"def f(xs, r):
    ys = [x.key for x in xs]
    for a in xs:
        for b in ys:
            r.emit(a.key, b)
def g(xs, r):
    ys = [x.key for x in xs]
    for a in xs:
        for b in ys:
            r.emit(b, b)"#,
    ),
];
