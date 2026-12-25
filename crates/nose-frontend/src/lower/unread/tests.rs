use super::*;
use nose_il::UnreadDigest;

fn unread(path: &str, lang: Lang, src: &str) -> UnreadDigest {
    let il = crate::lower_source(FileId(0), path, src.as_bytes(), lang, &Interner::new()).unwrap();
    assert!(
        il.unread.is_sorted_by_key(|piece| piece.start_byte),
        "{src}"
    );
    UnreadDigest::of(&il.unread, (0, src.len() as u32), &[], None)
}

/// Each pair says whether the exact channel may treat the two sources alike when it knows every
/// function they call.
fn check(path: &str, lang: Lang, pairs: &[(bool, &str, &str)]) {
    for (same, left, right) in pairs {
        let known = |src| UnreadDigest {
            assumed: 0,
            ..unread(path, lang, src)
        };
        let (a, b) = (known(left), known(right));
        assert_eq!(a == b, *same, "{left}\n{right}");
    }
}

#[test]
fn python_parameters_differ_by_how_they_are_filled() {
    check(
        "a.py",
        Lang::Python,
        &[
            (
                false,
                "def f(a, b=2):\n    return b\n",
                "def f(a, b=9):\n    return b\n",
            ),
            (
                false,
                "def f(a, b=2):\n    return b\n",
                "def f(a, b):\n    return b\n",
            ),
            (
                false,
                "def f(a, *b):\n    return b\n",
                "def f(a, b):\n    return b\n",
            ),
            (
                false,
                "def f(a, *, b):\n    return b\n",
                "def f(a, b):\n    return b\n",
            ),
            (
                false,
                "def f(*, a, b=1):\n    return b\n",
                "def f(*, a=1, b):\n    return b\n",
            ),
            (
                true,
                "def f(a, b=2):\n    return b\n",
                "def g(x, y=2):\n    return y\n",
            ),
            (
                true,
                "def f(a: int) -> str:\n    return a\n",
                "def f(a):\n    return a\n",
            ),
            (
                true,
                "def f(a):\n    'One.'\n    return a\n",
                "def f(a):\n    'Two.'\n    return a\n",
            ),
        ],
    );
}

#[test]
fn the_container_of_a_parameter_is_recorded_apart() {
    let java = |ty: &str| {
        let src = format!("import java.util.*; class A {{ int f({ty} a) {{ return g(a); }} }}");
        unread("A.java", Lang::Java, &src)
    };
    let (list, queue) = (java("List<Integer>"), java("Queue<Integer>"));
    assert_eq!(list.meaning, queue.meaning);
    assert_ne!(list.assumed, queue.assumed);
    assert_ne!(java("int[]").meaning, java("Integer[]").meaning);
    assert_ne!(java("byte[]").meaning, java("char[]").meaning);
}

#[test]
fn an_address_is_not_the_value_there() {
    let c = |body: &str| format!("long f(struct s *e, int *a, int n) {{ return {body}; }}");
    check(
        "a.c",
        Lang::C,
        &[
            (false, &c("e->d"), &c("&e->d")),
            // The IL has a node for the place.
            (true, &c("e->p"), &c("*e->p")),
            (false, &c("e->p"), &c("(*e).p")),
            (false, &c("a[n] + 2"), &c("&a[n] + 2")),
            (true, &c("n & 3"), &c("(n & 3)")),
            (true, &c("n * n"), &c("(n * n)")),
        ],
    );
    check(
        "a.js",
        Lang::JavaScript,
        &[(
            false,
            "function f(x) { return new A(x); }",
            "function f(x) { return A(x); }",
        )],
    );
    let go = |body: &str| format!("package p\nfunc f(e *S) any {{ return {body} }}");
    check(
        "a.go",
        Lang::Go,
        &[
            (false, &go("e.d"), &go("&e.d")),
            (true, &go("e.p"), &go("*e.p")),
        ],
    );
}

