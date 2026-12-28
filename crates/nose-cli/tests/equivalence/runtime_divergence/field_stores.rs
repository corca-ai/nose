//! Conditional and repeated stores to one field.

use super::*;

pub(super) const FIELD_STORES: &[Pair] = &[
    (
        "r_java_field_cond",
        Lang::Java,
        r#"class T {
  int x;
  int y;
  void f(boolean c, int v) {
    this.y = v;
    this.x = 0;
    if (c) { this.x = v; }
  }
  void g(boolean c, int v) {
    this.y = v;
    if (c) { this.x = v; }
  }
}"#,
    ),
    (
        "split_field_else",
        Lang::Java,
        r#"class T {
  int x;
  void f(boolean c, int v) { if (c) { this.x = v; } else { this.x = 2; } }
  void g(boolean c, int v) { if (c) { this.x = v + 1; } else { this.x = 2; } }
}"#,
    ),
    (
        "split_field_two_conds",
        Lang::Java,
        r#"class T {
  int x;
  void f(int a, int v) { if (a > 1) { this.x = v; } if (a > 5) { this.x = 7; } }
  void g(int a, int v) { if (a > 5) { this.x = 7; } }
}"#,
    ),
    (
        "split_field_loop",
        Lang::Java,
        r#"class T {
  int x; int y;
  void f(int[] ys, int v) { this.y = v; this.x = 0; for (int q : ys) { this.x = q; } }
  void g(int[] ys, int v) { this.y = v; for (int q : ys) { this.x = q; } }
}"#,
    ),
    (
        "split_field_loop_const",
        Lang::Java,
        r#"class T {
  int x; int y;
  void f(int[] ys, int v) { this.y = v; for (int q : ys) { this.x = v * 2; } }
  void g(int[] ys, int v) { this.y = v; this.x = v * 2; }
}"#,
    ),
    (
        "split_field_loop_cond",
        Lang::Java,
        r#"class T {
  int x;
  void f(int[] ys, int v) { for (int q : ys) { if (q > v) { this.x = q; } } }
  void g(int[] ys, int v) { this.x = 9; for (int q : ys) { if (q > v) { this.x = q; } } }
}"#,
    ),
    (
        "split_field_early_return",
        Lang::Java,
        r#"class T {
  int x;
  void f(boolean c, int v) { this.x = v; if (c) { return; } this.x = 0; }
  void g(boolean c, int v) { if (c) { return; } this.x = 0; }
}"#,
    ),
    (
        "split_field_handler",
        Lang::Java,
        r#"class T {
  int x;
  void f(int v) { this.x = v; try { load(v); } catch (Exception e) { this.x = 0; } }
  void g(int v) { try { load(v); } catch (Exception e) { this.x = 0; } }
}"#,
    ),
    (
        "split_field_read_after",
        Lang::Java,
        r#"class T {
  int x;
  int f(boolean c, int v) { this.x = 1; if (c) { this.x = v; } return this.x; }
  int g(boolean c, int v) { this.x = 2; if (c) { this.x = v; } return this.x; }
}"#,
    ),
];
