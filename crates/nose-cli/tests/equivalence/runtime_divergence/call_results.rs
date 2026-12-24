//! Calls that run in another order, another number of times, or only sometimes.

use super::*;

pub(super) const CALL_RESULTS: &[Pair] = &[
    (
        "r_queue",
        Lang::Python,
        r#"def pop_pair(q):
    first = q.pop()
    second = q.pop()
    return first - second
def pop_pair_rev(q):
    second = q.pop()
    first = q.pop()
    return first - second"#,
    ),
    (
        "r_js_queue",
        Lang::JavaScript,
        r#"function popPair(q) {
  const a = q.shift();
  const b = q.shift();
  return a - b;
}
function popSame(q) {
  const a = q.shift();
  return a - a;
}"#,
    ),
    (
        "java_scanner_order",
        Lang::Java,
        r#"class T {
  static int f(java.util.Scanner in) {
    int a = in.nextInt();
    int b = in.nextInt();
    return a - b;
  }
  static int g(java.util.Scanner in) {
    int b = in.nextInt();
    int a = in.nextInt();
    return a - b;
  }
}"#,
    ),
    (
        "r_js_order",
        Lang::JavaScript,
        r#"function f(m, k, v) {
  const old = m.get(k);
  m.set(k, v);
  return old;
}
function g(m, k, v) {
  m.set(k, v);
  const old = m.get(k);
  return old;
}"#,
    ),
    (
        "call_twice",
        Lang::Python,
        r#"def f(r):
    a = r.read()
    return a + a
def g(r):
    a = r.read()
    b = r.read()
    return a + b"#,
    ),
    (
        "js_call_twice",
        Lang::JavaScript,
        r#"function f(it) {
  const a = it.next();
  return [a, a];
}
function g(it) {
  const a = it.next();
  const b = it.next();
  return [a, b];
}"#,
    ),
    (
        "call_bound_vs_stmt_order",
        Lang::Python,
        r#"def f(r, x):
    v = r.get(x)
    r.clear()
    return v
def g(r, x):
    r.clear()
    v = r.get(x)
    return v"#,
    ),
    (
        "call_dropped",
        Lang::Python,
        r#"def f(r, x):
    status = r.save(x)
    return x * 2 + 1
def g(r, x):
    return x * 2 + 1"#,
    ),
    (
        "rs_iter_next",
        Lang::Rust,
        r#"pub fn f(it: &mut It) -> i32 {
    let a = it.pull();
    a + a
}
pub fn g(it: &mut It) -> i32 {
    let a = it.pull();
    let b = it.pull();
    a + b
}"#,
    ),
    (
        "java_call_twice",
        Lang::Java,
        r#"class T {
  static int f(java.util.Scanner in) {
    int a = in.nextInt();
    return a - a + 1;
  }
  static int g(java.util.Scanner in) {
    int a = in.nextInt();
    int b = in.nextInt();
    return a - b + 1;
  }
}"#,
    ),
    (
        "ternary_call",
        Lang::JavaScript,
        r#"function f(x, k) { const d = compute(k); return x > 0 ? x : d; }
function g(x, k) { return x > 0 ? x : compute(k); }"#,
    ),
    (
        "early_return_call",
        Lang::Python,
        r#"def f(x, k, c):
    d = load(k)
    if c:
        return 0
    return d
def g(x, k, c):
    if c:
        return 0
    d = load(k)
    return d"#,
    ),
    (
        "and_call",
        Lang::Python,
        r#"def f(a, k):
    t = load(k)
    return a > 1 and t
def g(a, k):
    return a > 1 and load(k)"#,
    ),
    (
        "hoisted_call",
        Lang::Python,
        r#"def f(xs, k):
    t = load(k)
    s = 0
    for x in xs:
        s += t
    return s
def g(xs, k):
    s = 0
    for x in xs:
        s += load(k)
    return s"#,
    ),
    (
        "effect_between",
        Lang::Go,
        r#"package p
func F(q *Q) int { a := q.Next(); q.Skip(); b := q.Next(); return a*10 + b }
func G(q *Q) int { a := q.Next(); b := q.Next(); q.Skip(); return a*10 + b }"#,
    ),
    (
        "repeated_arg",
        Lang::JavaScript,
        r#"function f(log, x) { const t = read(x); log(t); log(t); }
function g(log, x) { log(read(x)); log(read(x)); }"#,
    ),
    (
        "helper_twice",
        Lang::Python,
        r#"def h(q):
    return q.pop()
def f(q):
    a = h(q)
    return a - a
def g(q):
    a = h(q)
    b = h(q)
    return a - b"#,
    ),
    (
        "two_helpers_order",
        Lang::Python,
        r#"def h(q):
    return q.pop()
def f(q):
    a = h(q)
    b = h(q)
    return a - b
def g(q):
    a = h(q)
    b = h(q)
    return b - a"#,
    ),
    (
        "null_check_twice",
        Lang::JavaScript,
        r#"function f(m, k) { const v = m.get(k); if (v != null) { return v; } return 0; }
function g(m, k) { if (m.get(k) != null) { return m.get(k); } return 0; }"#,
    ),
    (
        "loop_unused",
        Lang::Python,
        r#"def f(xs, k):
    s = 0
    for x in xs:
        t = load(x)
        s += k
    return s
def g(xs, k):
    s = 0
    for x in xs:
        s += k
    return s"#,
    ),
    (
        "else_only_call",
        Lang::Python,
        r#"def f(x, c):
    t = load(x)
    if c:
        r = t
    else:
        r = 0
    return r
def g(x, c):
    if c:
        r = load(x)
    else:
        r = 0
    return r"#,
    ),
];
