//! Functions with the same source in the same scope are `exact`, even if nose does not model it.
use super::outer_names::check;

fn twice(function: &str) -> String {
    let named = |name: &str| function.replace("NAME", name);
    format!("{}\n{}", named("aa"), named("bb"))
}

const RUST: &str = "    fn NAME(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        ready!(trace::leaf());
        ready!(progress(cx));
        Poll::Ready(())
    }
";

#[test]
fn rust_methods_of_one_impl_are_exact() {
    let of = |methods: &str| format!("impl Write for Empty {{\n{methods}}}\n");
    let [aa, bb] = ["aa", "bb"].map(|name| RUST.replace("NAME", name));
    check(
        "same_source_rust",
        "a.rs",
        &[
            (true, of(&twice(RUST))),
            (
                true,
                of(&twice(&format!("    /// NAME.\n    #[instrument]\n{RUST}"))),
            ),
            (false, of(&format!("{aa}\n    #[instrument]\n{bb}"))),
            (
                false,
                of(&twice(&RUST.replace("trace::leaf()", "at(line!())"))),
            ),
            (
                false,
                format!("{}{}", of(&aa), of(&bb).replace("Empty", "Full")),
            ),
        ],
    );
}

#[test]
fn a_c_function_with_its_own_state_or_place_is_not_exact() {
    let c = "int NAME(int x) {\n    int n = 0;\n    n += x;\n    note(\"f\", 1);\n    return n * 2 + sizeof(struct s);\n}\n";
    let redefined = format!(
        "#define note(a, b) puts(a)\n{}#undef note\n#define note(a, b) exit(b)\n{}",
        c.replace("NAME", "aa"),
        c.replace("NAME", "bb")
    );
    check(
        "same_source_c",
        "a.c",
        &[
            (true, twice(c)),
            (false, twice(&c.replace("int n =", "static int n ="))),
            (false, twice(&c.replace("\"f\", 1", "__func__, __LINE__"))),
            (false, redefined),
        ],
    );
}

#[test]
fn a_python_function_that_keeps_a_default_is_not_exact() {
    let python = "def NAME(xs, n=3, *a):\n    with lock(xs) as q:\n        yield from q.items(*a)\n    return q\n";
    let short =
        "def NAME(x, seen=None):\n    seen.append(x)\n    seen.append(x * 2)\n    return seen\n";
    let nested = |name: &str| {
        let inner = python.replace("NAME", name).replace('\n', "\n    ");
        format!("def outer_{name}(lock):\n    {inner}\n    return {name}\n\n")
    };
    check(
        "same_source_python",
        "a.py",
        &[
            (true, twice(python)),
            (false, twice(&python.replace("n=3", "n=[]"))),
            (false, twice(&python.replace("n=3", "n=tick()"))),
            (true, twice(&format!("@command\n{python}"))),
            (false, twice(&format!("@NAME\n{python}"))),
            (true, twice(short)),
            (false, twice(&short.replace("None", "[]"))),
            (false, nested("aa") + &nested("bb")),
        ],
    );
}

#[test]
fn renamed_parameters_without_types_are_exact() {
    check(
        "renamed_untyped_js",
        "a.js",
        &[(true, "const K = require('k');\nfunction aa(x, y) { return K.go(x) + y * 2; }\nfunction bb(p, q) { return K.go(p) + q * 2; }\n".into())],
    );
    check(
        "renamed_untyped_ruby",
        "a.rb",
        &[(true, "require 'k'\ndef aa(x)\n  r = K.go(x)\n  r * 2 + 1\nend\ndef bb(p)\n  r = K.go(p)\n  r * 2 + 1\nend\n".into())],
    );
}
