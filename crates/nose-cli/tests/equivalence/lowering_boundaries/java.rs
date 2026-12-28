use super::*;

#[test]
fn java_switch_arms_keep_their_order_and_exits() {
    assert_lowering_cases(
        Lang::Java,
        &[
            LoweringCase {
                construct: "switch whose arms return",
                source: "class A { int f(int a, int b, int[] xs, Object o) { switch (a) { case 1: return b + 1; case 2: return b * 2; default: return b - 3; } } }",
                same: &[
                    "class B { int g(int c, int d, int[] ys, Object p) { if (c == 1) { return d + 1; } else if (c == 2) { return d * 2; } else { return d - 3; } } }",
                ],
                different: &[
                    "class A { int f(int a, int b, int[] xs, Object o) { switch (a) { case 1: return b + 1; case 3: return b * 2; default: return b - 3; } } }",
                ],
            },
            LoweringCase {
                construct: "grouped labels",
                source: "class A { int f(int a, int b, int[] xs, Object o) { switch (a) { case 1: case 2: return b + 1; default: return b * 7; } } }",
                same: &[
                    "class B { int g(int c, int d, int[] ys, Object p) { if (c == 1 || c == 2) { return d + 1; } return d * 7; } }",
                    "class B { int g(int c, int d, int[] ys, Object p) { switch (c) { case 1, 2 -> { return d + 1; } default -> { return d * 7; } } } }",
                ],
                different: &[
                    "class A { int f(int a, int b, int[] xs, Object o) { switch (a) { case 1: return b + 1; default: return b * 7; } } }",
                ],
            },
            LoweringCase {
                construct: "fallthrough",
                source: "class A { int f(int a, int b, int[] xs, Object o) { int r = 0; switch (a) { case 1: r = b + 1; break; default: r += b * 7; } return r * 5; } }",
                same: &[
                    "class B { int g(int c, int d, int[] ys, Object p) { int s = 0; if (c == 1) { s = d + 1; } else { s += d * 7; } return s * 5; } }",
                ],
                different: &[
                    "class A { int f(int a, int b, int[] xs, Object o) { int r = 0; switch (a) { case 1: r = b + 1; default: r += b * 7; } return r * 5; } }",
                ],
            },
            LoweringCase {
                construct: "break of a switch in a loop",
                source: "class A { int f(int a, int b, int[] xs, Object o) { int r = 0; for (int x : xs) { switch (x) { case 0: break; default: r += x * 2; } } return r; } }",
                same: &[
                    "class B { int g(int c, int d, int[] ys, Object p) { int s = 0; for (int y : ys) { if (y == 0) {} else { s += y * 2; } } return s; } }",
                ],
                different: &[
                    "class A { int f(int a, int b, int[] xs, Object o) { int r = 0; for (int x : xs) { if (x == 0) { break; } else { r += x * 2; } } return r; } }",
                ],
            },
            LoweringCase {
                construct: "yield",
                source: "class A { int f(int a, int b, int[] xs, Object o) { int r = switch (a) { case 1 -> { yield b * 2; } default -> b + 3; }; return r * 5; } }",
                same: &[
                    "class B { int g(int c, int d, int[] ys, Object p) { int s = switch (c) { case 1 -> d * 2; default -> d + 3; }; return s * 5; } }",
                ],
                different: &[
                    "class A { int f(int a, int b, int[] xs, Object o) { int r = switch (a) { case 1 -> { b = b + 1; yield b * 2; } default -> b + 3; }; return r * 5; } }",
                ],
            },
        ],
    );
}