#[test]
fn types_count_where_the_language_uses_them() {
    check(
        "a.go",
        Lang::Go,
        &[
            (
                false,
                "package p\nfunc f(a, b int) int { return a }",
                "package p\nfunc f(a, b int8) int8 { return a }",
            ),
            (
                false,
                "package p\nfunc f(a T, b ...T) T { return a }",
                "package p\nfunc f(a T, b T) T { return a }",
            ),
            (
                false,
                "package p\nfunc f(a T) any { return P{a} }",
                "package p\nfunc f(a T) any { return Q{a} }",
            ),
            (
                true,
                "package p\nfunc f(a, b int) int { return a }",
                "package p\nfunc g(x int, y int) int { return x }",
            ),
        ],
    );
    check(
        "A.java",
        Lang::Java,
        &[
            (
                false,
                "class A { int f(int a) { return a; } }",
                "class A { int f(long a) { return a; } }",
            ),
            (
                false,
                "class A { int f(int a) { int b = a; return b; } }",
                "class A { int f(int a) { byte b = a; return b; } }",
            ),
            (
                false,
                "class A { int f(int a) { return a; } }",
                "class A { synchronized int f(int a) { return a; } }",
            ),
            (
                false,
                "class A { int f(int a) { return a; } }",
                "class A { @Cached int f(int a) { return a; } }",
            ),
            (
                true,
                "class A { int f(int a) { return a; } }",
                "class B { @Override public final int g(final int b) throws E { return b; } }",
            ),
        ],
    );
}

#[test]
fn types_count_in_c_rust_and_swift() {
    check(
        "a.c",
        Lang::C,
        &[
            (
                false,
                "int f(int a) { int n = 0; return n + a; }",
                "int f(int a) { static int n = 0; return n + a; }",
            ),
            (
                false,
                "int f(int a) { return a; }",
                "int f(int *a) { return a; }",
            ),
            (
                true,
                "int f(int a) { return a; }",
                "static inline int g(const int b) { return b; }",
            ),
        ],
    );
    check(
        "a.rs",
        Lang::Rust,
        &[
            (
                false,
                "fn f(a: i32) -> i32 { a }",
                "fn f(a: u8) -> u8 { a }",
            ),
            (false, "fn f(a: &T) { a.go() }", "fn f(a: T) { a.go() }"),
            (
                true,
                "fn f(a: i32) -> i32 { a }",
                "pub(crate) fn g(b: i32) -> i32 { b }",
            ),
        ],
    );
    check(
        "a.swift",
        Lang::Swift,
        &[
            (
                false,
                "func f(a: Int = 2) -> Int { return a }",
                "func f(a: Int = 9) -> Int { return a }",
            ),
            (
                false,
                "func f(a: Int) -> Int { return a }",
                "func f(a: Int8) -> Int8 { return a }",
            ),
            (
                true,
                "func f(a: Int) -> Int { return a }",
                "public func g(b: Int) -> Int { return b }",
            ),
        ],
    );
}

#[test]
fn a_dropped_handler_is_recorded_and_a_typescript_type_is_not() {
    check(
        "a.tsx",
        Lang::TypeScript,
        &[
            (
                false,
                "const F = (p) => <b onClick={() => p.save(1)}>Go</b>;",
                "const F = (p) => <b onClick={() => p.drop(2)}>Go</b>;",
            ),
            (
                true,
                "function f(a: number): T { return a; }",
                "function f(a) { return a; }",
            ),
        ],
    );
}

#[test]
fn a_recognized_idiom_has_read_its_names() {
    check(
        "a.js",
        Lang::JavaScript,
        &[
            (
                true,
                "function f(a) { return Object.hasOwn(a, 'k'); }",
                "function f(a) { return Object.prototype.hasOwnProperty.call(a, 'k'); }",
            ),
            (
                true,
                "function f(a) { return a !== null && typeof a === 'object'; }",
                "function f(a) { return typeof a === 'object' && a !== null; }",
            ),
        ],
    );
    check(
        "A.java",
        Lang::Java,
        &[(
            true,
            "import java.util.*; class A { void f() { List<T> a = new ArrayList<>(); } }",
            "import java.util.*; class A { void f() { List<T> a = new LinkedList<>(); } }",
        )],
    );
    check(
        "a.c",
        Lang::C,
        &[(
            true,
            "typedef unsigned int u32; u32 f(unsigned char *a) { return (u32)a[0]; }",
            "typedef unsigned int w; w f(unsigned char *a) { return (unsigned int)a[0]; }",
        )],
    );
}

