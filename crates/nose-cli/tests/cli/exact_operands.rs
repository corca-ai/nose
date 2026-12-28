//! Exact claims about chained calls, `x?`, literals with escapes, `sizeof` and imported names.
use super::outer_names::claimed;

/// Whether the two functions, each alone in a file, are exact.
fn equal(tag: &str, extension: &str, aa: &str, bb: &str) -> bool {
    let (first, second) = (format!("a.{extension}"), format!("b.{extension}"));
    claimed(tag, &[(&first, aa), (&second, bb)])
}

fn check(tag: &str, extension: &str, cases: &[(bool, &str, &str)]) {
    for (index, (exact, aa, bb)) in cases.iter().enumerate() {
        let found = equal(&format!("{tag}_{index}"), extension, aa, bb);
        assert_eq!(found, *exact, "{aa}\n{bb}");
    }
}

#[test]
fn the_receiver_of_a_call_can_be_any_known_value() {
    let one = "def aa(a, b):\n    return a.x(1).y(b) + 2\n";
    check(
        "chained_calls",
        "py",
        &[
            (
                true,
                one,
                "def bb(p, q):\n    r = p.x(1)\n    return r.y(q) + 2\n",
            ),
            (false, one, "def bb(a, b):\n    return a.x(1).z(b) + 2\n"),
            (false, one, "def bb(a, b):\n    return a.y(b).x(1) + 2\n"),
            (
                true,
                "def aa(a, i):\n    return a[i].y(1) + a[i](i)\n",
                "def bb(p, k):\n    return p[k].y(1) + p[k](k)\n",
            ),
            (
                false,
                "def aa(a, b, i):\n    r = a[i](i)\n    a[i] = b\n    return r\n",
                "def bb(a, b, i):\n    a[i] = b\n    return a[i](i)\n",
            ),
            (
                false,
                "def aa(a, b):\n    r = a.x().y()\n    b.k()\n    return r\n",
                "def bb(a, b):\n    b.k()\n    return a.x().y()\n",
            ),
        ],
    );
}

#[test]
fn a_question_mark_runs_where_it_stands() {
    let rust = |name: &str, body: &str| format!("fn {name}(a: A, b: B) -> C {{\n{body}\n}}\n");
    let cases = [
        (true, "let x = a.g(1)?;\nx.h(b)", "a.g(1)?.h(b)"),
        (false, "a.g(1)?.h(b)", "a.g(1).h(b)"),
        (
            false,
            "let x = a?;\nb.g(1);\nx.h(2)",
            "b.g(1);\nlet x = a?;\nx.h(2)",
        ),
        (false, "let _x = a?;\nb.h(2, 3)", "b.h(2, 3)"),
        (
            false,
            "let x = a?;\nif b.k { x.h(2) } else { b.h(1) }",
            "if b.k { a?.h(2) } else { b.h(1) }",
        ),
        (
            false,
            "let x = a?;\nlet y = b?;\nx.h(y)",
            "let y = b?;\nlet x = a?;\nx.h(y)",
        ),
    ];
    for (index, (exact, aa, bb)) in cases.into_iter().enumerate() {
        let (aa, bb) = (rust("aa", aa), rust("bb", bb));
        let found = equal(&format!("question_mark_{index}"), "rs", &aa, &bb);
        assert_eq!(found, exact, "{aa}{bb}");
    }
}

#[test]
fn literals_and_sizes_are_compared_by_what_they_say() {
    let c =
        |name: &str, value: &str| format!("int {name}(int *p) {{ return p[1] * 3 + {value}; }}\n");
    let cases = [
        (true, "'\\n'", "'\\n'"),
        (false, "'\\n'", "'\\t'"),
        (true, "sizeof(struct a)", "sizeof( struct a )"),
        (false, "sizeof(struct a)", "sizeof(struct b)"),
        (false, "sizeof(*p)", "sizeof(p)"),
        (false, "offsetof(struct a, x)", "offsetof(struct a, y)"),
        (true, "0xFF", "255"),
        (false, "0xFF", "0xFE"),
        (false, "0x2u", "0x2"),
    ];
    for (index, (exact, aa, bb)) in cases.into_iter().enumerate() {
        let found = equal(
            &format!("c_literal_{index}"),
            "c",
            &c("aa", aa),
            &c("bb", bb),
        );
        assert_eq!(found, exact, "{aa} {bb}");
    }
    let count = |name: &str, start: &str| {
        format!("int {name}(int x) {{\n    {start};\n    n += x;\n    return n * 2 + 1;\n}}\n")
    };
    let of = |start: &str| (count("aa", start), count("bb", start));
    for (exact, start) in [(true, "int n = 0"), (false, "static int n = 0")] {
        let (aa, bb) = of(start);
        assert_eq!(equal("c_static_local", "c", &aa, &bb), exact, "{start}");
    }
}