#[test]
fn java_statements_keep_their_exceptional_paths() {
    assert_lowering_cases(
        Lang::Java,
        &[
            LoweringCase {
                construct: "do-while",
                source: "class A { int f(int a, int b, int[] xs, Object o) { do { a = a * 2 + b; } while (a < 100); return a; } }",
                same: &[
                    "class B { int g(int c, int d, int[] ys, Object p) { do { c = c * 2 + d; } while (c < 100); return c; } }",
                ],
                different: &[
                    "class A { int f(int a, int b, int[] xs, Object o) { while (a < 100) { a = a * 2 + b; } return a; } }",
                ],
            },
            LoweringCase {
                construct: "finally instead of catch",
                source: "class A { int f(R a, int b) { try { return a.run(b); } finally { a.close(b * 2); } } }",
                same: &[
                    "class B { int g(R c, int d) { try { return c.run(d); } finally { c.close(d * 2); } } }",
                ],
                different: &[
                    "class A { int f(R a, int b) { try { return a.run(b); } catch (Exception e) { a.close(b * 2); } } }",
                    "class A { int f(R a, int b) { try { return a.run(b); } catch (Exception e) { return 0; } finally { a.close(b * 2); } } }",
                ],
            },
            LoweringCase {
                construct: "catch type",
                source: "class A { int f(int a, int b, int[] xs, Object o) { try { return xs[a]; } catch (RuntimeException e) { return b * 3; } } }",
                same: &[
                    "class B { int g(int c, int d, int[] ys, Object p) { try { return ys[c]; } catch (RuntimeException x) { return d * 3; } } }",
                ],
                different: &[
                    "class A { int f(int a, int b, int[] xs, Object o) { try { return xs[a]; } catch (Error e) { return b * 3; } } }",
                ],
            },
            LoweringCase {
                construct: "try-with-resources",
                source: "class A { int f(int a, int b, int[] xs, Object o) { try (R r = o.open(a)) { return r.x * 3 + b; } } }",
                same: &[
                    "class B { int g(int c, int d, int[] ys, Object p) { try (R q = p.open(c)) { return q.x * 3 + d; } } }",
                ],
                different: &[
                    "class A { int f(int a, int b, int[] xs, Object o) { try (R r = o.open(b)) { return r.x * 3 + b; } } }",
                    "class A { int f(int a, int b, int[] xs, Object o) { R r = o.open(a); return r.x * 3 + b; } }",
                ],
            },
            LoweringCase {
                construct: "synchronized",
                source: "class A { int f(int a, int b, int[] xs, Object o) { synchronized (o) { a = a * 2 + b; } return a; } }",
                same: &[
                    "class B { int g(int c, int d, int[] ys, Object p) { synchronized (p) { c = c * 2 + d; } return c; } }",
                ],
                different: &[
                    "class A { int f(int a, int b, int[] xs, Object o) { a = a * 2 + b; return a; } }",
                    "class A { int f(int a, int b, int[] xs, Object o) { synchronized (xs) { a = a * 2 + b; } return a; } }",
                ],
            },
            LoweringCase {
                construct: "for with several updates",
                source: "class A { int f(int a, int b, int[] xs, Object o) { int r = 0; for (int i = 0, j = a; i < j; i++, j--) { r += xs[i] * xs[j]; } return r; } }",
                same: &[
                    "class B { int g(int c, int d, int[] ys, Object p) { int s = 0; for (int i = 0, j = c; i < j; i++, --j) { s += ys[i] * ys[j]; } return s; } }",
                ],
                different: &[
                    "class A { int f(int a, int b, int[] xs, Object o) { int r = 0; for (int i = 0, j = b; i < j; i++, j--) { r += xs[i] * xs[j]; } return r; } }",
                ],
            },
        ],
    );
}

