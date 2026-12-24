//! Temporaries and spellings that change neither the order nor the number of calls and reads.

use super::*;

pub(super) const SAME_CALLS: &[Pair] = &[
    (
        "temp",
        Lang::Python,
        r#"def f(x):
    t = load(x)
    return t + 1
def g(y):
    return load(y) + 1"#,
    ),
    (
        "temp_effect",
        Lang::JavaScript,
        r#"function f(log, x) { const t = read(x); const u = wrap(t); log(u); return 1; }
function g(log, x) { log(wrap(read(x))); return 1; }"#,
    ),
    (
        "temp_cond",
        Lang::Python,
        r#"def f(x):
    t = load(x)
    if t:
        return 1
    return 2
def g(x):
    if load(x):
        return 1
    return 2"#,
    ),
    (
        "temp_in_branch",
        Lang::Python,
        r#"def f(x, c):
    if c:
        t = load(x)
        r = t + 1
    else:
        r = 0
    return r
def g(x, c):
    return load(x) + 1 if c else 0"#,
    ),
    (
        "comprehension",
        Lang::Python,
        r#"def f(xs):
    out = []
    for x in xs:
        t = load(x)
        out.append(t + 1)
    return out
def g(ys):
    return [load(y) + 1 for y in ys]"#,
    ),
    (
        "sum_temp",
        Lang::Python,
        r#"def f(xs):
    s = 0
    for x in xs:
        t = load(x)
        s += t
    return s
def g(ys):
    s = 0
    for y in ys:
        s += load(y)
    return s"#,
    ),
    (
        "guarded_sum_temp",
        Lang::Python,
        r#"def f(xs):
    s = 0
    for x in xs:
        if x > 3:
            t = load(x)
            s += t
    return s
def g(ys):
    s = 0
    for y in ys:
        if y > 3:
            s += load(y)
    return s"#,
    ),
    (
        "branches_same_call",
        Lang::Python,
        r#"def f(x, c):
    if c:
        return load(x) + 1
    return load(x) + 2
def g(x, c):
    if c:
        return load(x) + 1
    else:
        return load(x) + 2"#,
    ),
    (
        "ternary_branches",
        Lang::Python,
        r#"def f(x, c):
    if c:
        return load(x) + 1
    return load(x) + 2
def g(x, c):
    return load(x) + 1 if c else load(x) + 2"#,
    ),
    (
        "destructure",
        Lang::JavaScript,
        r#"function f(p) { const {a, b} = load(p); return a + b * 2; }
function g(p) { const t = load(p); const a = t.a; const b = t.b; return a + b * 2; }"#,
    ),
    (
        "iterate_temp",
        Lang::Python,
        r#"def f(x):
    ys = load(x)
    return [y + 1 for y in ys]
def g(x):
    out = []
    for y in load(x):
        out.append(y + 1)
    return out"#,
    ),
    (
        "hoisted_comprehension",
        Lang::Python,
        r#"def f(xs, k):
    t = load(k)
    out = []
    for x in xs:
        out.append(x + t)
    return out
def g(xs, k):
    t = load(k)
    return [x + t for x in xs]"#,
    ),
    (
        "two_calls",
        Lang::Python,
        r#"def f(x, y):
    a = load(x)
    b = save(y)
    return a - b
def g(x, y):
    return load(x) - save(y)"#,
    ),
    (
        "compound",
        Lang::JavaScript,
        r#"function f(q, m) { m[q.next()] += 1; }
function g(q, m) { m[q.next()] += 1; }"#,
    ),
    (
        "go_err",
        Lang::Go,
        r#"package p
func F(x int) (int, error) { v, err := load(x); if err != nil { return 0, err }; return v + 1, nil }
func G(y int) (int, error) {
	r, e := load(y)
	if e != nil {
		return 0, e
	}
	return r + 1, nil
}"#,
    ),
    (
        "rust_try",
        Lang::Rust,
        r#"fn f(x: &str) -> Result<i32, E> { let v = parse(x)?; Ok(v + 1) }
fn g(y: &str) -> Result<i32, E> { Ok(parse(y)? + 1) }"#,
    ),
    (
        "guard_ternary",
        Lang::JavaScript,
        r#"function f(x, c) { if (c) { return 0; } const t = load(x); return t + 1; }
function g(x, c) { return c ? 0 : load(x) + 1; }"#,
    ),
    (
        "null_check",
        Lang::JavaScript,
        r#"function f(m, k) { const v = m.get(k); if (v != null) { return v; } return 0; }
function g(m, k) { const w = m.get(k); return w != null ? w : 0; }"#,
    ),
    (
        "filter_call",
        Lang::Python,
        r#"def f(xs):
    out = []
    for x in xs:
        t = load(x)
        if t:
            out.append(x)
    return out
def g(ys):
    return [y for y in ys if load(y)]"#,
    ),
    (
        "field_temp",
        Lang::Java,
        r#"class T { int x;
  void f(int v) { int t = load(v); this.x = t; }
  void g(int v) { this.x = load(v); }
}"#,
    ),
    (
        "nested_temp",
        Lang::Python,
        r#"def f(x):
    a = load(x)
    b = wrap(a)
    c = close(b)
    return c
def g(x):
    return close(wrap(load(x)))"#,
    ),
    (
        "ruby_temp",
        Lang::Ruby,
        r#"def f(x)
  t = load(x)
  t + 1
end
def g(y)
  load(y) + 1
end"#,
    ),
    (
        "read_temp",
        Lang::Python,
        r#"def f(self):
    n = self.count
    return n + 1
def g(self):
    return self.count + 1"#,
    ),
    (
        "read_used_by_effect",
        Lang::Python,
        r#"def f(self, log):
    n = self.count
    log.write(n)
    return 1
def g(self, log):
    log.write(self.count)
    return 1"#,
    ),
    (
        "read_after_effect",
        Lang::Python,
        r#"def f(self, log):
    log.write(1)
    n = self.count
    return n + 1
def g(self, log):
    log.write(1)
    return self.count + 1"#,
    ),
    (
        "index_temp_sum",
        Lang::Python,
        r#"def f(xs):
    s = 0
    for i in range(len(xs)):
        x = xs[i]
        s += x
    return s
def g(xs):
    s = 0
    for x in xs:
        s += x
    return s"#,
    ),
    (
        "param_temp",
        Lang::Python,
        r#"def f(self, v, log):
    t = v + 1
    log.write(3)
    return t
def g(self, v, log):
    log.write(3)
    return v + 1"#,
    ),
    (
        "swap",
        Lang::Python,
        r#"def f(a, i, j):
    t = a[i]
    a[i] = a[j]
    a[j] = t
def g(xs, p, q):
    tmp = xs[p]
    xs[p] = xs[q]
    xs[q] = tmp"#,
    ),
    (
        "guard_leaves",
        Lang::Python,
        r#"def f(self, log):
    n = self.x
    if n > 3:
        log.write(1)
        return 1
    return n + 2
def g(self, log):
    if self.x > 3:
        log.write(1)
        return 1
    return self.x + 2"#,
    ),
    (
        "const_across_effect",
        Lang::JavaScript,
        r#"function f(v, log) { const t = v * 2 + 1; log(3); return t; }
function g(v, log) { log(3); return v * 2 + 1; }"#,
    ),
    (
        "unused_div_literal",
        Lang::Python,
        r#"def f(a, b):
    t = a / 2
    return a * 2 + b
def g(a, b):
    return a * 2 + b"#,
    ),
    (
        "builder_not_effect",
        Lang::Python,
        r#"def f(self, xs):
    n = self.k
    out = []
    for x in xs:
        out.append(x + n)
    return out
def g(self, xs):
    return [x + self.k for x in xs]"#,
    ),
    (
        "hoisted_len",
        Lang::JavaScript,
        r#"function f(xs, log) { const n = xs.length; for (let i = 0; i < n; i++) { log(xs[i]); } }
function g(xs, log) { for (let i = 0; i < xs.length; i++) { log(xs[i]); } }"#,
    ),
    (
        "closure_reads_unused",
        Lang::JavaScript,
        r#"function f(xs, i) { const x = xs[i]; return () => x + 1; }
function g(xs, i) { const y = xs[i]; return () => y + 1; }"#,
    ),
    (
        "unused_literal",
        Lang::Python,
        r#"def f(a, b):
    t = 3
    return a * 2 + b
def g(a, b):
    return a * 2 + b"#,
    ),
    (
        "unused_sum",
        Lang::JavaScript,
        r#"function f(a, b) { const t = a + b; return a * 2 + b; }
function g(a, b) { return a * 2 + b; }"#,
    ),
    (
        "used_index",
        Lang::Python,
        r#"def f(xs, i):
    x = xs[i]
    return x * 2
def g(xs, i):
    return xs[i] * 2"#,
    ),
    (
        "used_div",
        Lang::Python,
        r#"def f(a, b):
    t = a / b
    return t + 1
def g(a, b):
    return a / b + 1"#,
    ),
    (
        "uninit_same_name",
        Lang::Go,
        r#"package p
var first int
func F(n int) int { c := first * n; return c + n }
func G(m int) int { return first*m + m }"#,
    ),
    (
        "initialized_constants",
        Lang::Go,
        r#"package p
const first = 4
const second = 4
func F(n int) int { c := first * n; return c + n }
func G(n int) int { c := second * n; return c + n }"#,
    ),
    (
        "literal_constant",
        Lang::Python,
        r#"RATE = 4
def f(n):
    return RATE * n + 1
def g(n):
    return 4 * n + 1"#,
    ),
    (
        "none_constant",
        Lang::Python,
        r#"EMPTY = None
def f(n):
    return n is EMPTY
def g(n):
    return n is None"#,
    ),
    (
        "explicit_nil_swift",
        Lang::Swift,
        r#"let none: Int? = nil
func f(_ n: Int?) -> Bool { return n == none }
func g(_ n: Int?) -> Bool { return n == nil }"#,
    ),
];
