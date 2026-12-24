//! Reads on the other side of an effect, and unread values whose evaluation can fail.

use super::*;

pub(super) const STATE_READS: &[Pair] = &[
    (
        "r_attr_reset",
        Lang::Python,
        r#"def drain(self):
    total = self.pending
    self.pending = 0
    return total + 1
def drain_bad(self):
    self.pending = 0
    total = self.pending
    return total + 1"#,
    ),
    (
        "py_read_before_mutate",
        Lang::Python,
        r#"def f(xs):
    first = xs[0]
    xs.pop(0)
    return first
def g(xs):
    xs.pop(0)
    return xs[0]"#,
    ),
    (
        "py_len_before_append",
        Lang::Python,
        r#"def f(xs, v):
    n = len(xs)
    xs.append(v)
    return n
def g(xs, v):
    xs.append(v)
    return len(xs)"#,
    ),
    (
        "py_field_before_reset",
        Lang::Python,
        r#"class C:
    def f(self):
        n = self.count
        self.reset()
        return n
    def g(self):
        self.reset()
        return self.count"#,
    ),
    (
        "reads_swapped",
        Lang::Python,
        r#"def f(self):
    a = self.x
    self.bump()
    b = self.x
    return a - b
def g(self):
    b = self.x
    self.bump()
    a = self.x
    return a - b"#,
    ),
    (
        "read_twice_across",
        Lang::Python,
        r#"def f(self):
    a = self.x
    self.bump()
    return a - self.x
def g(self):
    self.bump()
    return self.x - self.x"#,
    ),
    (
        "java_read_before_clear",
        Lang::Java,
        r#"class T { int n;
  int f(T o) { int t = o.n; o.clear(); return t; }
  int g(T o) { o.clear(); return o.n; }
}"#,
    ),
    (
        "js_length_before_push",
        Lang::JavaScript,
        r#"function f(xs, v) { const n = xs.length; xs.push(v); return n; }
function g(xs, v) { xs.push(v); return xs.length; }"#,
    ),
    (
        "go_index_before_call",
        Lang::Go,
        r#"package p
func F(xs []int, h H) int { a := xs[0]; h.Clear(xs); return a }
func G(xs []int, h H) int { h.Clear(xs); return xs[0] }"#,
    ),
    (
        "already_present",
        Lang::Python,
        r#"def f(d, k):
    seen = k in d
    d.add(k)
    return seen
def g(d, k):
    d.add(k)
    return k in d"#,
    ),
    (
        "branch_bound_read",
        Lang::Python,
        r#"def f(self, c):
    if c:
        n = self.x
    else:
        n = self.y
    self.reset()
    return n
def g(self, c):
    self.reset()
    if c:
        n = self.x
    else:
        n = self.y
    return n"#,
    ),
    (
        "effect_in_one_branch",
        Lang::Python,
        r#"def f(self, c):
    n = self.x
    if c:
        self.reset()
    return n
def g(self, c):
    if c:
        self.reset()
    return self.x"#,
    ),
    (
        "read_epochs",
        Lang::Python,
        r#"def f(self):
    a = self.x
    self.bump()
    self.bump()
    return a
def g(self):
    self.bump()
    a = self.x
    self.bump()
    return a"#,
    ),
    (
        "index_store_between",
        Lang::Python,
        r#"def f(xs, i):
    t = xs[i]
    xs[i] = 0
    return t
def g(xs, i):
    xs[i] = 0
    return xs[i]"#,
    ),
    (
        "unused_in_branch",
        Lang::Python,
        r#"def f(xs, i, c):
    if c:
        x = xs[i]
    return 1 + i
def g(xs, i, c):
    return 1 + i"#,
    ),
    (
        "js_shift",
        Lang::JavaScript,
        r#"function f(q) { const n = q.length; q.shift(); return n > 0; }
function g(q) { q.shift(); return q.length > 0; }"#,
    ),
    (
        "py_unused_index",
        Lang::Python,
        r#"def f(xs, i, v):
    x = xs[i]
    return v * 2 + 1
def g(xs, i, v):
    return v * 2 + 1"#,
    ),
    (
        "py_div_unused",
        Lang::Python,
        r#"def f(a, b):
    t = a / b
    return a * 2 + b
def g(a, b):
    return a * 2 + b"#,
    ),
    (
        "unused_map_lookup",
        Lang::Python,
        r#"def f(d, k, v):
    _ = d[k]
    return v + 1
def g(d, k, v):
    return v + 1"#,
    ),
    (
        "unused_int_mod",
        Lang::Go,
        r#"package p
func F(a, b int) int { _ = a % b; return a * 2 }
func G(a, b int) int { return a * 2 }"#,
    ),
];
