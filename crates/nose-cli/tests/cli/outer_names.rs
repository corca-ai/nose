//! Exact claims about functions that use names from outside: only within one scope.
use super::*;

/// Whether `aa` and `bb` are reported as exact copies of each other.
pub(super) fn claimed(tag: &str, files: &[(&str, &str)]) -> bool {
    let project = TempProject::new(tag);
    for (name, source) in files {
        project.write(name, source);
    }
    let small = ["--min-size", "1", "--min-lines", "1"];
    let report = project.query_json("semantic", &small);
    let found = query_families(&report).iter().any(|family| {
        let locations = family["locations"].as_array().unwrap();
        let named = |l: &serde_json::Value| l["name"] == "aa" || l["name"] == "bb";
        family["witness"] == "exact" && locations.iter().all(named)
    });
    found
}

pub(super) fn check(tag: &str, file: &str, cases: &[(bool, String)]) {
    for (index, (exact, source)) in cases.iter().enumerate() {
        let found = claimed(&format!("{tag}_{index}"), &[(file, source)]);
        assert_eq!(found, *exact, "{source}");
    }
}

#[test]
fn neighbours_that_use_the_same_names_are_exact() {
    let python = |a: &str, b: &str| format!("def aa(x):\n    {a}\n\ndef bb(x):\n    {b}\n");
    check(
        "outer_python",
        "a.py",
        &[
            (true, python("return foo(x) + x * 5", "y = foo(x)\n    return y + x * 5")),
            (true, python("return x * G + 1", "return 1 + x * G")),
            (false, python("return foo(x) * 3 + 1", "return goo(x) * 3 + 1")),
            (false, python("return foo(x) - goo(x)", "return goo(x) - foo(x)")),
            (
                false,
                python("return foo(goo(x), hoo(x))", "b = hoo(x)\n    a = goo(x)\n    return foo(a, b)"),
            ),
            (false, "@cache\ndef aa(x):\n    return foo(x) * 3 + 1\n\ndef bb(x):\n    return foo(x) * 3 + 1\n".into()),
        ],
    );
    check(
        "outer_c",
        "a.c",
        &[
            (true, "int aa(int x) { return foo(x) * 3 + 1; }\nint bb(int y) { return foo(y) * 3 + 1; }\n".into()),
            (false, "int aa(int x) { return foo(x) * 3 + 1; }\nint bb(char x) { return foo(x) * 3 + 1; }\n".into()),
        ],
    );
}

/// The fingerprint does not say when a value was read.
#[test]
fn a_read_that_a_call_or_a_write_can_change_is_not_exact() {
    let swapped = |first: &str, second: &str, result: &str| {
        let body = |a: &str, b: &str| format!("    {a}\n    {b}\n    return {result}\n");
        (
            false,
            format!(
                "def aa(x):\n{}\ndef bb(x):\n{}",
                body(first, second),
                body(second, first)
            ),
        )
    };
    check(
        "outer_order",
        "a.py",
        &[
            swapped("y = G + x", "foo(x)", "y * 2"),
            swapped("y = len(G)", "G.append(x)", "y * 2 + 1"),
            swapped("y = G * 2", "T[x] = 1", "y + 1"),
            swapped("y = x.v", "z = foo(x)", "y - z"),
            swapped("y = x.a()", "z = x.b()", "foo(y, z)"),
            (
                false,
                "def aa(x):\n    n = x.v\n    for i in x:\n        foo(i, n)\n\ndef bb(x):\n    for i in x:\n        foo(i, x.v)\n".into(),
            ),
        ],
    );
}

#[test]
fn names_of_different_scopes_are_not_compared() {
    let python = "    return foo(x) * 3 + 1\n";
    let (a, b) = (
        format!("def aa(x):\n{python}"),
        format!("def bb(x):\n{python}"),
    );
    assert!(!claimed("outer_files", &[("a.py", &a), ("b.py", &b)]));
    let nested = |second: &str| {
        let body = "        return foo(x) * 3 + 1\n";
        format!("def m1(foo):\n    def aa(x):\n{body}{second}    def bb(x):\n{body}    return bb\n")
    };
    check(
        "outer_scopes",
        "a.py",
        &[
            (true, nested("")),
            (false, nested("    return aa\ndef m2(foo):\n")),
        ],
    );
    let class = |between: &str| {
        format!("class A {{\n int aa(int x) {{ return foo(x) * 3 + 1; }}{between}\n int bb(int x) {{ return foo(x) * 3 + 1; }}\n}}\n")
    };
    check(
        "outer_classes",
        "A.java",
        &[(true, class("")), (false, class(" }\nclass B {"))],
    );
}

/// `foo(xs)` can be another method for another type.
#[test]
fn an_argument_type_can_select_the_callee() {
    let java = |a: &str, b: &str| {
        format!("import java.util.*;\nclass A {{\n int aa({a} x) {{ return foo(x) * 3 + 1; }}\n int bb({b} x) {{ return foo(x) * 3 + 1; }}\n}}\n")
    };
    check(
        "outer_overloads",
        "A.java",
        &[
            (true, java("byte[]", "byte[]")),
            (false, java("byte[]", "char[]")),
            (false, java("int[]", "List<Integer>")),
            (false, java("List<String>", "Queue<String>")),
        ],
    );
}

