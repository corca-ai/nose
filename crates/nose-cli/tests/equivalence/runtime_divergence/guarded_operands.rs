//! `and`/`or` operands that keep the next one from raising.

use super::*;

pub(super) const GUARDED_OPERANDS: &[Pair] = &[
    (
        "py_bound_check_order",
        Lang::Python,
        r#"def first_ok(a, i, k):
    return i < len(a) and a[i] == k
def first_bad(a, i, k):
    return a[i] == k and i < len(a)"#,
    ),
    (
        "java_bound_guard",
        Lang::Java,
        r#"class T {
  static boolean f(int[] a, int i) { return i < a.length && a[i] == 3; }
  static boolean g(int[] a, int i) { return a[i] == 3 && i < a.length; }
}"#,
    ),
    (
        "rs_min_len",
        Lang::Rust,
        r#"pub fn f(a: &[i32], i: usize) -> bool {
    i < a.len() && a[i] > 0
}
pub fn g(a: &[i32], i: usize) -> bool {
    a[i] > 0 && i < a.len()
}"#,
    ),
    (
        "rb_bound",
        Lang::Ruby,
        r#"def f(a, i)
  i < a.size && a.fetch(i) == 1
end
def g(a, i)
  a.fetch(i) == 1 && i < a.size
end"#,
    ),
    (
        "rb_nil_guard",
        Lang::Ruby,
        r#"def f(a, k)
  !a.nil? && a.key == k
end
def g(a, k)
  a.key == k && !a.nil?
end"#,
    ),
    (
        "go_nil_guard",
        Lang::Go,
        r#"package p

func f(p *T, k int) bool {
	return p != nil && p.x > k
}

func g(p *T, k int) bool {
	return p.x > k && p != nil
}"#,
    ),
    (
        "c_null_guard2",
        Lang::C,
        r#"struct N { int x; };
int f(struct N *p, int k) {
  return p != 0 && p->x > k;
}
int g(struct N *p, int k) {
  return p->x > k && p != 0;
}"#,
    ),
    (
        "sw_optional_guard",
        Lang::Swift,
        r#"func f(_ a: [Int], _ i: Int) -> Bool {
    return i < a.count && a[i] > 0
}
func g(_ a: [Int], _ i: Int) -> Bool {
    return a[i] > 0 && i < a.count
}"#,
    ),
    (
        "java_null_guard",
        Lang::Java,
        r#"class T {
  static boolean f(String a, int n) { return a != null && a.length() > n; }
  static boolean g(String a, int n) { return a.length() > n && a != null; }
}"#,
    ),
    (
        "js_null_guard",
        Lang::TypeScript,
        r#"export function f(a: any, k: number): boolean { return a !== null && a.x === k; }
export function g(a: any, k: number): boolean { return a.x === k && a !== null; }"#,
    ),
    (
        "py_none_check_order",
        Lang::Python,
        r#"def f(node, k):
    return node is not None and node.key == k
def g(node, k):
    return node.key == k and node is not None"#,
    ),
    (
        "py_zero_check_order",
        Lang::Python,
        r#"def f(a, b, k):
    return b != 0 and a / b > k
def g(a, b, k):
    return a / b > k and b != 0"#,
    ),
    (
        "split_len_const_index",
        Lang::Python,
        r#"def f(xs):
    return len(xs) > 0 and xs[0] > 3
def g(xs):
    return xs[0] > 3 and len(xs) > 0"#,
    ),
    (
        "split_var_index",
        Lang::Python,
        r#"def f(xs, i, j):
    return xs[i] > 0 and xs[j] > 0
def g(xs, i, j):
    return xs[j] > 0 and xs[i] > 0"#,
    ),
    (
        "split_js_call_order",
        Lang::JavaScript,
        r#"function f(a, b) { return a.ok() && b.ok(); }
function g(a, b) { return b.ok() && a.ok(); }"#,
    ),
];