#[test]
fn dropped_names_inside_code_are_recorded() {
    check(
        "a.py",
        Lang::Python,
        &[(
            false,
            "def f(a):\n    with open(a) as b:\n        return b\n",
            "def f(a):\n    with lock(a) as b:\n        return b\n",
        )],
    );
}

#[test]
fn a_local_type_counts_unless_the_compiler_infers_it_anyway() {
    let int = |body: &str| format!("class A {{ int f(int[] a) {{ {body} }} }}");
    let long = |body: &str| format!("class A {{ long f(long[] a) {{ {body} }} }}");
    let int_loop = "int s = 0; for (int x : a) s += x; return s;";
    check(
        "A.java",
        Lang::Java,
        &[
            (
                true,
                &int(int_loop),
                &int("var s = 0; for (int x : a) s += x; return s;"),
            ),
            (
                false,
                &int("int s = 0; return 1 + s;"),
                &int("var s = 0L; return 1 + s;"),
            ),
            (
                true,
                &int(int_loop),
                &int("int s = 0; for (var x : a) s += x; return s;"),
            ),
            (
                false,
                &int(int_loop),
                &int("int s = 0; for (long x : a) s += x; return s;"),
            ),
            (
                false,
                &int("int s = 0; for (int x : b) s += x; return s;"),
                &int("int s = 0; for (var x : b) s += x; return s;"),
            ),
            (
                false,
                &int(int_loop),
                &int("byte s = 0; for (int x : a) s += x; return s;"),
            ),
            (
                false,
                &int("int s = 0; return (int) (s * 0.5) * 2;"),
                &int("int s = 0; return (long) (s * 0.5) * 2;"),
            ),
            (
                false,
                &long("int s = 0; for (long x : a) s += x; return s;"),
                &long("var s = 0L; for (long x : a) s += x; return s;"),
            ),
            (
                false,
                &long("long x = 1; return x << 40;"),
                &long("int x = 1; return x << 40;"),
            ),
        ],
    );
    let swift = |ty: &str, body: &str| {
        format!("func f(_ g: [{ty}]) -> [{ty}] {{ return g.map {{ {body} }} }}")
    };
    check(
        "a.swift",
        Lang::Swift,
        &[
            (
                true,
                &swift("Int", "x in x + 1"),
                &swift("Int", "y in y + 1"),
            ),
            (
                true,
                &swift("Int", "(x: Int) in x + 1"),
                &swift("Int", "x in x + 1"),
            ),
            (
                false,
                &swift("Int", "(x: Double) in x / 2"),
                &swift("Int", "x in x / 2"),
            ),
            (
                false,
                &swift("Int", "(x: Double) in x / 2"),
                &swift("Int", "(x: Float) in x / 2"),
            ),
        ],
    );
}

#[test]
fn a_local_type_counts_where_the_variable_spans_its_declaration() {
    let c = |local: &str| format!("int f(int a) {{ {local} = a * 2; return c + 1; }}");
    for other in [
        "char c",
        "signed char c",
        "float c",
        "unsigned c",
        "long c",
        "struct s c",
        "static int c",
    ] {
        check("a.c", Lang::C, &[(false, &c("int c"), &c(other))]);
    }
    let each = |ty: &str| {
        format!("class A {{ long f(int[] a) {{ long s = 1; for ({ty} x : a) s += x * x; return s; }} }}")
    };
    for other in ["long", "float"] {
        check("A.java", Lang::Java, &[(false, &each("int"), &each(other))]);
    }
    check("a.c", Lang::C, &[(true, &c("int c"), &c("int c"))]);
}

