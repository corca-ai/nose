use super::*;

/// The IL has no form for these constructs, so lowering closes the unit. Two functions that
/// differ only inside the construct must never be reported as exact copies.
#[test]
fn unmodeled_constructs_do_not_prove_two_functions_equal() {
    let cases = [
        (
            "c_conditional_break",
            "c",
            "int f(int a, int b) {\n int r = 0;\n switch (a) {\n case 1:\n  r = b + 1;\n#ifdef X\n  break;\n#endif\n  r = r * 3;\n  break;\n case 2:\n  r = b * 7;\n  break;\n }\n return r * 5;\n}\n",
            "int g(int a, int b) {\n int r = 0;\n switch (a) {\n case 1:\n  r = b + 1;\n  break;\n case 2:\n  r = b * 7;\n  break;\n }\n return r * 5;\n}\n",
        ),
        (
            "c_conditional_break_in_braces",
            "c",
            "int f(int a, int b) {\n int r = 0;\n switch (a) {\n case 1: {\n  r = b + 1;\n#ifdef X\n  break;\n#endif\n  r = r * 3;\n  break;\n }\n case 2:\n  r = b * 7;\n  break;\n }\n return r * 5;\n}\n",
            "int g(int a, int b) {\n int r = 0;\n switch (a) {\n case 1: {\n  r = b + 1;\n  break;\n }\n case 2:\n  r = b * 7;\n  break;\n }\n return r * 5;\n}\n",
        ),
        (
            "js_labeled_jump",
            "js",
            "function f(a, xs) { let r = 0; outer: for (const x of xs) { for (const y of xs) { if (y > a) continue outer; r += x * y; } } return r; }\n",
            "function g(a, xs) { let r = 0; outer: for (const x of xs) { for (const y of xs) { if (y > a) break outer; r += x * y; } } return r; }\n",
        ),
        (
            "js_generator",
            "js",
            "function* f(a, b) { const c = a * 2; return b * 3 + c; }\n",
            "function g(a, b) { const c = a * 2; return b * 3 + c; }\n",
        ),
        (
            "js_fallthrough",
            "js",
            "function f(a, b) { let r = 0; switch (a) { case 1: r += b; case 2: r += 2; break; default: r = 9; } return r * 3; }\n",
            "function g(a, b) { let r = 0; switch (a) { case 1: r += b; break; case 2: r += 2; default: r = 9; } return r * 3; }\n",
        ),
        (
            "go_labeled_jump",
            "go",
            "package p\n\nfunc f(a int, xs []int) int {\n\tr := 0\nouter:\n\tfor _, y := range xs {\n\t\tfor _, x := range xs {\n\t\t\tif x > a {\n\t\t\t\tcontinue outer\n\t\t\t}\n\t\t\tr += x * y\n\t\t}\n\t}\n\treturn r\n}\n",
            "package p\n\nfunc g(a int, xs []int) int {\n\tr := 0\nouter:\n\tfor _, y := range xs {\n\t\tfor _, x := range xs {\n\t\t\tif x > a {\n\t\t\t\tbreak outer\n\t\t\t}\n\t\t\tr += x * y\n\t\t}\n\t}\n\treturn r\n}\n",
        ),
        (
            "c_goto",
            "c",
            "int f(int a, int b) { if (a < 0) goto one; a = a * 2; one: a = a + b; two: return a * b; }\n",
            "int g(int a, int b) { if (a < 0) goto two; a = a * 2; one: a = a + b; two: return a * b; }\n",
        ),
        (
            "java_constructed_class",
            "java",
            "class A { Object f(Fn a, int b) { return new Foo(a, b + 1); } }\n",
            "class B { Object g(Fn a, int b) { return new Bar(a, b + 1); } }\n",
        ),
        (
            "java_constructor_and_method",
            "java",
            "class A { Object f(Fn a, int b) { return new Foo(a, b + 1); } }\n",
            "class B { Object g(Fn a, int b) { return a(b + 1); } }\n",
        ),
        (
            "java_fallthrough",
            "java",
            "class A { int f(int a, int b) { int r = 0; switch (a) { case 1: r += b; case 2: r += 2; break; } return r; } }\n",
            "class B { int g(int a, int b) { int r = 0; switch (a) { case 1: r += b; break; case 2: r += 2; break; } return r; } }\n",
        ),
    ];
    let mut merged = Vec::new();
    for (name, extension, left, right) in cases {
        if reports_exact_pair(name, extension, left, right) {
            merged.push(name);
        }
    }
    assert!(merged.is_empty(), "reported as exact: {merged:?}");
}

