//! Different spellings of one behavior.

use super::*;

pub(super) const SAME_BEHAVIOR: &[Pair] = &[
    (
        "k_guard_same",
        Lang::Python,
        r#"def f(a, i, k):
    return i < len(a) and a[i] == k
def g(a, i, k):
    return len(a) > i and k == a[i]"#,
    ),
    (
        "k_and_params",
        Lang::Python,
        r#"def f(a: int, b: int, c: int):
    return a < b and b < c
def g(a: int, b: int, c: int):
    return b < c and a < b"#,
    ),
    (
        "k_break",
        Lang::Python,
        r#"def f(xs, t):
    s = 0
    for x in xs:
        if x == t:
            break
        s += x
    return s
def g(ys, k):
    acc = 0
    for y in ys:
        if k == y:
            break
        acc += y
    return acc"#,
    ),
    (
        "k_index_loop",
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
    for x in xs:
        s += x
    return s"#,
    ),
    (
        "k_c_ptrlen",
        Lang::C,
        r#"int f(const int *a, int n) {
  int s = 0;
  for (int i = 0; i < n; i++) { s += a[i]; }
  return s;
}
int g(const int *a, int n) {
  int s = 0;
  int i = 0;
  while (i < n) { s += a[i]; i++; }
  return s;
}"#,
    ),
    (
        "k_dot",
        Lang::Python,
        r#"def f(xs, ys):
    s = 0
    for i in range(len(xs)):
        s += xs[i] * ys[i]
    return s
def g(xs, ys):
    s = 0
    i = 0
    while i < len(xs):
        s += ys[i] * xs[i]
        i += 1
    return s"#,
    ),
    (
        "k_tmp_call",
        Lang::Python,
        r#"def f(r, x):
    v = r.get(x)
    return v + 1
def g(r, x):
    return r.get(x) + 1"#,
    ),
    (
        "k_minmax_int",
        Lang::TypeScript,
        r#"export function f(a: number, b: number): number { return a < b ? a : b; }
export function g(a: number, b: number): number { return b > a ? a : b; }"#,
    ),
    (
        "k_min_rs",
        Lang::Rust,
        r#"pub fn f(a: i32, b: i32) -> i32 { if a < b { a } else { b } }
pub fn g(a: i32, b: i32) -> i32 { if b < a { b } else { a } }"#,
    ),
    (
        "k_bool_tern",
        Lang::Python,
        r#"def f(a: int, b: int, c: int):
    return True if a < b + c else False
def g(a: int, b: int, c: int):
    return a < b + c"#,
    ),
    (
        "k_exist",
        Lang::Python,
        r#"def f(xs):
    for x in xs:
        if x > 3:
            return True
    return False
def g(xs):
    return any(x > 3 for x in xs)"#,
    ),
    (
        "k_mul_int",
        Lang::Python,
        r#"def f(a: int, b: int, c: int):
    return a * b * c + 1
def g(a: int, b: int, c: int):
    return c * (a * b) + 1"#,
    ),
    (
        "k_reduce",
        Lang::TypeScript,
        r#"export function f(xs: number[]): number { return xs.reduce((a, x) => a + x * x, 0); }
export function g(xs: number[]): number {
  let s = 0;
  for (const x of xs) { s += x * x; }
  return s;
}"#,
    ),
    (
        "k_pairs",
        Lang::Python,
        r#"def f(xs):
    n = 0
    for a in xs:
        for b in xs:
            if a.key < b.key:
                n += 1
    return n
def g(items):
    count = 0
    for p in items:
        for q in items:
            if q.key > p.key:
                count += 1
    return count"#,
    ),
    (
        "k_try",
        Lang::Python,
        r#"def f(db, x):
    try:
        db.save(x)
    except Exception:
        db.rollback(x)
def g(store, y):
    try:
        store.save(y)
    except Exception:
        store.rollback(y)"#,
    ),
    (
        "k_div_py_js_try",
        Lang::Python,
        r#"def f(a, b, c):
    try:
        x = a / b
    except ZeroDivisionError:
        x = c
    return x + 1
def g(p, q, r):
    try:
        v = p / q
    except ZeroDivisionError:
        v = r
    return v + 1"#,
    ),
    (
        "u_keep",
        Lang::Python,
        r#"def f(n, emit):
    while n > 0:
        emit(n)
        n -= 1
def g(k, out):
    while 0 < k:
        out(k)
        k = k - 1"#,
    ),
    (
        "ctrl_same_should_merge",
        Lang::Python,
        r#"def f(a, b):
    t = a * b
    return t + 1
def g(x, y):
    return x * y + 1"#,
    ),
    (
        "keep_c_dot_swap",
        Lang::C,
        r#"int f(int *a, int *b, int n) { int s = 0; for (int i = 0; i < n; i++) { s += a[i] * b[i]; } return s; }
int g(int *a, int *b, int n) { int s = 0; int i = 0; while (i < n) { s += b[i] * a[i]; i++; } return s; }"#,
    ),
    (
        "keep_c_dot_nfirst",
        Lang::C,
        r#"int f(int n, int *a, int *b) { int s = 0; for (int i = 0; i < n; i++) { s += a[i] * b[i]; } return s; }
int g(int n, int *a, int *b) { int s = 0; int i = 0; while (i < n) { s += b[i] * a[i]; i++; } return s; }"#,
    ),
    (
        "keep_continue_after_step",
        Lang::Python,
        r#"def f(xs):
    s = 0
    i = 0
    while i < len(xs):
        x = xs[i]
        i += 1
        if x < 0:
            continue
        s += x
    return s
def g(ys):
    t = 0
    k = 0
    while k < len(ys):
        y = ys[k]
        k += 1
        if y < 0:
            continue
        t += y
    return t"#,
    ),
    (
        "keep_transpose_rename",
        Lang::C,
        r#"int f(int **a, int **b, int n) { int s = 0; for (int i = 0; i < n; i++) { for (int j = 0; j < n; j++) { s += a[i][j] * b[j][i]; } } return s; }
int g(int **p, int **q, int m) { int t = 0; int x = 0; while (x < m) { int y = 0; while (y < m) { t += p[x][y] * q[y][x]; y++; } x++; } return t; }"#,
    ),
    (
        "keep_comp_pairs",
        Lang::Python,
        r#"def f(xs):
    return [(a.key, b.key) for a in xs for b in xs]
def g(items):
    return [(p.key, q.key) for p in items for q in items]"#,
    ),
    (
        "keep_try_finally",
        Lang::JavaScript,
        r#"function f(db, x) { try { db.save(x); } catch (e) { db.undo(x); } finally { db.close(x); } }
function g(store, y) { try { store.save(y); } catch (err) { store.undo(y); } finally { store.close(y); } }"#,
    ),
    (
        "keep_try_loop",
        Lang::Python,
        r#"def f(xs, db):
    out = []
    for x in xs:
        try:
            out.append(db.get(x))
        except KeyError:
            continue
    return out
def g(ys, store):
    res = []
    for y in ys:
        try:
            res.append(store.get(y))
        except KeyError:
            continue
    return res"#,
    ),
    (
        "keep_typeof",
        Lang::JavaScript,
        r#"function f(v) { return typeof v === "object" && v !== null; }
function g(w) { return w !== null && typeof w === "object"; }"#,
    ),
    (
        "keep_const_index",
        Lang::Python,
        r#"def f(xs):
    return xs[0] > 0 and xs[1] > 0
def g(ys):
    return ys[1] > 0 and ys[0] > 0"#,
    ),
    (
        "keep_continue_else",
        Lang::Python,
        r#"def f(xs, log):
    s = 0
    for x in xs:
        if x < 0:
            log(x)
            continue
        s += x
    return s
def g(ys, out):
    t = 0
    for y in ys:
        if y < 0:
            out(y)
        else:
            t += y
    return t"#,
    ),
    (
        "keep_break_else",
        Lang::Python,
        r#"def f(xs, t):
    s = 0
    for x in xs:
        if x == t:
            break
        s += x
    return s
def g(xs, t):
    s = 0
    for x in xs:
        if x == t:
            break
        else:
            s += x
    return s"#,
    ),
    (
        "keep_trailing_continue",
        Lang::Python,
        r#"def f(xs, log):
    s = 0
    for x in xs:
        s += x
        if x < 0:
            log(x)
            continue
    return s
def g(xs, log):
    s = 0
    for x in xs:
        s += x
        if x < 0:
            log(x)
    return s"#,
    ),
    (
        "keep_nested_break_and",
        Lang::Python,
        r#"def f(xs, t, a):
    s = 0
    for x in xs:
        if a > 1:
            if x == t:
                break
        s += x
    return s
def g(xs, t, a):
    s = 0
    for x in xs:
        if a > 1 and x == t:
            break
        s += x
    return s"#,
    ),
    (
        "keep_return_then_continue",
        Lang::Python,
        r#"def f(xs, k, log):
    s = 0
    for x in xs:
        if x == k:
            return s
        if x < 0:
            log(x)
            continue
        s += x
    return s
def g(xs, k, log):
    s = 0
    for x in xs:
        if x == k:
            return s
        if x < 0:
            log(x)
        else:
            s += x
    return s"#,
    ),
    (
        "keep_switch_in_loop",
        Lang::Java,
        r#"class T {
  static int f(int[] xs) { int s = 0; int n = 0; for (int x : xs) { switch (x) { case 1: s += 2; break; case 2: s += 3; break; default: break; } n += x; } return s + n; }
  static int g(int[] ys) { int a = 0; int b = 0; for (int y : ys) { switch (y) { case 1: a += 2; break; case 2: a += 3; break; default: break; } b += y; } return a + b; }
}"#,
    ),
    (
        "keep_field_same_branch",
        Lang::Java,
        r#"class T {
  int x;
  void f(boolean c, int v) { if (c) { this.x = v; this.x = v * 3; } }
  void g(boolean d, int w) { if (d) { this.x = w * 3; } }
}"#,
    ),
    (
        "keep_field_overwrite",
        Lang::Java,
        r#"class T {
  int x;
  void f(boolean c, int v) { if (c) { this.x = v; } this.x = v * 3; }
  void g(boolean d, int w) { this.x = w * 3; }
}"#,
    ),
    (
        "keep_field_order",
        Lang::Java,
        r#"class T {
  int a; int b;
  void f(boolean c, int v) { this.a = v * 2; if (c) { this.b = v; } }
  void g(boolean c, int v) { if (c) { this.b = v; } this.a = v * 2; }
}"#,
    ),
    (
        "keep_field_loop_copy",
        Lang::Java,
        r#"class T {
  int x;
  void f(int[] ys, int v) { this.x = 0; for (int q : ys) { if (q > v) { this.x = q; } } }
  void g(int[] zs, int w) { this.x = 0; for (int r : zs) { if (r > w) { this.x = r; } } }
}"#,
    ),
    (
        "keep_field_ternary",
        Lang::Java,
        r#"class T {
  int x;
  void f(boolean c, int v) { if (c) { this.x = v; } else { this.x = v * 3; } }
  void g(boolean c, int v) { this.x = c ? v : v * 3; }
}"#,
    ),
    (
        "keep_field_ternary_default",
        Lang::Java,
        r#"class T {
  int x;
  void f(boolean c, int v) { this.x = 0; if (c) { this.x = v; } }
  void g(boolean c, int v) { this.x = c ? v : 0; }
}"#,
    ),
];
