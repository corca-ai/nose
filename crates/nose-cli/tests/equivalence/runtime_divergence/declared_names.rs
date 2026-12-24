//! Two names that are declared without a value.

use super::*;

pub(super) const DECLARED_NAMES: &[Pair] = &[
    (
        "uninit_go",
        Lang::Go,
        r#"package p
var first int
var second int
func F(n int) int { c := first * n; return c + n }
func G(n int) int { c := second * n; return c + n }"#,
    ),
    (
        "uninit_c",
        Lang::C,
        r#"extern int first;
extern int second;
int f(int n) { int c = first * n; return c + n; }
int g(int n) { int c = second * n; return c + n; }"#,
    ),
    (
        "uninit_ts",
        Lang::TypeScript,
        r#"let first: number;
let second: number;
function f(n: number) { const c = first * n; return c + n; }
function g(n: number) { const c = second * n; return c + n; }"#,
    ),
    (
        "uninit_swift",
        Lang::Swift,
        r#"var first: Int
var second: Int
func f(_ n: Int) -> Int {
  let c = first * n
  return c + n
}
func g(_ n: Int) -> Int {
  let c = second * n
  return c + n
}"#,
    ),
    (
        "uninit_py",
        Lang::Python,
        r#"first: int
second: int
def f(n):
    c = first * n
    return c + n
def g(n):
    c = second * n
    return c + n"#,
    ),
    (
        "uninit_java_static",
        Lang::Java,
        r#"class T { static int first; static int second;
  static int f(int n) { int c = first * n; return c + n; }
  static int g(int n) { int c = second * n; return c + n; }
}"#,
    ),
];
