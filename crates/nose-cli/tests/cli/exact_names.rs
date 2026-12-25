//! Exact claims about names from outside: of the language, of the file, and in decorators.
use super::outer_names::claimed;
use super::*;

fn check(tag: &str, cases: &[(bool, [&str; 2], [&str; 2])]) {
    for (index, (exact, first, second)) in cases.iter().enumerate() {
        let found = claimed(
            &format!("{tag}_{index}"),
            &[(first[0], first[1]), (second[0], second[1])],
        );
        assert_eq!(found, *exact, "{}\n{}", first[1], second[1]);
    }
}

const PYTHON: &str =
    "def aa(x, k):\n    if isinstance(x, str):\n        raise ValueError(k)\n    return int(x) + 1\n";
const JAVASCRIPT: &str = "function aa(x) {\n  return JSON.parse(String(x)).k + 1;\n}\n";

#[test]
fn names_of_the_language_mean_the_same_in_every_file() {
    let python = |before: &str| format!("{before}\n{}", PYTHON.replace("aa", "bb"));
    let javascript = |before: &str| format!("{before}\n{}", JAVASCRIPT.replace("aa", "bb"));
    let py = [
        (true, ""),
        (true, "def other(a: int = int(1)):\n    return a.str\n"),
        (false, "def int(x):\n    return x\n"),
        (false, "from a import str\n"),
        (false, "from a import q as int\n"),
        (false, "from a import *\n"),
        (false, "for a, int in q:\n    pass\n"),
        (false, "with q as str:\n    pass\n"),
        (false, "class ValueError(Exception):\n    pass\n"),
        (false, "def other():\n    global int\n    int = 1\n"),
        (false, "if (int := 3):\n    pass\n"),
        (false, "match q:\n    case str:\n        pass\n"),
    ];
    for (index, (exact, before)) in py.into_iter().enumerate() {
        let bb = python(before);
        let cases = [(exact, ["a.py", PYTHON], ["b.py", bb.as_str()])];
        check(&format!("names_py_{index}"), &cases);
    }
    let js = [
        (true, ""),
        (true, "const q = { String: 1, JSON: JSON };\nq.JSON = 2;\n"),
        (false, "function String(x) { return x; }\n"),
        (false, "import { JSON } from 'a';\n"),
        (false, "import { q as String } from 'a';\n"),
        (false, "import * as JSON from 'a';\n"),
        (false, "const { JSON } = q;\n"),
        (false, "const { a: String } = q;\n"),
        (false, "const [JSON] = q;\n"),
        (false, "class String {}\n"),
        (false, "String = q;\n"),
        (false, "for (const JSON of q) {}\n"),
    ];
    for (index, (exact, before)) in js.into_iter().enumerate() {
        let bb = javascript(before);
        let cases = [(exact, ["a.js", JAVASCRIPT], ["b.js", bb.as_str()])];
        check(&format!("names_js_{index}"), &cases);
    }
}

#[test]
fn names_that_depend_on_their_place_are_not_of_the_language() {
    let python = |body: &str| format!("def aa(x, k):\n    {body}\n");
    for (index, body) in [
        "return g(x, k) + 1",
        "return len(__name__) + g.h(x)",
        "return eval(x)[k] + 1",
        "return globals()[k].h(x)",
    ]
    .iter()
    .enumerate()
    {
        let aa = python(body);
        let bb = aa.replace("aa", "bb");
        let cases = [(false, ["a.py", aa.as_str()], ["b.py", bb.as_str()])];
        check(&format!("names_place_{index}"), &cases);
    }
    let aa = "function aa(x) {\n  return require(x).k(__dirname, 1);\n}\n";
    let bb = aa.replace("aa", "bb");
    check("names_module", &[(false, ["a.js", aa], ["b.js", &bb])]);
}

/// Two classes that differ in a constant, each with the same method.
fn classes(python: bool, method: &str) -> (String, String) {
    let class = |name: &str| match python {
        true => {
            format!("class K{name}:\n    TAG = \"{name}\"\n    {method}\n").replace("NAME", name)
        }
        false => format!("class K{name} {{\n  tag() {{ return \"{name}\"; }}\n  {method}\n}}\n")
            .replace("NAME", name),
    };
    (class("aa"), class("bb"))
}

#[test]
fn a_class_gives_no_meaning_to_the_names_in_its_methods() {
    let cases = [
        (
            true,
            true,
            "def NAME(self, x):\n        return g(x, self.k) + 1",
        ),
        (
            false,
            true,
            "def NAME(self, x):\n        return super().g(x, self.k) + 1",
        ),
        (
            false,
            true,
            "def NAME(self, x):\n        return g(x, self.__k) + 1",
        ),
        (
            true,
            true,
            "def NAME(self, x):\n        return g(x, self.__k__) + 1",
        ),
        (
            false,
            true,
            "@d\n    def NAME(self, x):\n        return g(x, self.k) + 1",
        ),
        (true, false, "NAME(x) { return g(x, this.k) + 1; }"),
        (true, false, "NAME(x) { return x.g(this.k) + this.k; }"),
        (false, false, "NAME(x) { return super.g(x, this.k) + 1; }"),
        (
            false,
            false,
            "#k = 1; NAME(x) { return g(x, this.#k) + 1; }",
        ),
    ];
    for (index, (exact, python, method)) in cases.into_iter().enumerate() {
        let (aa, bb) = classes(python, method);
        let file = format!("{aa}\n{bb}");
        let path = if python { "a.py" } else { "a.js" };
        let found = claimed(&format!("class_names_{index}"), &[(path, &file)]);
        assert_eq!(found, exact, "{file}");
        let found = claimed(
            &format!("class_files_{index}"),
            &[(path, &aa), (&format!("b_{path}"), &bb)],
        );
        let of_receiver = method.contains("this.k") && !method.contains("g(x");
        assert_eq!(found, of_receiver, "{file}");
    }
}

