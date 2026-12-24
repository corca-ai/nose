//! Reads before and after a variable changes other than by an assignment statement.

use super::*;

pub(super) const APART: &[Pair] = &[
    (
        "inner loop reuses a loop variable",
        Lang::Python,
        "def f(xs, ys):\n    t = 0\n    for p in xs:\n        a = p.lo\n        for p in ys:\n            t += p.hi\n        t += a * 3\n    return t\ndef g(xs, ys):\n    t = 0\n    for p in xs:\n        for p in ys:\n            t += p.hi\n        t += p.lo * 3\n    return t",
    ),
    (
        "destructuring loop variable",
        Lang::Python,
        "def f(p, ys):\n    a = p + 1\n    for p, q in ys:\n        print(p, q)\n    return a * 3\ndef g(p, ys):\n    for p, q in ys:\n        print(p, q)\n    return (p + 1) * 3",
    ),
    (
        "for-of variable",
        Lang::JavaScript,
        "function f(p, ys) { const a = p + 1; for (p of ys) { log(p); } return a * 3; }
         function g(p, ys) { for (p of ys) { log(p); } return (p + 1) * 3; }",
    ),
    (
        "Go range variable",
        Lang::Go,
        "package p
         func f(p int, ys []int) int { a := p + 1; for _, p = range ys { log(p) }; return a * 3 }
         func g(p int, ys []int) int { for _, p = range ys { log(p) }; return (p + 1) * 3 }",
    ),
    (
        "Ruby for variable",
        Lang::Ruby,
        "def f(p, ys)\n  a = p + 1\n  for p in ys do puts(p) end\n  a * 3\nend\ndef g(p, ys)\n  for p in ys do puts(p) end\n  (p + 1) * 3\nend",
    ),
    (
        "loop variable after the loop",
        Lang::Python,
        "def f(xs, x):\n    for x in xs:\n        log(x)\n    return x\ndef g(xs, x):\n    for y in xs:\n        log(y)\n    return x",
    ),
    (
        "index after the loop",
        Lang::C,
        "int f(int *a, int n, int x) { int i; for (i = 0; i < n; i++) { if (a[i] == x) break; } return i; }
         int g(int *a, int n, int x) { int i; for (i = 0; i < n; i++) { if (a[i] == x) break; } return 0; }",
    ),
    (
        "tuple assignment",
        Lang::Python,
        "def f(p, q):\n    a = p + 1\n    p, q = q, p\n    return a * 3 + p\ndef g(p, q):\n    p, q = q, p\n    return (p + 1) * 3 + p",
    ),
    (
        "destructuring assignment",
        Lang::JavaScript,
        "function f(p, q) { const a = p + 1; [p, q] = [q, p]; return a * 3 + p; }
         function g(p, q) { [p, q] = [q, p]; return (p + 1) * 3 + p; }",
    ),
    (
        "tuple assignment in a loop",
        Lang::Python,
        "def f(a, b):\n    while b:\n        a, b = b, a % b\n    return a\ndef g(a, b):\n    r = a\n    while b:\n        a, b = b, a % b\n    return r",
    ),
    (
        "with target",
        Lang::Python,
        "def f(p, q):\n    a = p.lo\n    with open(q) as p:\n        print(p)\n    return a * 3\ndef g(p, q):\n    with open(q) as p:\n        print(p)\n    return p.lo * 3",
    ),
    (
        "except target",
        Lang::Python,
        "def f(p, q):\n    a = p + 1\n    try:\n        q()\n    except ValueError as p:\n        print(p)\n    return a * 3\ndef g(p, q):\n    try:\n        q()\n    except ValueError as p:\n        print(p)\n    return (p + 1) * 3",
    ),
    (
        "catch parameter",
        Lang::JavaScript,
        "function f(e) { try { run(); } catch (e) { return e; } return 0; }
         function g(e) { try { run(); } catch (x) { return e; } return 0; }",
    ),
    (
        "rescue target",
        Lang::Ruby,
        "def f(p, q)\n  a = p + 1\n  begin\n    q.call\n  rescue => p\n    puts(p)\n  end\n  a * 3\nend\ndef g(p, q)\n  begin\n    q.call\n  rescue => p\n    puts(p)\n  end\n  (p + 1) * 3\nend",
    ),
    (
        "outer and inner exception",
        Lang::JavaScript,
        "function f(a, b) { try { a(); } catch (e) { try { b(); } catch (x) { log(e); } } }
         function g(a, b) { try { a(); } catch (e) { try { b(); } catch (x) { log(x); } } }",
    ),
    (
        "Swift cast catch",
        Lang::Swift,
        "func f(_ q: Int) -> Int { do { try a() } catch let e as MyError { log(e) } catch { log(error) }; return q }
         func g(_ q: Int) -> Int { do { try a() } catch let e as MyError { log(q) } catch { log(error) }; return q }",
    ),
    (
        "name inside a match pattern",
        Lang::Python,
        "def f(p, q):\n    a = p + 1\n    match q:\n        case [p]:\n            print(p)\n    return a * 3\ndef g(p, q):\n    match q:\n        case [p]:\n            print(p)\n    return (p + 1) * 3",
    ),
    (
        "match capture",
        Lang::Python,
        "def f(p, q):\n    match q:\n        case p:\n            return p\ndef g(p, q):\n    match q:\n        case z:\n            return p",
    ),
    (
        "match as target",
        Lang::Python,
        "def f(x, p):\n    match x:\n        case int() as p:\n            return p\n    return 0\ndef g(x, p):\n    match x:\n        case int() as q:\n            return p\n    return 0",
    ),
    (
        "two with targets",
        Lang::Python,
        "def f(p, q):\n    with open(p) as a, open(q) as b:\n        return a.read()\ndef g(p, q):\n    with open(p) as a, open(q) as b:\n        return b.read()",
    ),
    (
        "walrus",
        Lang::Python,
        "def f(p, q):\n    a = p + 1\n    print((p := q))\n    return a * 3\ndef g(p, q):\n    print((p := q))\n    return (p + 1) * 3",
    ),
    (
        "postfix increment",
        Lang::JavaScript,
        "function f(p) { log(p++); return p; }
         function g(p) { const a = p; log(p++); return a; }",
    ),
    (
        "assignment in a condition",
        Lang::C,
        "int f(int c) { if ((c = next()) > 0) return c; return 0; }
         int g(int c) { int a = c; if ((c = next()) > 0) return a; return 0; }",
    ),
    (
        "assignment before && in the same condition",
        Lang::C,
        "int f(int c, int s) { if ((c = next()) != 0 && c != s) return 1; return 0; }
         int g(int c, int s) { int a = c; if ((c = next()) != 0 && a != s) return 1; return 0; }",
    ),
    (
        "assignment before && in a while condition",
        Lang::C,
        "int f(int c, int s) { int n = 0; while ((c = next()) != 0 && c != s) n++; return n; }
         int g(int c, int s) { int n = 0; int a = c; while ((c = next()) != 0 && a != s) n++; return n; }",
    ),
    (
        "increment in an earlier argument",
        Lang::C,
        "int f(int i, int *a) { return g2(i++, a[i]); }
         int g(int i, int *a) { int j = i; return g2(i++, a[j]); }",
    ),
    (
        "assignment in a ternary condition",
        Lang::JavaScript,
        "function f(p, q) { return (p = q()) ? p : 0; }
         function g(p, q) { const a = p; return (p = q()) ? a : 0; }",
    ),
    (
        "assignment that may be skipped",
        Lang::JavaScript,
        "function f(a, p, q) { a && (p = q); return p; }
         function g(a, p, q) { (p = q); return p; }",
    ),
    (
        "store index that the value increments",
        Lang::JavaScript,
        "function f(b, i) { b[i] = i++; return b; }
         function g(b, i) { i++; b[i] = i - 1; return b; }",
    ),
    (
        "variable that a closure adds to",
        Lang::JavaScript,
        "function f(ys) { let t = 0; each(ys, y => { t += y; }); return t; }
         function g(ys) { let t = 0; each(ys, y => { t += y; }); return 0; }",
    ),
    (
        "variable that a Go closure assigns",
        Lang::Go,
        "package p
         func f(q int) error { var err error; run(func() { err = do(q) }); return err }
         func g(q int) error { var err error; run(func() { err = do(q) }); return nil }",
    ),
    (
        "variable that a block adds to",
        Lang::Ruby,
        "def f(ys)\n  t = 0\n  walk(ys) { |y| t += y }\n  t\nend\ndef g(ys)\n  t = 0\n  walk(ys) { |y| t += y }\n  0\nend",
    ),
    (
        "closure called once and twice",
        Lang::Go,
        "package p
         func f(s S) (int, int) { n := 0; inc := func() { n++ }; inc(); a := n; inc(); return a, n }
         func g(s S) (int, int) { n := 0; inc := func() { n++ }; inc(); inc(); a := n; return a, n }",
    ),
    (
        "Swift inout argument",
        Lang::Swift,
        "func f(_ x: Int) -> Int { var p = x; bump(&p); return p }
         func g(_ x: Int) -> Int { var p = x; bump(&p); return x }",
    ),
    (
        "C reference argument",
        Lang::C,
        "int f(void) { int n = 0; scanf(\"%d\", &n); return n; }
         int g(void) { int n = 0; scanf(\"%d\", &n); return 0; }",
    ),
    (
        "two reference arguments",
        Lang::C,
        "int f(void) { int a = 0, b = 0; scanf(\"%d %d\", &a, &b); return a; }
         int g(void) { int a = 0, b = 0; scanf(\"%d %d\", &a, &b); return b; }",
    ),
    (
        "C reference argument under a cast",
        Lang::C,
        "int f(char *s) { int n = 0; memcpy((char *)&n, s, 4); return n; }
         int g(char *s) { int n = 0; memcpy((char *)&n, s, 4); return 0; }",
    ),
    (
        "read before a reference argument",
        Lang::C,
        "int f(int p) { int a = p + 1; bump(&p); return a * 3; }
         int g(int p) { bump(&p); return (p + 1) * 3; }",
    ),
    (
        "reference argument in a loop",
        Lang::C,
        "int f(int n) { int x = 0, s = 0; while (more()) { s += x; next(&x); } return s; }
         int g(int n) { int x = 0, s = 0; while (more()) { s += 0; next(&x); } return s; }",
    ),
    (
        "reference argument in a condition",
        Lang::C,
        "int f(int q) { int x = 0; if (!parse(q, &x)) return -1; return x; }
         int g(int q) { int x = 0; if (!parse(q, &x)) return -1; return 0; }",
    ),
    (
        "reference argument of a struct",
        Lang::C,
        "int f(int q) { struct s v; v.a = 1; init(&v); return v.a; }
         int g(int q) { struct s v; v.a = 1; init(&v); return 1; }",
    ),
    (
        "Go reference argument",
        Lang::Go,
        "package p
         func f(b []byte) (Config, error) { cfg := Config{}; err := json.Unmarshal(b, &cfg); return cfg, err }
         func g(b []byte) (Config, error) { cfg := Config{}; err := json.Unmarshal(b, &cfg); return Config{}, err }",
    ),
    (
        "reference argument in a closure",
        Lang::Go,
        "package p
         func f(b []byte) int { n := 0; run(func() { parse(b, &n) }); return n }
         func g(b []byte) int { n := 0; run(func() { parse(b, &n) }); return 0 }",
    ),
    (
        "Rust &mut argument",
        Lang::Rust,
        "fn f(r: R) -> i32 { let mut n = 0; r.read(&mut n); n }
         fn g(r: R) -> i32 { let mut n = 0; r.read(&mut n); 0 }",
    ),
    (
        "reference argument before another argument",
        Lang::C,
        "int f(int q) { int x = 0; return use(get(&x), x); }
         int g(int q) { int x = 0; return use(get(&x), 0); }",
    ),
];

pub(super) const EQUAL: &[Pair] = &[
    (
        "catch name",
        Lang::JavaScript,
        "function f(a) { try { run(); } catch (e) { return e; } return 0; }
         function g(a) { try { run(); } catch (err) { return err; } return 0; }",
    ),
    (
        "except name",
        Lang::Python,
        "def f(a):\n    try:\n        return run(a)\n    except ValueError as e:\n        log(e)\n        return None\ndef g(a):\n    try:\n        return run(a)\n    except ValueError as err:\n        log(err)\n        return None",
    ),
    (
        "Java catch name",
        Lang::Java,
        "class T { int f(Q q) { try { return q.run(); } catch (Exception e) { log(e); return 0; } }
         int g(Q q) { try { return q.run(); } catch (Exception ex) { log(ex); return 0; } } }",
    ),
    (
        "rescue name",
        Lang::Ruby,
        "def f(q)\n  q.run\nrescue ArgumentError => e\n  log(e)\nend\ndef g(q)\n  q.run\nrescue ArgumentError => err\n  log(err)\nend",
    ),
    (
        "implicit Swift error",
        Lang::Swift,
        "func f(_ q: Int) -> Int { do { try a() } catch { log(error) }; return q }
         func g(_ q: Int) -> Int { do { try a() } catch let x { log(x) }; return q }",
    ),
    (
        "match name",
        Lang::Python,
        "def f(x):\n    match x:\n        case int() as p:\n            return p + 1\n    return 0\ndef g(y):\n    match y:\n        case int() as q:\n            return q + 1\n    return 0",
    ),
    (
        "unused catch name",
        Lang::JavaScript,
        "function f(a) { try { a(); } catch (e) { return null; } return 1; }
         function g(a) { try { a(); } catch { return null; } return 1; }",
    ),
    (
        "empty catch",
        Lang::JavaScript,
        "function f(a) { try { a(); } catch (e) {} return 1; }
         function g(a) { try { a(); } catch {} return 1; }",
    ),
    (
        "tuple assignment names",
        Lang::Python,
        "def f(a, b):\n    while b:\n        a, b = b, a % b\n    return a\ndef g(x, y):\n    while y:\n        x, y = y, x % y\n    return x",
    ),
    (
        "index names",
        Lang::C,
        "int f(int *a, int n, int x) { int i; for (i = 0; i < n; i++) { if (a[i] == x) break; } return i; }
         int g(int *b, int m, int y) { int k; for (k = 0; k < m; k++) { if (b[k] == y) break; } return k; }",
    ),
    (
        "temporary over a call",
        Lang::JavaScript,
        "function f(a, b) { const t = a + b; log(a); return t * 2; }
         function g(a, b) { log(a); return (a + b) * 2; }",
    ),
    (
        "temporary over a loop",
        Lang::Python,
        "def f(p, ys):\n    a = p + 1\n    for y in ys:\n        print(y)\n    return a * 3\ndef g(p, ys):\n    for y in ys:\n        print(y)\n    return (p + 1) * 3",
    ),
    (
        "closure names",
        Lang::JavaScript,
        "function f(ys) { let t = 0; each(ys, y => { t += y; }); return t; }
         function g(zs) { let s = 0; each(zs, z => { s += z; }); return s; }",
    ),
    (
        "increment in a store",
        Lang::C,
        "int f(int *b, int i, int x) { b[i++] = x; return i; }
         int g(int *c, int j, int y) { c[j++] = y; return j; }",
    ),
    (
        "assignment in a guard",
        Lang::C,
        "int f(int c) { if ((c = next()) > 0) return c; return 0; }
         int g(int d) { if ((d = next()) > 0) { return d; } else { return 0; } }",
    ),
    (
        "assignment before && names",
        Lang::C,
        "int f(int c, int s, int t) { if ((c = next()) != 0 && c != s && c != t) return 1; return 0; }
         int g(int d, int u, int v) { if ((d = next()) != 0 && d != u && d != v) return 1; return 0; }",
    ),
    (
        "reference argument names",
        Lang::C,
        "int f(void) { int n = 0; scanf(\"%d\", &n); return n; }
         int g(void) { int k = 0; scanf(\"%d\", &k); return k; }",
    ),
    (
        "Go reference argument names",
        Lang::Go,
        "package p
         func f(b []byte) (Config, error) { cfg := Config{}; err := json.Unmarshal(b, &cfg); return cfg, err }
         func g(d []byte) (Config, error) { c := Config{}; e := json.Unmarshal(d, &c); return c, e }",
    ),
    (
        "shared Rust reference",
        Lang::Rust,
        "fn f(r: R, n: i32) -> i32 { let k = n + 1; r.read(&n); k * 2 }
         fn g(r: R, n: i32) -> i32 { r.read(&n); (n + 1) * 2 }",
    ),
];