#[test]
fn a_type_that_lowering_has_read_does_not_count() {
    let java = |ty: &str| {
        format!("import java.util.*; class A {{ static boolean f({ty} a, String b) {{ return a.contains(b); }} }}")
    };
    check(
        "A.java",
        Lang::Java,
        &[
            (true, &java("List<String>"), &java("Queue<String>")),
            (false, &java("List<String>"), &java("List<Object>")),
            (false, &java("List<String>"), &java("List<List<String>>")),
            (false, &java("List<String>"), &java("Set<String>")),
        ],
    );
    let rust = |ty: &str| {
        format!(
            "use std::collections::VecDeque;\nfn f(a: {ty}, b: &str) -> bool {{ a.contains(&b) }}"
        )
    };
    check(
        "a.rs",
        Lang::Rust,
        &[
            (true, &rust("&[&str]"), &rust("&VecDeque<&str>")),
            (false, &rust("&[&str]"), &rust("&[String]")),
            (false, &rust("&[&str]"), &rust("&[&[&str]]")),
            (
                true,
                "fn f(r: R, a: i32) -> i32 { a + r.x }",
                "fn f(r: R, a: i32) -> i32 { let R { x, .. } = r; a + x }",
            ),
        ],
    );
    check(
        "a.c",
        Lang::C,
        &[
            (
                true,
                "typedef unsigned char u8;\nint f(const u8 *a) { return a[0]; }",
                "typedef unsigned char u8;\nint f(const uint8_t *a) { return a[0]; }",
            ),
            (
                false,
                "int f(const int8_t *a) { return a[0]; }",
                "int f(const uint8_t *a) { return a[0]; }",
            ),
            (
                true,
                "int f(int n) { int s = 1; return s; }",
                "int f(int n) { return 1; }",
            ),
            (
                false,
                "double f(double n) { int s = 1; return s; }",
                "double f(double n) { return 1; }",
            ),
        ],
    );
}

#[test]
fn a_type_that_decides_what_is_called_counts() {
    let swift = |body: &str| format!("func f(_ g: [Int]) -> Int {{ {body} }}");
    check(
        "a.swift",
        Lang::Swift,
        &[
            (
                false,
                &swift("return decode { (x: Int) in x }"),
                &swift("return decode { x in x }"),
            ),
            (
                false,
                &swift("return g.map { (x: Int?) in x }"),
                &swift("return g.map { x in x }"),
            ),
            (
                false,
                &swift("let x: Int = decode(); return g(x)"),
                &swift("let x: String = decode(); return g(x)"),
            ),
            (
                true,
                &swift("var x: Int = 0; return x"),
                &swift("var x = 0; return x"),
            ),
            (
                false,
                &swift("var x: Int8 = 0; return x"),
                &swift("var x = 0; return x"),
            ),
        ],
    );
    let java = |body: &str| format!("class A {{ int f(char c) {{ {body} }} }}");
    check(
        "A.java",
        Lang::Java,
        &[
            (
                false,
                &java("int x = c; return g(x);"),
                &java("return g(c);"),
            ),
            (
                false,
                &java("boolean x = g(); return h(x);"),
                &java("String x = g(); return h(x);"),
            ),
            (
                true,
                &java("var x = g(); return h(x);"),
                &java("return h(g());"),
            ),
        ],
    );
}
/// The grammar does not know `__owned`, so the type ends up in a syntax error.
#[test]
fn text_that_the_grammar_rejects_counts() {
    let swift = |ty: &str| format!("func f(_ y: {ty}) -> Int {{ return y.count * 3 }}");
    check(
        "a.swift",
        Lang::Swift,
        &[
            (false, &swift("__owned String"), &swift("__owned Substring")),
            (false, &swift("sending String"), &swift("sending Substring")),
            (true, &swift("__owned String"), &swift("__owned String")),
        ],
    );
    // Flow types do nothing when the program runs.
    check(
        "a.js",
        Lang::JavaScript,
        &[(
            true,
            "function f(i) { var x:number; x = i; return x; }",
            "function f(i) { var x; x = i; return x; }",
        )],
    );
}

#[test]
fn new_counts_unless_the_class_is_built_in() {
    let js = |body: &str| format!("function f(x) {{ return {body}; }}");
    check(
        "a.js",
        Lang::JavaScript,
        &[
            (false, &js("new A(x)"), &js("A(x)")),
            (true, &js("new Map(x)"), &js("x")),
        ],
    );
}
