//! `break` and `continue` against updates that run before or after them.

use super::*;

pub(super) const ITERATION_EXITS: &[Pair] = &[
    (
        "py_break_order",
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
        s += x
        if x == t:
            break
    return s"#,
    ),
    (
        "py_break_count",
        Lang::Python,
        r#"def f(xs, t):
    n = 0
    for x in xs:
        if x == t:
            break
        n += 1
    return n
def g(xs, t):
    n = 0
    for x in xs:
        n += 1
        if x == t:
            break
    return n"#,
    ),
    (
        "py_continue_effect",
        Lang::Python,
        r#"def f(xs, log):
    s = 0
    for x in xs:
        if x < 0:
            log(x)
            continue
        s += x
    return s
def g(xs, log):
    s = 0
    for x in xs:
        if x < 0:
            log(x)
        s += x
    return s"#,
    ),
    (
        "split_nested_break",
        Lang::Python,
        r#"def f(xs, t, a):
    s = 0
    for x in xs:
        if a:
            if x == t:
                break
        s += x
    return s
def g(xs, t, a):
    s = 0
    for x in xs:
        s += x
        if a:
            if x == t:
                break
    return s"#,
    ),
    (
        "split_nested_break_effect",
        Lang::Python,
        r#"def f(xs, t, a, log):
    for x in xs:
        if a:
            if x == t:
                break
        log(x)
def g(xs, t, a, log):
    for x in xs:
        log(x)
        if a:
            if x == t:
                break"#,
    ),
    (
        "split_continue_update",
        Lang::JavaScript,
        r#"function f(xs, log) { let n = 0; for (const x of xs) { if (x < 0) { log(x); continue; } n += 1; } return n; }
function g(xs, log) { let n = 0; for (const x of xs) { n += 1; if (x < 0) { log(x); continue; } } return n; }"#,
    ),
    (
        "split_break_value",
        Lang::Go,
        r#"package p
func F(xs []int, t int) int { last := 0; for _, x := range xs { if x == t { last = -1; break }; last = x }; return last }
func G(xs []int, t int) int { last := 0; for _, x := range xs { if x == t { last = -1 }; last = x; if x == t { break } }; return last }"#,
    ),
    (
        "split_break_vs_continue",
        Lang::Java,
        r#"class T {
  static int f(int[] xs, int t) { int s = 0; for (int x : xs) { if (x == t) { log(x); break; } s += x; } return s; }
  static int g(int[] xs, int t) { int s = 0; for (int x : xs) { if (x == t) { log(x); continue; } s += x; } return s; }
}"#,
    ),
    (
        "split_while_continue",
        Lang::Python,
        r#"def f(a, n, log):
    i = 0
    s = 0
    while i < n:
        if a[i] < 0:
            log(i)
            i += 1
            continue
        s += a[i]
        i += 1
    return s
def g(a, n, log):
    i = 0
    s = 0
    while i < n:
        if a[i] < 0:
            log(i)
            i += 1
        s += a[i]
        i += 1
    return s"#,
    ),
    (
        "split_handler_continue",
        Lang::Python,
        r#"def f(xs, load):
    s = 0
    for x in xs:
        try:
            load(x)
        except KeyError:
            continue
        s += x
    return s
def g(xs, load):
    s = 0
    for x in xs:
        try:
            load(x)
        except KeyError:
            pass
        s += x
    return s"#,
    ),
    (
        "split_after_handler_continue",
        Lang::JavaScript,
        r#"function f(xs, load) {
  let s = 0;
  for (const x of xs) {
    try { load(x); } catch (e) { continue; }
    s += x;
  }
  return s;
}
function g(xs, load) {
  let s = 0;
  for (const x of xs) {
    try { load(x); } catch (e) { continue; }
    s += x * 2;
  }
  return s;
}"#,
    ),
];
