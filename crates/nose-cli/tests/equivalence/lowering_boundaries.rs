//! A construct that a frontend used to drop made two different functions equal. Each case names
//! one function, spellings that mean the same, and spellings that behave differently.

use super::*;

#[path = "lowering_boundaries/c.rs"]
mod c;
#[path = "lowering_boundaries/go.rs"]
mod go;
#[path = "lowering_boundaries/java.rs"]
mod java;
#[path = "lowering_boundaries/js_ts.rs"]
mod js_ts;
#[path = "lowering_boundaries/python.rs"]
mod python;
#[path = "lowering_boundaries/ruby.rs"]
mod ruby;
#[path = "lowering_boundaries/rust.rs"]
mod rust;
#[path = "lowering_boundaries/scopes.rs"]
mod scopes;
#[path = "lowering_boundaries/swift.rs"]
mod swift;

struct LoweringCase {
    construct: &'static str,
    source: &'static str,
    same: &'static [&'static str],
    different: &'static [&'static str],
}

/// Checks every case before failing, so that one run lists all broken constructs.
fn assert_lowering_cases(lang: Lang, cases: &[LoweringCase]) {
    let interner = Interner::new();
    let mut failures = Vec::new();
    for case in cases {
        let reference = value_fp(&interner, case.source, lang);
        for same in case.same {
            if value_fp(&interner, same, lang) != reference {
                failures.push(format!("{}: should be equal to\n{same}", case.construct));
            }
        }
        for different in case.different {
            if value_fp(&interner, different, lang) == reference {
                failures.push(format!("{}: must differ from\n{different}", case.construct));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// The tail of a `match` is a region of its own. With the lines of the whole statement, two
/// statements that differ only in their first arm were reported as equal.
#[test]
fn match_tails_are_located_at_their_own_arms() {
    let cases = [
        (
            Lang::Python,
            "match o:\n    case 1:\n        a()\n    case 2:\n        b()\n    case 3:\n        c()\n",
            [(1, 7), (4, 7), (6, 7)],
        ),
        (
            Lang::Ruby,
            "case o\nwhen 1\n  a.go\nwhen 2\n  b.go\nwhen 3\n  c.go\nend\n",
            [(1, 8), (4, 7), (6, 7)],
        ),
        (
            Lang::Rust,
            "fn f() { match o {\n  1 => a(),\n  2 => b(),\n  3 => c(),\n  _ => d(),\n} }\n",
            [(1, 6), (3, 5), (4, 5)],
        ),
        (
            Lang::Swift,
            "switch o {\ncase 1:\n  a()\ncase 2:\n  b()\ncase 3:\n  c()\ndefault:\n  d()\n}\n",
            [(1, 10), (4, 9), (6, 9)],
        ),
    ];
    let interner = Interner::new();
    for (lang, source, expected) in cases {
        let il = nose_frontend::lower_source(FileId(0), "t", source.as_bytes(), lang, &interner)
            .unwrap();
        let mut lines: Vec<_> = il
            .nodes
            .iter()
            .filter(|node| node.kind == nose_il::NodeKind::If)
            .map(|node| (node.span.start_line, node.span.end_line))
            .collect();
        lines.sort_unstable();
        assert_eq!(lines, expected, "{lang:?}");
    }
}

/// Copied code must lower alike wherever it stands, or its copies are no longer found.
#[test]
fn pattern_temporaries_do_not_depend_on_the_position() {
    let interner = Interner::new();
    for (lang, source) in [
        (
            Lang::Rust,
            "fn f(p: P) { let (a, b) = p.go(1); for (c, _) in a.all(b) { c.go(2); } }",
        ),
        (
            Lang::Swift,
            "func f(_ p: P) { let (a, b) = p.go(1); for (c, _) in a.all(b) { c.go(2) } }",
        ),
    ] {
        let payloads = |source: &str| -> Vec<_> {
            let il =
                nose_frontend::lower_source(FileId(0), "t", source.as_bytes(), lang, &interner);
            il.unwrap()
                .nodes
                .iter()
                .map(|node| (node.kind, node.payload))
                .collect()
        };
        assert_eq!(
            payloads(source),
            payloads(&format!("\n\n{source}")),
            "{lang:?}"
        );
    }
}

/// A nested function is a unit of its own, so a variable of the enclosing function outlives it.
#[test]
fn stores_of_a_nested_function_are_kept() {
    let cases = [
        (
            Lang::Python,
            "def o():\n    t = 0\n    def f(n):\n        nonlocal t\n        n.go(3)\n        STORE\n        n.stop(7)\n",
            ["t = n", "t = 1", "pass"],
        ),
        (
            Lang::Swift,
            "func o() {\n  var t = 0\n  func f(_ n: R) {\n    n.go(3)\n    STORE\n    n.stop(7)\n  }\n}\n",
            ["t = n", "t = 1", ""],
        ),
        (
            Lang::JavaScript,
            "function o() {\n  let t = 0;\n  function f(n) {\n    n.go(3);\n    STORE\n    n.stop(7);\n  }\n}\n",
            ["t = n;", "t = 1;", ""],
        ),
    ];
    let interner = Interner::new();
    for (lang, source, stores) in cases {
        let [stored, other, none] = stores
            .map(|store| value_fp_named(&interner, &source.replace("STORE", store), lang, "f"));
        assert_ne!(stored, other, "{lang:?}");
        assert_ne!(stored, none, "{lang:?}");
    }
}

/// `size` stands for `10` only as long as nothing in the file stores to it.
#[test]
fn a_variable_that_another_function_stores_to_is_no_constant() {
    let cases: [(Lang, &str, &[&str]); 4] = [
        (
            Lang::Java,
            "class A {\n private int size = 10;\n void set(int n) { STORE }\n int get(int k) { return size * k + size; }\n}",
            &["size = n;", "this.size = n;", "size += n;", "size++;", "if (n > 2) { int size = n; } size = n;"],
        ),
        (
            Lang::JavaScript,
            "let size = 10;\nfunction set(n) { STORE }\nfunction get(k) { return size * k + size; }",
            &["size = n;", "size += n;", "size++;", "[size] = n;", "({ size } = n);", "if (n) { let size = n; } size = n;"],
        ),
        (
            Lang::TypeScript,
            "let size = 10;\nfunction set(n: any) { STORE }\nfunction get(k: number) { return size * k + size; }",
            &["size = n;", "size!++;", "n.each((size: number) => size * 2); size = n;"],
        ),
        (
            Lang::C,
            "static int size = 10;\nvoid set(int n) { STORE }\nint get(int k) { return size * k + size; }",
            &[
                "size = n;",
                "size += n;",
                "--size;",
                "(size) = n;",
                "n = size = 3;",
                "{ int size = n; } size = n;",
                "size = n; int size = 3;",
                "extern int size; size = n;",
                "void (*done)(int size); size = n;",
                "fill(&size);",
                "int *place = &size; *place = n;",
                "return &size;",
            ],
        ),
    ];
    let interner = Interner::new();
    let mut failures = Vec::new();
    for (lang, source, stores) in cases {
        let get = |source: &str| value_fp_named(&interner, source, lang, "get");
        let constant = get(&source.replace("size * k + size", "10 * k + 10"));
        // The same name for a local variable changes nothing.
        let local = match lang {
            Lang::Java | Lang::C => "int size = n; size = 3;",
            _ => "let size = n; size = 3;",
        };
        for (store, is_constant) in [("", true), (local, true)]
            .into_iter()
            .chain(stores.iter().map(|&store| (store, false)))
        {
            if (get(&source.replace("STORE", store)) == constant) != is_constant {
                failures.push(format!(
                    "{lang:?} `{store}`: constant should be {is_constant}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Only what no other file can store to stands for its initial value.
#[test]
fn a_variable_that_another_file_can_store_to_is_no_constant() {
    let java = "class A {\n DECLARATION\n int get(int k) { return size * k + size; }\n}";
    let go = "package p\nDECLARATION\nfunc get(k int) int { return size * k + size }";
    let c = "DECLARATION\nint get(int k) { return size * k + size; }";
    let cases: [(Lang, &str, &[&str], &[&str]); 3] = [
        (
            Lang::Java,
            java,
            &[
                "private int size = 10;",
                "final int size = 10;",
                "public static final int size = 10;",
                "@Deprecated private static int size = 10;",
            ],
            &[
                "int size = 10;",
                "public int size = 10;",
                "protected static int size = 10;",
                "@Deprecated volatile int size = 10;",
            ],
        ),
        (
            Lang::Go,
            go,
            &["const size = 10", "const (\n other = 3\n size = 10\n)"],
            &[
                "var size = 10",
                "var other, size = 3, 10",
                "var (\n size int = 10\n)",
            ],
        ),
        (
            Lang::C,
            c,
            &[
                "static int size = 10;",
                "const int size = 10;",
                "static const int size = 10;",
            ],
            &[
                "int size = 10;",
                "unsigned size = 10;",
                "int other, size = 10;",
            ],
        ),
    ];
    let interner = Interner::new();
    let mut failures = Vec::new();
    for (lang, source, constant, shared) in cases {
        let get = |source: &str| value_fp_named(&interner, source, lang, "get");
        let ten = get(&source.replace("DECLARATION", "").replace("size", "10"));
        let constant = constant.iter().map(|it| (it, true));
        for (declaration, is_constant) in constant.chain(shared.iter().map(|it| (it, false))) {
            if (get(&source.replace("DECLARATION", declaration)) == ten) != is_constant {
                failures.push(format!(
                    "{lang:?} `{declaration}`: constant should be {is_constant}"
                ));
            }
        }
    }
    // The pointer is `const` in the second line only.
    let text = |declaration: &str| {
        let source =
            format!("{declaration}\nvoid f(struct r *r, int k) {{ r->text = s; r->k = k * 2; }}");
        value_fp_named(&interner, &source, Lang::C, "f")
    };
    let literal = {
        let source = "void f(struct r *r, int k) { r->text = \"a\"; r->k = k * 2; }";
        value_fp_named(&interner, source, Lang::C, "f")
    };
    assert_ne!(text("const char *s = \"a\";"), literal);
    assert_eq!(text("const char *const s = \"a\";"), literal);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