/// Which class a simple name means is known from a single-type import or a declaration in scope.
#[test]
fn java_constructor_calls_are_equal_only_for_a_known_class() {
    let body = "{ if (a > b) { throw new Foo(a * 2, b); } return a - b; }";
    let nested = "static class Foo extends Error { Foo(int a, int b) {} }";
    for (name, left, right, equal) in [
        ("java_imported", "import x.Foo;", "import x.Foo;", true),
        ("java_other_import", "import x.Foo;", "import y.Foo;", false),
        ("java_no_import", "", "", false),
        ("java_wildcard", "import x.*;", "import x.*;", false),
    ] {
        let left = format!("{left} class A {{ int f(int a, int b) {body} }}\n");
        let right = format!("{right} class B {{ int g(int a, int b) {body} }}\n");
        assert_eq!(
            reports_exact_pair(name, "java", &left, &right),
            equal,
            "{name}"
        );
    }
    let left = format!("class A {{ int f(int a, int b) {body} {nested} }}\n");
    let right = format!("class B {{ int g(int a, int b) {body} {nested} }}\n");
    assert!(
        !reports_exact_pair("java_nested", "java", &left, &right),
        "each file constructs its own nested class"
    );
}

/// Two switches with a different first arm share their other arms. That tail is reported at its
/// own lines, not at those of the whole switch.
#[test]
fn equal_switch_arms_are_reported_without_the_different_one_before_them() {
    let arms = "case 2: return b * 7;\ncase 3: return b - 9;\n}\nreturn 0;\n}";
    // The first arm is on line 3 of every source.
    for (name, extension, head, tail) in [
        (
            "switch_js",
            "js",
            "function f(o, b) {\nswitch (o) {",
            arms.to_string(),
        ),
        (
            "switch_c",
            "c",
            "int f(int o, int b) {\nswitch (o) {",
            arms.to_string(),
        ),
        (
            "switch_java",
            "java",
            "class A { int f(int o, int b) {\nswitch (o) {",
            format!("{arms}\n}}"),
        ),
    ] {
        let project = TempProject::new(name);
        for (file, number) in [("left", 5), ("right", 6)] {
            let source = format!("{head}\ncase 1: return b + {number};\n{tail}\n");
            project.write(&format!("{file}.{extension}"), &source);
        }
        let starts = exact_families(&project)
            .iter()
            .flat_map(|family| family["locations"].as_array().unwrap().clone())
            .map(|location| location["start"].as_u64().unwrap())
            .collect::<Vec<_>>();
        assert!(!starts.is_empty(), "{name}: the equal arms are a match");
        assert!(starts.iter().all(|&start| start > 3), "{name}: {starts:?}");
    }
}

/// A `switch` without a `default` is a guard like `if (…) return false;`, also between other code.
#[test]
fn a_switch_without_default_matches_on_its_own() {
    let project = TempProject::new("switch_guard");
    for (file, end) in [("Left", "true"), ("Right", "super.isEverything(visitor)")] {
        let source = format!(
            "import p.ExpressionVisitor; class {file} {{ boolean isEverything(ExpressionVisitor visitor) {{\nswitch (visitor.getType()) {{\ncase ExpressionVisitor.DETERMINISTIC:\nreturn false;\n}}\nreturn {end};\n}} }}\n"
        );
        project.write(&format!("{file}.java"), &source);
    }
    let guards: Vec<_> = exact_families(&project)
        .iter()
        .map(|family| family["locations"][0].clone())
        .map(|at| [at["start"].as_u64().unwrap(), at["end"].as_u64().unwrap()])
        .collect();
    assert_eq!(guards, [[2, 5]]);
}

