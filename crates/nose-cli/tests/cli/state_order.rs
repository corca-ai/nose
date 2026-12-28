//! `exact` compares when a value is read, stored or changed, not only which value it is.
use super::outer_names::check;

/// `@@` in the template stands for the body and `NAME` for the name of the function. The first body
/// of each case is compared with the second one.
fn compare(tag: &str, file: &str, scope: &str, function: &str, cases: &[(bool, &str, &str)]) {
    let named = |name: &str, body: &str| function.replace("NAME", name).replace("@@", body);
    let cases: Vec<_> = cases
        .iter()
        .map(|(exact, a, b)| {
            let both = format!("{}\n{}", named("aa", a), named("bb", b));
            (*exact, scope.replace("@@", &both))
        })
        .collect();
    check(tag, file, &cases);
}

const PYTHON: &str = "def NAME(t, c, d: dict, xs: list[int]):\n    @@\n";

#[test]
fn a_read_moved_over_a_call_is_not_exact() {
    compare(
        "read_call_python",
        "a.py",
        "@@",
        PYTHON,
        &[
            (
                false,
                "s = t.at\n    p = t.read()\n    return [p, s]",
                "p = t.read()\n    s = t.at\n    return [p, s]",
            ),
            (
                false,
                "s = t.at\n    p = t.read()\n    if c:\n        t.err(s)\n    return p",
                "p = t.read()\n    s = t.at\n    if c:\n        t.err(s)\n    return p",
            ),
            (
                false,
                "p = t.f(c)\n    s = t.a\n    return [s, p, 3]",
                "return [t.a, t.f(c), 3]",
            ),
            (
                true,
                "s = t.a\n    p = t.f(c)\n    return [s, p, 3]",
                "return [t.a, t.f(c), 3]",
            ),
        ],
    );
    compare(
        "read_call_java",
        "A.java",
        "class A {\n  int cnt;\n@@}\n",
        "  int NAME(int a) {\n    @@\n    return go(o) + a;\n  }\n",
        &[
            (
                false,
                "int o = cnt;\n    go(3);",
                "go(3);\n    int o = cnt;",
            ),
            (
                false,
                "int o = cnt;\n    cnt++;",
                "cnt++;\n    int o = cnt;",
            ),
            (true, "int o = cnt;\n    cnt++;", "int o = cnt;\n    cnt++;"),
        ],
    );
    compare(
        "read_call_ruby",
        "a.rb",
        "class A\n@@end\n",
        "  def NAME(a)\n    @@\n    [go(o), a]\n  end\n",
        &[
            (false, "o = @cnt\n    go(3)", "go(3)\n    o = @cnt"),
            (false, "o = $cnt\n    go(3)", "go(3)\n    o = $cnt"),
        ],
    );
}

#[test]
fn a_pointer_read_moved_over_a_store_is_not_exact() {
    compare(
        "read_pointer_c",
        "a.c",
        "@@",
        "int NAME(int *p) {\n    @@\n}\n",
        &[
            (
                false,
                "int o = *p;\n    *p = 3;\n    return o + 4;",
                "*p = 3;\n    int o = *p;\n    return o + 4;",
            ),
            (
                false,
                "int o = *p;\n    *p = 3;\n    return o + 4;",
                "int *o = p;\n    *p = 3;\n    return *o + 4;",
            ),
            (
                false,
                "log(3);\n    return g(*p) + 1;",
                "log(3);\n    return g(p) + 1;",
            ),
            (
                true,
                "int o = *p;\n    *p = 3;\n    return o + 4;",
                "int u = *p;\n    *p = 3;\n    return u + 4;",
            ),
        ],
    );
    compare(
        "read_pointer_go",
        "a.go",
        "package p\n\n@@",
        "func NAME(p *int) int {\n\t@@\n\treturn o + 4\n}\n",
        &[
            (false, "o := *p\n\t*p = 3", "*p = 3\n\to := *p"),
            (true, "o := *p\n\t*p = 3", "o := *p\n\t*p = 3"),
        ],
    );
}

#[test]
fn an_object_changed_in_place_is_not_a_new_one() {
    compare(
        "in_place_python",
        "a.py",
        "@@",
        PYTHON,
        &[
            (
                false,
                "xs += [c]\n    return [xs, 1, 2]",
                "xs = xs + [c]\n    return [xs, 1, 2]",
            ),
            (
                false,
                "t.a = b = []\n    b += [None, c]\n    t.n = 3",
                "t.a = b = []\n    b += [False, c]\n    t.n = 3",
            ),
            (
                false,
                "b = []\n    t.a = b or c\n    b += [4, c]\n    t.n = 3",
                "b = []\n    t.a = b or c\n    b += [5, c]\n    t.n = 3",
            ),
            (
                false,
                "d[t] = c\n    ks = [k for k in d if k < 3]\n    return [ks, 1]",
                "ks = [k for k in d if k < 3]\n    d[t] = c\n    return [ks, 1]",
            ),
        ],
    );
}

#[test]
fn a_list_that_two_loops_fill_is_not_the_list_of_one() {
    let first = "if x in d:\n            out.append(x)";
    let second = "for y in c:\n            if y > x:\n                out.append(y)";
    let (both, turned) = (
        format!("{first}\n        {second}"),
        format!("{first}\n        {}", second.replace('>', "<")),
    );
    compare(
        "shared_list",
        "a.py",
        "@@",
        "def NAME(xs: list[int], c: list[int], d: set[int]):\n    out = []\n    for x in xs:\n        @@\n    return out\n",
        &[
            (false, &both, second),
            (false, &both, first),
            (false, &both, &turned),
            (true, second, &second.replace('y', "z")),
        ],
    );
    compare(
        "loop_direction",
        "a.c",
        "@@",
        "int NAME(int *a, int n) {\n    int s = 0;\n    @@ {\n        s = s * 3 + a[i];\n    }\n    return s;\n}\n",
        &[
            (
                false,
                "for (int i = 0; i < n; i++)",
                "for (int i = 0; i < n; i--)",
            ),
            (
                false,
                "for (int i = 0; i < n; i++)",
                "for (int i = n - 1; i >= 0; i--)",
            ),
            (
                true,
                "for (int i = 0; i < n; i++)",
                "for (int i = 0; i < n; i += 1)",
            ),
        ],
    );
}