#[test]
fn java_expressions_keep_their_types_and_operands() {
    assert_lowering_cases(
        Lang::Java,
        &[
            LoweringCase {
                construct: "comment before an operand",
                source: "class A { int f(int a, int b, int[] xs, Object o) { return (/* total */ a + b) * 3; } }",
                same: &[
                    "class B { int g(int c, int d, int[] ys, Object p) { return (c + d) * 3; } }",
                ],
                different: &[
                    "class A { int f(int a, int b, int[] xs, Object o) { return (/* total */ a - b) * 3; } }",
                ],
            },
            LoweringCase {
                construct: "cast",
                source: "class A { int f(int a, int b, int[] xs, Object o) { return (byte) (a * b + 1); } }",
                same: &[
                    "class B { int g(int c, int d, int[] ys, Object p) { return (byte) (c * d + 1); } }",
                ],
                different: &[
                    "class A { int f(int a, int b, int[] xs, Object o) { return (short) (a * b + 1); } }",
                    "class A { int f(int a, int b, int[] xs, Object o) { return a * b + 1; } }",
                ],
            },
            LoweringCase {
                construct: "instanceof",
                source: "class A { int f(int a, int b, int[] xs, Object o) { return o instanceof Foo ? a * 3 : b; } }",
                same: &[
                    "class B { int g(int c, int d, int[] ys, Object p) { return p instanceof Foo ? c * 3 : d; } }",
                ],
                different: &[
                    "class A { int f(int a, int b, int[] xs, Object o) { return o instanceof Bar ? a * 3 : b; } }",
                ],
            },
            LoweringCase {
                construct: "constructed class",
                source: "import a.Foo; class A { Object f(int a, int b) { return new Foo(a, b * 3); } }",
                same: &[
                    "import a.Foo; class B { Object g(int c, int d) { return new Foo(c, d * 3); } }",
                    "import a.Foo; class B { Object g(int c, int d) { return new Foo<>(c, d * 3); } }",
                ],
                different: &[
                    "import b.Foo; class A { Object f(int a, int b) { return new Foo(a, b * 3); } }",
                    "import a.Bar; class A { Object f(int a, int b) { return new Bar(a, b * 3); } }",
                    "import static a.Foo; class A { Object f(int a, int b) { return Foo(a, b * 3); } }",
                ],
            },
            LoweringCase {
                construct: "constructor delegation",
                source: "import a.Foo; class A extends Foo { A(int a, int b) { super(a, b * 3); } }",
                same: &["import a.Foo; class B extends Foo { B(int c, int d) { super(c, d * 3); } }"],
                different: &[
                    "import a.Bar; class A extends Bar { A(int a, int b) { super(a, b * 3); } }",
                    "import a.Foo; class A extends Foo { A(int a, int b) { this(a, b * 3); } }",
                    "import a.Foo; class A extends Foo { A(int a, int b) { new Foo(a, b * 3); } }",
                ],
            },
            LoweringCase {
                construct: "overload of a constructor",
                source: "import a.Foo; class A { Object f(Foo[] a, int b) { return new Foo(a, b * 3); } }",
                same: &[
                    "import a.Foo; class B { Object g(Foo c[], int d) { return new Foo<>(c, d * 3); } }",
                    "import a.Foo; class B { Object g(final Foo[] c, int d) { return new Foo(c, d * 3); } }",
                ],
                different: &[
                    "import a.Foo; class A { Object f(Foo a, int b) { return new Foo(a, b * 3); } }",
                    "import a.Foo; class A { Object a; Object f(int b, String a) { return new Foo(a, b * 3); } }",
                ],
            },
            LoweringCase {
                construct: "overload of a delegated constructor",
                source: "import a.Foo; class A extends Foo { A(String a) { super(a); } }",
                same: &["import a.Foo; class B extends Foo { B(String c) { super(c); } }"],
                different: &[
                    "import a.Foo; class A extends Foo { A(Throwable a) { super(a); } }",
                    "import a.Foo; class A extends Foo { String a; A(Throwable a) { super(a); } }",
                ],
            },
            LoweringCase {
                construct: "value of a postfix update",
                source: "class A { int f(int a, int b, int[] xs, Object o) { return xs[a++] * 3 + b; } }",
                same: &[
                    "class B { int g(int c, int d, int[] ys, Object p) { return ys[c++] * 3 + d; } }",
                ],
                different: &[
                    "class A { int f(int a, int b, int[] xs, Object o) { return xs[++a] * 3 + b; } }",
                ],
            },
            LoweringCase {
                construct: "octal literal",
                source: "class A { int f(int a, int b, int[] xs, Object o) { return a * 010 + b; } }",
                same: &[
                    "class B { int g(int c, int d, int[] ys, Object p) { return c * 8 + d; } }",
                ],
                different: &[
                    "class A { int f(int a, int b, int[] xs, Object o) { return a * 10 + b; } }",
                ],
            },
        ],
    );
}