#[test]
fn a_relative_import_names_the_same_only_from_the_same_place() {
    let cases = [
        (
            "py",
            "from .a import go\ndef NAME(x):\n    return go(x, 1) + 2\n",
            false,
        ),
        (
            "py",
            "from ..a import go\ndef NAME(x):\n    return go(x, 1) + 2\n",
            true,
        ),
        (
            "py",
            "from a import go\ndef NAME(x):\n    return go(x, 1) + 2\n",
            true,
        ),
        (
            "js",
            "import { go } from './a';\nfunction NAME(x) { return go(x, 1) + 2; }\n",
            false,
        ),
        (
            "js",
            "import { go } from '../a';\nfunction NAME(x) { return go(x, 1) + 2; }\n",
            true,
        ),
        (
            "rs",
            "use super::go;\nfn NAME(x: A) -> B { go(x, 1) + 2 }\n",
            false,
        ),
        (
            "rs",
            "use crate::go;\nfn NAME(x: A) -> B { go(x, 1) + 2 }\n",
            true,
        ),
    ];
    for (index, (extension, source, across)) in cases.into_iter().enumerate() {
        let [aa, bb] = ["aa", "bb"].map(|name| source.replace("NAME", name));
        for (other, exact) in [("one", true), ("two", across)] {
            let first = format!("src/one/a1.{extension}");
            let second = format!("src/{other}/b1.{extension}");
            let found = claimed(
                &format!("import_base_{index}_{other}"),
                &[(&first, &aa), (&second, &bb)],
            );
            assert_eq!(found, exact, "{other}: {source}");
        }
    }
    let runtime = |name: &str, root: &str| {
        format!("use {root}::runtime;\nfn {name}(a: A) -> B {{ runtime::build(a, 1) }}\n")
    };
    for (other, exact) in [("tokio", true), ("smol", false), ("crate", false)] {
        let (aa, bb) = (runtime("aa", "tokio"), runtime("bb", other));
        assert_eq!(equal("import_path", "rs", &aa, &bb), exact, "{other}");
    }
}

/// Functions `aa` and `bb` with these bodies; `HEAD` stands for the first line without its name.
fn check_bodies(tag: &str, extension: &str, head: &str, cases: &[(bool, &str, &str)]) {
    for (index, (exact, aa, bb)) in cases.iter().enumerate() {
        let of = |name: &str, body: &str| {
            let head = head.replace("NAME", name);
            let end = if extension == "py" { "" } else { "}\n" };
            format!("{head}\n    {}\n{end}", body.replace('\n', "\n    "))
        };
        let (aa, bb) = (of("aa", aa), of("bb", bb));
        let found = equal(&format!("{tag}_{index}"), extension, &aa, &bb);
        assert_eq!(found, *exact, "{aa}\n{bb}");
    }
}

