//! Exact claims about operators with one operand that changes what another one reads.
use super::outer_names::check;

#[test]
fn an_operand_that_changes_the_other_one_keeps_its_place() {
    let pair = |head: fn(&str) -> String, tail: &str, a: &str, b: &str| {
        let function = |name: &str, test: &str| {
            format!(
                "{} {{ if ({test}) {{ return n * 2; }} return m + 3; }}\n",
                head(name)
            )
        };
        format!("{}{}{tail}", function("aa", a), function("bb", b))
    };
    let javascript = |a: &str, b: &str| pair(|f| format!("function {f}(n, m, o)"), "", a, b);
    let c = |a: &str, b: &str| pair(|f| format!("int {f}(int n, int m, int *o)"), "", a, b);
    let java = |a: &str, b: &str| {
        let methods = pair(|f| format!("int {f}(int n, int m, int[] o)"), "}\n", a, b);
        format!("class A {{\n{methods}")
    };
    check(
        "operand_javascript",
        "a.js",
        &[
            (false, javascript("n++ < n", "n > n++")),
            (false, javascript("(n = m) < n", "n > (n = m)")),
            (true, javascript("n++ < m", "m > n++")),
        ],
    );
    check(
        "operand_java",
        "A.java",
        &[
            (false, java("++n <= n", "n >= ++n")),
            (false, java("n++ * n == 6", "n * n++ == 6")),
            (false, java("o[0]++ < o[0]", "o[0] > o[0]++")),
            (false, java("o[0]++ < o[m]", "o[m] > o[0]++")),
            (true, java("n++ * m == 6", "m * n++ == 6")),
        ],
    );
    check(
        "operand_c",
        "a.c",
        &[(false, c("up(&n) < n", "n > up(&n)"))],
    );
    let python =
        |test: &str| format!("(x, y):\n    if {test}:\n        return x * 2\n    return y\n");
    let walrus = [python("(x := y) < x"), python("x > (x := y)")];
    let source = format!("def aa{}\ndef bb{}", walrus[0], walrus[1]);
    check("operand_python", "a.py", &[(false, source)]);
}