#[test]
fn decorators_mean_the_same_in_one_scope() {
    let function = |name: &str| format!("def {name}(x):\n    return x.a * 2 + x.b\n");
    let (aa, bb) = (function("aa"), function("bb"));
    let cases = [
        (true, format!("@d(n)\n{aa}@d( n )\n{bb}")),
        (
            true,
            format!("from q import d\n@d.e(k=1)\n{aa}@d.e(k=1)\n{bb}"),
        ),
        (false, format!("@d(1)\n{aa}@d(2)\n{bb}")),
        (false, format!("@d(\"a\\n1\")\n{aa}@d(\"a\\n2\")\n{bb}")),
        (false, format!("@d\n{aa}{bb}")),
        (false, format!("n = 1\n@d(n)\n{aa}n = 2\n@d(n)\n{bb}")),
        (
            false,
            format!("n.a = 1\n@d(n.a)\n{aa}n.a = 2\n@d(n.a)\n{bb}"),
        ),
        (
            false,
            format!("n = 1\n@d(f\"{{n}}\")\n{aa}n = 2\n@d(f\"{{n}}\")\n{bb}"),
        ),
        (false, format!("@d\n@e\n{aa}@e\n@d\n{bb}")),
    ];
    for (index, (exact, file)) in cases.into_iter().enumerate() {
        let found = claimed(&format!("scoped_decorators_{index}"), &[("a.py", &file)]);
        assert_eq!(found, exact, "{file}");
    }
    let decorated = |from: &str, function: &str| format!("from {from} import d\n@d\n{function}");
    let aa = decorated("q", &aa);
    for (index, (exact, from)) in [(true, "q"), (false, "p")].into_iter().enumerate() {
        let bb = decorated(from, &bb);
        let files = [("a.py", aa.as_str()), ("b.py", bb.as_str())];
        let found = claimed(&format!("decorators_in_files_{index}"), &files);
        assert_eq!(found, exact, "{aa}{bb}");
    }
}

#[test]
fn super_is_the_same_for_the_same_parents() {
    let class = |name: &str, parents: &str, method: &str| {
        format!(
            "class {name}{parents}:\n    def {method}(self, x, y):\n        super().go(x, y=y)\n        self.a = x * 2\n        return y + 1\n\n"
        )
    };
    let first = format!("from q import X\n\n{}", class("A", "(X)", "aa"));
    let cases = [
        (true, "", "(X)"),
        (false, "", "(Y)"),
        (false, "", "(X, Y)"),
        (false, "", ""),
        (false, "X = 3\n", "(X)"),
    ];
    for (index, (exact, between, parents)) in cases.into_iter().enumerate() {
        let file = format!("{first}Z = 1\n{between}{}", class("B", parents, "bb"));
        let found = claimed(&format!("super_{index}"), &[("a.py", &file)]);
        assert_eq!(found, exact, "{file}");
    }
}

#[test]
fn a_stored_variable_is_the_same_only_in_one_scope() {
    let python = |name: &str| {
        format!("def {name}(a, b):\n    global k\n    k = a\n    return a.x + b * 2\n")
    };
    let (aa, bb) = (python("aa"), python("bb"));
    check("stored_files", &[(false, ["a.py", &aa], ["b.py", &bb])]);
    let both = format!("{aa}\n{bb}");
    assert!(claimed("stored_file", &[("a.py", &both)]));
    let method = "{ f(a, b) { k = a; return this.x + b * 2; } }";
    let around = |name: &str| format!("function {name}() {{ let k = 0; return [{method}, k]; }}\n");
    let file = format!(
        "{}{}let q = 1;\n",
        around("aa"),
        around("bb").replace("k]", "k, q]")
    );
    assert!(!claimed("stored_scopes", &[("a.js", &file)]));
}

#[test]
fn a_method_without_its_object_is_another_one() {
    let body = "{ return this.a.g(this.b) + 1; }";
    let store = "{ this.q = b.g(1) + 2; }";
    let cases = [
        (true, format!("aa() {body}"), format!("bb() {body}")),
        (false, format!("aa() {body}"), format!("static bb() {body}")),
        (false, format!("aa() {body}"), format!("get bb() {body}")),
        (false, format!("aa() {body}"), format!("async bb() {body}")),
        (false, format!("aa() {body}"), format!("*bb() {body}")),
        (
            true,
            format!("constructor(a: A, b: B) {store}"),
            format!("constructor(q: A, b: B) {store}"),
        ),
        (
            false,
            format!("constructor(b: B) {store}"),
            format!("bb(b: B) {store}"),
        ),
        (
            false,
            format!("constructor(a: A, b: B) {store}"),
            format!("constructor(public a: A, b: B) {store}"),
        ),
    ];
    for (index, (exact, aa, bb)) in cases.into_iter().enumerate() {
        let project = TempProject::new(&format!("method_kinds_{index}"));
        project.write("a.ts", &format!("class A {{ t = 1; {aa} }}\n"));
        project.write("b.ts", &format!("class B {{ u = \"x\"; v = 2; {bb} }}\n"));
        let report = project.query_json("semantic", &["--min-size", "1", "--min-lines", "1"]);
        let mut families = query_families(&report).iter();
        assert_eq!(
            families.any(|it| it["witness"] == "exact"),
            exact,
            "{aa}\n{bb}"
        );
    }
}