#[test]
fn an_await_counts_where_it_stands() {
    let python = "async def NAME(a, b):";
    let swapped = "x = a.g(1)\ny = await b.g(1)\nreturn x.h(y)";
    check_bodies(
        "await_python",
        "py",
        python,
        &[
            (
                true,
                "x = await a.g(1)\nreturn x.h(b)",
                "return (await a.g(1)).h(b)",
            ),
            (
                false,
                "x = await a.g(1)\nreturn x.h(b)",
                "x = a.g(1)\nreturn x.h(b)",
            ),
            (
                false,
                "x = await a.g(1)\ny = b.g(1)\nreturn x.h(y)",
                swapped,
            ),
            (
                false,
                "x = a.g(1)\nb.h(2)\nreturn await x",
                "x = await a.g(1)\nb.h(2)\nreturn x",
            ),
            (
                false,
                "x = a.v\nawait b\nreturn x + 1",
                "await b\nreturn a.v + 1",
            ),
            (
                false,
                "if b:\n    await a.g(1)\nelse:\n    a.h(2)",
                "if not b:\n    await a.h(2)\nelse:\n    a.g(1)",
            ),
        ],
    );
    check_bodies(
        "await_rust",
        "rs",
        "async fn NAME(a: A, b: B) -> C {",
        &[
            (true, "let x = a.g(1).await?;\nx.h(b)", "a.g(1).await?.h(b)"),
            (false, "a.g(1).await?.h(2)", "a.g(1)?.await.h(2)"),
            (
                false,
                "g(async move { a.g(1).await; b.h(2) })",
                "g(async move { a.g(1); b.h(2).await })",
            ),
            (false, "g(async move { a.g(1, b) })", "g(a.g(1, b))"),
        ],
    );
    let js = |name: &str, first: &str, second: &str| {
        format!("function {name}(a, b) {{ a.g({first}x => {{ b.h(x); }}, {second}x => {{ b.k(x); }}); }}\n")
    };
    let (aa, bb) = (js("aa", "async ", ""), js("bb", "", "async "));
    assert!(!equal("async_closures", "js", &aa, &bb));
    let plain = "function bb(a, b) { a.g(b, 1); a.h(2); }\n";
    let promised = "async function aa(a, b) { a.g(b, 1); a.h(2); }\n";
    assert!(!equal("async_function", "js", promised, plain));
}

#[test]
fn yields_and_kinds_of_try_are_told_apart() {
    check_bodies(
        "yield_python",
        "py",
        "def NAME(a, b):",
        &[
            (
                true,
                "for x in a:\n    y = x.g(b)\n    yield y",
                "for z in a:\n    yield z.g(b)",
            ),
            (
                false,
                "yield a.g(1)\nyield from b.g(2)",
                "yield from a.g(1)\nyield b.g(2)",
            ),
            (
                false,
                "x = a.g(1)\nyield b\nyield x",
                "yield b\nyield a.g(1)",
            ),
            (
                false,
                "a.g(b, 1)\na.h(2)\nreturn\nyield",
                "a.g(b, 1)\na.h(2)",
            ),
        ],
    );
    let swift = "func NAME(_ a: A, _ b: B) throws -> C {";
    check_bodies(
        "try_swift",
        "swift",
        swift,
        &[
            (
                true,
                "let x = try a.g(1)\nreturn x.h(b)",
                "return try a.g(1).h(b)",
            ),
            (
                false,
                "let x = try a.g(1)\nlet y = try! b.g(2)\nreturn x.h(y)",
                "let x = try! a.g(1)\nlet y = try b.g(2)\nreturn x.h(y)",
            ),
        ],
    );
}

#[test]
fn each_unpacked_name_has_its_own_part() {
    check_bodies(
        "unpacking",
        "py",
        "def NAME(a, g):",
        &[
            (
                true,
                "x, (y, z) = g(a)\nreturn x.h(y, z)",
                "p, (q, r) = g(a)\ns = p.h(q, r)\nreturn s",
            ),
            (
                false,
                "x, (y, z) = g(a)\nreturn x.h(y, z)",
                "x, y, z = g(a)\nreturn x.h(y, z)",
            ),
            (
                false,
                "x, *y = g(a)\nreturn x.h(y)",
                "x, y = g(a)\nreturn x.h(y)",
            ),
            (
                false,
                "x, y = g(a)\nreturn x - y",
                "y, x = g(a)\nreturn x - y",
            ),
            (
                true,
                "for x, y in a:\n    g(x, y)",
                "for p, q in a:\n    g(p, q)",
            ),
            (
                false,
                "for x, y in a:\n    g(x, y)",
                "for y, x in a:\n    g(x, y)",
            ),
            (
                false,
                "for x, y in a:\n    g(x, 1)",
                "for x in a:\n    g(x, 1)",
            ),
            (
                false,
                "for x, y in a:\n    g(1, 2)",
                "for x, y, z in a:\n    g(1, 2)",
            ),
            (
                true,
                "return [g(x, y) for x, y in a]",
                "o = []\nfor p, q in a:\n    o.append(g(p, q))\nreturn o",
            ),
            (
                false,
                "return [g(x, 1) for x, y in a]",
                "return [g(y, 1) for x, y in a]",
            ),
            (true, "b = a[g:]\nreturn b.k(1)", "return a[g:].k(1)"),
            (false, "return a[g:].k(1)", "return a[:g].k(1)"),
            (false, "x = a[1:]\na.k(g)\nreturn x", "a.k(g)\nreturn a[1:]"),
            (
                true,
                "if a in g:\n    return g[a]\nreturn 0",
                "if a not in g:\n    return 0\nreturn g[a]",
            ),
            (
                false,
                "r = a in g\ng.pop()\nreturn r",
                "g.pop()\nreturn a in g",
            ),
        ],
    );
}