#[test]
fn a_name_that_depends_on_its_place_is_not_exact() {
    let c = |callee: &str, before: &str, between: &str| {
        let body = format!("(int x) {{ return {callee} * 3 + 1; }}\n");
        (false, format!("{before}int aa{body}{between}int bb{body}"))
    };
    check(
        "outer_place_c",
        "a.c",
        &[
            c("foo(__func__, x)", "", ""),
            c(
                "FOO(x)",
                "#define FOO(x) (x)\n",
                "#undef FOO\n#define FOO(x) (-x)\n",
            ),
        ],
    );
    let ruby = |first: &str, call: &str| {
        let body = format!("(x)\n    {call} * 3 + 1\n  end\n");
        format!("class A\n  def {first}{body}  def bb{body}end\n")
    };
    check(
        "outer_place_ruby",
        "a.rb",
        &[
            (true, ruby("aa", "foo(x)")),
            (false, ruby("self.aa", "foo(x)")),
            (false, ruby("aa", "foo(super(x))")),
            (false, ruby("aa", "foo(__method__)")),
        ],
    );
    let swift = |word: &str, call: &str| {
        let body = format!("(_ x: Int) -> Int {{ return {call} * 3 + 1 }}\n");
        format!("struct A {{\n {word}func aa{body} func bb{body}}}\n")
    };
    check(
        "outer_place_swift",
        "a.swift",
        &[
            (true, swift("", "foo(x)")),
            (false, swift("static ", "foo(x)")),
            (false, swift("", "foo(#function, x)")),
        ],
    );
    let rust = |callee: &str, before: &str, between: &str| {
        let body = format!("(x: u32) -> u32 {{ {callee} * 3 + x }}\n");
        format!("{before}fn aa{body}{between}fn bb{body}")
    };
    let first = "macro_rules! m { ($x:expr) => { $x } }\n";
    let second = "macro_rules! m { ($x:expr) => { 0 } }\n";
    check(
        "outer_place_rust",
        "a.rs",
        &[
            (true, rust("foo(x)", "", "")),
            (false, rust("foo(line!())", "", "")),
            (false, rust("foo(m!(x))", first, second)),
        ],
    );
    let script = "const aa = (x) => { return this.foo(x) * 3 + 1; };\nfunction bb(x) { return this.foo(x) * 3 + 1; }\n";
    check("outer_place_js", "a.js", &[(false, script.into())]);
}

/// Lowering drops these because it knows what they mean. An unknown callee can still see them.
#[test]
fn an_unknown_callee_sees_what_lowering_took_for_granted() {
    let pair = |head: &str, a: &str, b: &str, end: &str| {
        format!(
            "{}{a}{end}{}{b}{end}",
            head.replace('@', "aa"),
            head.replace('@', "bb")
        )
    };
    let cases = [
        (
            "A.java",
            "Object @(int x) {\n return ",
            "foo(new T<List<A>>() {})",
            "foo(new T<List<B>>() {})",
            ";\n}\n",
        ),
        (
            "A.java",
            "Object @(int x) {\n return ",
            "foo(new T() { int g() { return 1; } })",
            "foo(new T() { int h() { return 1; } })",
            ";\n}\n",
        ),
        (
            "a.js",
            "function @(x) {\n return ",
            "foo({ g() { return 1; } })",
            "foo({ h() { return 1; } })",
            ";\n}\n",
        ),
        (
            "a.js",
            "function @(x) {\n return ",
            "foo(new A(x))",
            "foo(A(x))",
            ";\n}\n",
        ),
        (
            "a.swift",
            "func @(_ x: Int) -> Int {\n return ",
            "foo(Box<Int>()) + x",
            "foo(Box<String>()) + x",
            "\n}\n",
        ),
        (
            "a.rs",
            "fn @(x: i32) -> i32 {\n ",
            "foo(&mut v(x)) + x",
            "foo(&v(x)) + x",
            "\n}\n",
        ),
        (
            "a.c",
            "int @(struct s *x) {\n return ",
            "foo(x->a) + x->n",
            "foo(&x->a) + x->n",
            ";\n}\n",
        ),
    ];
    for (index, (file, head, a, b, end)) in cases.into_iter().enumerate() {
        let wrap = |code: String| match file {
            "A.java" => format!("class A {{\n{code}}}\n"),
            _ => code,
        };
        let tag = format!("outer_assumed_{index}");
        assert!(
            claimed(&tag, &[(file, &wrap(pair(head, a, a, end)))]),
            "{a}"
        );
        assert!(
            !claimed(&tag, &[(file, &wrap(pair(head, a, b, end)))]),
            "{a} {b}"
        );
    }
}

/// A second run reads the units from the cache, where the paths can have changed.
#[test]
fn the_cache_keeps_the_scope() {
    let project = TempProject::new("outer_cache");
    let source = "def aa(x):\n    return foo(x) * 3 + 1\n";
    project.write("a.py", source);
    project.write("b.py", source);
    for _ in 0..2 {
        let report = project.query_json("semantic", &["--min-size", "1", "--min-lines", "1"]);
        let exact = query_families(&report)
            .iter()
            .any(|family| family["locations"][0]["name"] == "aa");
        assert!(!exact, "{report}");
    }
}