#[test]
fn java_number_suffixes() {
    assert_lowering_cases(
        Lang::Java,
        &[
            LoweringCase {
                construct: "`long` operand",
                source: "class A { long f(int a, int b) { return (1L << a) - b * 1000L; } }",
                same: &["class A { long g(int c, int d) { return (1l << c) - d * 1000L; } }"],
                different: &[
                    "class A { long f(int a, int b) { return (1 << a) - b * 1000L; } }",
                    "class A { long f(int a, int b) { return (1L << a) - b * 1000; } }",
                ],
            },
            LoweringCase {
                construct: "`long` argument",
                source: "class A { void f(List<Integer> a) { a.remove(1L); a.clear(); } }",
                same: &["class A { void g(List<Integer> b) { b.remove(1L); b.clear(); } }"],
                different: &["class A { void f(List<Integer> a) { a.remove(1); a.clear(); } }"],
            },
            LoweringCase {
                construct: "`long` value converted anyway",
                source: "class A { long f(long a, int b) { long n = 0L; if (a > -1L) { n += 5L; } return n << 2L; } }",
                same: &["class A { long f(long a, int b) { long n = 0; if (a > -1) { n += 5; } return n << 2; } }"],
                different: &["class A { long f(long a, int b) { long n = 0; if (a > -1) { n += 6; } return n << 2; } }"],
            },
            LoweringCase {
                construct: "returned object",
                source: "class A { Object f(int a) { if (a > 3) { return 1L; } return null; } }",
                same: &["class A { Object g(int b) { if (b > 3) { return 1L; } return null; } }"],
                different: &["class A { Object f(int a) { if (a > 3) { return 1; } return null; } }"],
            },
            LoweringCase {
                construct: "`float` operand",
                source: "class A { double f(double a, double b) { return a * 0.1f + b; } }",
                same: &["class A { double g(double c, double d) { return c * 0.1F + d; } }"],
                different: &["class A { double f(double a, double b) { return a * 0.1 + b; } }"],
            },
            LoweringCase {
                construct: "`double` operand",
                source: "class A { double f(double a, double b) { return a * 0.1d + b; } }",
                same: &["class A { double g(double c, double d) { return c * 0.1 + d; } }"],
                different: &["class A { double f(double a, double b) { return a * 0.1f + b; } }"],
            },
            LoweringCase {
                construct: "comparison with a `float`",
                source: "class A { boolean f(float a, int b) { return a > 0.5f && b > 2; } }",
                same: &["class A { boolean g(float c, int d) { return c > 0.5 && d > 2; } }"],
                different: &["class A { boolean f(float a, int b) { return a > 0.6 && b > 2; } }"],
            },
        ],
    );
}

/// `closed = true` is a store to `this.closed` unless the method declares `closed`.
#[test]
fn java_stores_to_undeclared_names_are_kept() {
    let method = |body: &str| format!("class A {{ boolean closed, open; int size; {body} }}");
    let store = method("void f(Res a) { a.go(3); closed = true; a.stop(7); }");
    let read = method("int f(int size) { this.size = size; return size * 2; }");
    let lambda = method("Object f(Res a) { return a.map(x -> { size = x; return x; }); }");
    let shadow = method("void f(int n) { { int size = n; g(size); } size = 4; }");
    let inherited = "class A extends B { void f(Res a) { a.go(3); base = 1; a.stop(7); } }";
    let cases = [
        (
            &*store,
            vec![
                method("void f(Res b) { b.go(3); this.closed = true; b.stop(7); }"),
                method("void f(Res b) { b.go(3); closed = true; b.stop(7); }"),
            ],
            vec![
                method("void f(Res a) { a.go(3); a.stop(7); }"),
                method("void f(Res a) { a.go(3); open = true; a.stop(7); }"),
                method("void f(Res a) { a.go(3); boolean closed = true; a.stop(7); }"),
            ],
        ),
        (
            &*read,
            vec![method("int f(int n) { size = n; return n * 2; }")],
            vec![method("int f(int size) { size = size; return size * 2; }")],
        ),
        (
            &*lambda,
            vec![method(
                "Object f(Res b) { return b.map(y -> { size = y; return y; }); }",
            )],
            vec![method(
                "Object f(Res a) { return a.map(size -> { size = size; return size; }); }",
            )],
        ),
        (
            &*shadow,
            vec![method("void f(int n) { { int k = n; g(k); } size = 4; }")],
            vec![method("void f(int n) { { int size = n; g(size); } }")],
        ),
        (
            inherited,
            vec![inherited.replace("a.", "b.").replace("Res a", "Res b")],
            vec![
                inherited.replace("base", "other"),
                inherited.replace("base = 1;", ""),
            ],
        ),
    ];
    let interner = Interner::new();
    let print = |source: &str| value_fp_named(&interner, source, Lang::Java, "f");
    for (source, same, different) in cases {
        for other in &same {
            assert_eq!(print(source), print(other), "{source}\n{other}");
        }
        for other in &different {
            assert_ne!(print(source), print(other), "{source}\n{other}");
        }
    }
}