#[test]
fn builtin_decorators_are_compared() {
    let class = |name: &str, before: &str, decorators: &str| {
        let body = format!("def {name}(a, b):\n        a.g(b, 1)\n        return a.h(2)\n");
        // The constant keeps the classes apart; equal ones would be reported as a whole.
        format!("{before}class K:\n    TAG = \"{name}\"\n    {decorators}\n    {body}")
    };
    let cases = [
        (true, "", "@classmethod", "", "@classmethod"),
        (false, "", "@classmethod", "", "@staticmethod"),
        (false, "", "@classmethod", "", "pass"),
        (
            false,
            "from p import x\n",
            "@classmethod\n    @x",
            "from q import x\n",
            "@classmethod\n    @x",
        ),
        (
            false,
            "",
            "@classmethod",
            "from q import classmethod\n",
            "@classmethod",
        ),
    ];
    for (index, (exact, first, aa, second, bb)) in cases.into_iter().enumerate() {
        let (aa, bb) = (class("aa", first, aa), class("bb", second, bb));
        let found = equal(&format!("decorators_{index}"), "py", &aa, &bb);
        assert_eq!(found, exact, "{aa}{bb}");
    }
}

#[test]
fn a_method_keeps_its_object() {
    check_bodies(
        "method_js",
        "js",
        "function NAME(a, b) {",
        &[
            (true, "const r = a.k(b, 1); return r;", "return a.k(b, 1);"),
            (false, "const g = a.k; return g(b, 1);", "return a.k(b, 1);"),
            (
                false,
                "const g = a[b]; return g(b, 1);",
                "return a[b](b, 1);",
            ),
            (
                false,
                "a.k = b; const g = a.k; return g(1, 2);",
                "a.k = b; return a.k(1, 2);",
            ),
        ],
    );
    check_bodies(
        "field_rust",
        "rs",
        "fn NAME(a: A, b: B) -> C {",
        &[(false, "(a.k)(b, 1)", "a.k(b, 1)")],
    );
    check_bodies(
        "method_python",
        "py",
        "def NAME(a, b):",
        &[(true, "g = a.k\nreturn g(b, 1)", "return a.k(b, 1)")],
    );
}

#[test]
fn a_rust_reference_selects_the_method() {
    check_bodies(
        "reference_rust",
        "rs",
        "fn NAME(a: A, g: G) -> B {",
        &[
            (false, "(&a).c(1, 2)", "(*a).c(1, 2)"),
            (false, "(&a).c(1, 2)", "a.c(1, 2)"),
            (false, "g.c(&a, 2)", "g.c(*a, 2)"),
            (false, "(*a).clone().c(g, 1)", "a.clone().c(g, 1)"),
            (false, "vec![&a].c(g, 1)", "vec![a].c(g, 1)"),
            (true, "vec![&a].c(g, 1)", "vec![ &a ].c(g, 1)"),
            (true, "g.c((*a).k, 2)", "g.c(a.k, 2)"),
            (true, "(*a).k * 2 + 1", "a.k * 2 + 1"),
        ],
    );
}