#[test]
fn a_handler_sees_how_far_the_body_ran() {
    let handler = "return ff(t)\n    except KeyError as x:\n        if e:\n            return None\n        raise ValueError(x)";
    let body = |lines: &str| format!("e = 1\n    try:\n        {lines}\n        {handler}");
    compare(
        "try_order",
        "a.py",
        "@@",
        PYTHON,
        &[
            (
                false,
                &body("t.peek()\n        e = 0"),
                &body("e = 0\n        t.peek()"),
            ),
            (false, &body("t.peek()\n        e = 0"), &body("t.peek()")),
            (
                true,
                &body("t.peek()\n        e = 0"),
                &body("t.peek()\n        e = 0"),
            ),
        ],
    );
    let raised = |cause: &str| {
        format!("try:\n        return go(t, c)\n    except KeyError as x:\n        raise ValueError(t){cause}")
    };
    compare(
        "raise_cause",
        "a.py",
        "@@",
        PYTHON,
        &[
            (false, &raised(" from x"), &raised("")),
            (false, &raised(" from x"), &raised(" from None")),
            (
                true,
                &raised(" from x"),
                &raised(" from x")
                    .replace('x', "y")
                    .replace("eycept", "except"),
            ),
        ],
    );
}

#[test]
fn a_variable_without_a_value_is_not_one_with_a_value() {
    compare(
        "set_on_one_path",
        "a.rb",
        "@@",
        "def NAME(f, d)\n  @@\n  [after, 3, 4]\nend\n",
        &[
            (
                false,
                "if d == \"u\"\n    after = f\n  end",
                "if d != \"u\"\n    after = f\n  end",
            ),
            (
                true,
                "if d == \"u\"\n    after = f\n  end",
                "if d == \"u\"\n    after = f\n  end",
            ),
        ],
    );
    let ruby = |name: &str, parameters: &str| {
        format!("def {name}({parameters})\n  go(string, input, 3)\nend\n")
    };
    let missing = ruby("aa", "input, string") + &ruby("bb", "input");
    check("unset_parameter", "a.rb", &[(false, missing)]);
}

#[test]
fn a_store_that_an_earlier_closure_reads_counts() {
    let python = "b = 1\n    k = 1\n    t.on(lambda: [b, k])";
    let with = |store: &str| format!("{python}\n    {store}\n    t.n = 3");
    compare(
        "closure_store_python",
        "a.py",
        "@@",
        PYTHON,
        &[
            (false, &with("b = 2"), &with("b = 5")),
            (false, &with("b = 2"), &with("k = 2")),
            (false, &with("b = 2"), &format!("{python}\n    t.n = 3")),
            (true, &with("b = 2"), &with("b = 2")),
        ],
    );
    compare(
        "closure_store_js",
        "a.js",
        "@@",
        "function NAME(t) {\n  let b = 1;\n  t.on(() => b);\n  @@\n  t.n = 3;\n}\n",
        &[(false, "b = 2;", "b = 5;"), (true, "b = 2;", "b = 2;")],
    );
}

#[test]
fn a_negated_condition_with_swapped_branches_is_exact() {
    compare(
        "negated_condition",
        "a.py",
        "@@",
        PYTHON,
        &[
            (
                true,
                "if t:\n        return go(c)\n    return 3",
                "if not t:\n        return 3\n    return go(c)",
            ),
            (
                true,
                "return [go(c) if t else 3, 1]",
                "return [3 if not t else go(c), 1]",
            ),
            (
                false,
                "if t:\n        return go(c)\n    return 3",
                "if not t:\n        return go(c)\n    return 3",
            ),
            (false, "return [not not t, 1, 2]", "return [t, 1, 2]"),
        ],
    );
}

#[test]
fn a_go_return_alone_gives_back_the_named_results() {
    let body = |store: &str, end: &str| {
        format!("n = f(c)\n\tg(3)\n\tif c > 1 {{\n\t\t{store}\n\t}}\n\t{end}")
    };
    compare(
        "named_results",
        "a.go",
        "package p\n\n@@",
        "func NAME(c int, d int) (n int) {\n\t@@\n}\n",
        &[
            (
                false,
                &body("n = h(c)", "return"),
                &body("c = h(c)", "return"),
            ),
            (
                true,
                &body("n = h(c)", "return"),
                &body("n = h(c)", "return n"),
            ),
        ],
    );
}

#[test]
fn a_call_can_change_a_variable_through_a_pointer_or_an_inner_function() {
    let go = |result: &str| format!("p := c\n\tq := &p\n\tfill(q)\n\treturn {result} + 1");
    compare(
        "stored_pointer",
        "a.go",
        "package p\n\n@@",
        "func NAME(c int, d int) int {\n\t@@\n}\n",
        &[(false, &go("p"), &go("c")), (true, &go("p"), &go("p"))],
    );
    let js = |result: &str| {
        format!("let p = c;\n  function k() {{ p = 3; }}\n  k();\n  return {result} + 1;")
    };
    compare(
        "inner_function",
        "a.js",
        "@@",
        "function NAME(c) {\n  @@\n}\n",
        &[(false, &js("p"), &js("c")), (true, &js("p"), &js("p"))],
    );
}