/// Two `#ifdef`s that differ only in their `#else` arm share the first one, not the whole directive.
#[test]
fn equal_preprocessor_arms_are_reported_at_their_own_lines() {
    let project = TempProject::new("preprocessor_arm");
    for (file, index) in [("left.c", 0), ("right.c", 1)] {
        let source = format!(
            "int f(struct e *en) {{\n#ifdef FD\n    return en->fd;\n#else\n    return en->pipe[{index}];\n#endif\n}}\n"
        );
        project.write(file, &source);
    }
    for family in exact_families(&project) {
        for location in family["locations"].as_array().unwrap() {
            // The condition and its arm, as for `if (c) return x;`.
            assert_eq!([&location["start"], &location["end"]], [2, 3], "{family}");
        }
    }
}

/// Lowering moves `i = 0`, `x := f()` and `R r = open()` out of the statement that holds them, and
/// the test of a `do` loop into its body. The region reported for that statement covers them all.
#[test]
fn a_region_differs_when_its_header_or_its_test_differs() {
    let loops =
        "SETUP\nfor (HEADER) {\nout.put(a[i] * 2 + 1);\nout.emit(a[i], i);\nout.log(i + 3);\n}\n";
    let method = |body: &str| {
        format!("class A {{ void f(int[] a, Sink out, int n) {{\n{body}END();\n}} }}\n")
    };
    let function = |body: &str| format!("function f(a, out, n) {{\n{body}END();\n}}\n");
    let go =
        |body: &str| format!("package p\nfunc f(a []int, out Sink, n int) {{\n{body}END()\n}}\n");
    let up = loops.replace("SETUP", "one();");
    for (name, extension, source, headers) in [
        (
            "js_start",
            "js",
            function(&up),
            ["let i = 0; i < n; i++", "let i = 1; i < n; i++"],
        ),
        (
            "js_down",
            "js",
            function(&up),
            ["let i = n; i >= 0; i--", "let i = n - 1; i >= 0; i--"],
        ),
        (
            "java_start",
            "java",
            method(&up),
            ["int i = 0; i < n; i++", "int i = 1; i < n; i++"],
        ),
        (
            "go_start",
            "go",
            go("one()\nfor HEADER {\nout.Put(a[i]*2 + 1)\nout.Emit(a[i], i)\n}\n"),
            ["i := 0; i < n; i++", "i := 1; i < n; i++"],
        ),
        (
            "go_if",
            "go",
            go("one()\nif HEADER; x > 0 {\nout.Put(x)\nout.Put(x + 1)\n}\n"),
            ["x := out.First()", "x := out.Last()"],
        ),
        (
            "java_resource",
            "java",
            method("one();\ntry (R x = HEADER) {\nout.put(x);\nout.put(1);\n}\n"),
            ["out.first()", "out.last()"],
        ),
        (
            "js_do",
            "js",
            function("let i = n;\ndo {\nHEADER;\nout.put(i);\n} while (i < 50);\n"),
            ["i += 1", "i += 2"],
        ),
    ] {
        for (ends, equal) in [(headers, false), ([headers[0]; 2], true)] {
            let project = TempProject::new(name);
            for (file, header, end) in [("left", ends[0], "two"), ("right", ends[1], "three")] {
                let source = source.replace("HEADER", header).replace("END", end);
                project.write(&format!("{file}.{extension}"), &source);
            }
            let whole_statement = exact_families(&project).iter().any(|family| {
                let location = &family["locations"][0];
                location["end"].as_u64().unwrap() >= location["start"].as_u64().unwrap() + 3
            });
            assert_eq!(whole_statement, equal, "{name}: {ends:?}");
        }
    }
}

fn exact_families(project: &TempProject) -> Vec<serde_json::Value> {
    let json = project.query_json(
        "semantic",
        &["all", "top=0", "--min-size", "1", "--min-lines", "1"],
    );
    query_families(&json)
        .iter()
        .filter(|family| family["witness"] == "exact")
        .cloned()
        .collect()
}

fn reports_exact_pair(name: &str, extension: &str, left: &str, right: &str) -> bool {
    let project = TempProject::new(name);
    project.write(&format!("left.{extension}"), left);
    project.write(&format!("right.{extension}"), right);
    exact_families(&project).iter().any(|family| {
        family["locations"].as_array().is_some_and(|locations| {
            locations
                .iter()
                .all(|location| location["boundary"]["kind"] == "named-unit")
        })
    })
}
