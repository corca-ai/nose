//! Code that differs in what happens when a statement raises.

use super::*;

pub(super) const ERROR_PATHS: &[Pair] = &[
    (
        "try_seq",
        Lang::Python,
        r#"def f(db, x):
    try:
        db.save(x)
    except Exception:
        db.rollback(x)
def g(db, x):
    db.save(x)
    db.rollback(x)"#,
    ),
    (
        "js_try_drop",
        Lang::JavaScript,
        r#"function f(db, x) {
  try {
    db.save(x);
  } catch (e) {
    db.rollback(x);
  }
}
function g(db, x) {
  db.save(x);
  db.rollback(x);
}"#,
    ),
    (
        "try_finally_seq",
        Lang::Python,
        r#"def f(db, x):
    try:
        db.save(x)
    finally:
        db.close(x)
def g(db, x):
    try:
        db.save(x)
    except Exception:
        db.close(x)"#,
    ),
    (
        "py_try_scope",
        Lang::Python,
        r#"def f(a, b, c):
    try:
        x = a / b
    except ZeroDivisionError:
        x = c
    return x + 1
def g(a, b, c):
    try:
        x = a / b
    except ZeroDivisionError:
        pass
    x = c
    return x + 1"#,
    ),
    (
        "try_finally_plain",
        Lang::Python,
        r#"def f(db, x):
    try:
        db.save(x)
    finally:
        db.close(x)
def g(db, x):
    db.save(x)
    db.close(x)"#,
    ),
    (
        "split_java_try_seq",
        Lang::Java,
        r#"class C { static void f(Db db, int x) { try { db.save(x); } catch (Exception e) { db.rollback(x); } } static void g(Db db, int x) { db.save(x); db.rollback(x); } }"#,
    ),
    (
        "split_try_pass",
        Lang::Python,
        r#"def f(db, x):
    try:
        db.save(x)
    except Exception:
        pass
    db.log(x)
def g(db, x):
    db.save(x)
    db.log(x)"#,
    ),
    (
        "split_try_extent",
        Lang::Python,
        r#"def f(db, x):
    try:
        db.save(x)
        db.log(x)
    except Exception:
        db.rollback(x)
def g(db, x):
    try:
        db.save(x)
    except Exception:
        db.rollback(x)
    db.log(x)"#,
    ),
    (
        "split_try_prior",
        Lang::Python,
        r#"def f(g, x):
    r = 1
    try:
        r = g(x)
    except Exception:
        pass
    return r * 3
def h(g, x):
    r = 2
    try:
        r = g(x)
    except Exception:
        pass
    return r * 3"#,
    ),
    (
        "split_return_then_fallthrough",
        Lang::Python,
        r#"def f(g, x):
    r = 1
    try:
        return g(x)
    except Exception:
        r = 5
    return r * x
def h(g, x):
    r = 1
    try:
        return g(x)
    except Exception:
        pass
    return r * x"#,
    ),
    (
        "split_catch_order",
        Lang::Java,
        r#"class C { static int f(Db db, int x) { int r = 0; try { r = db.get(x); } catch (IOException e) { r = 1; } catch (RuntimeException e) { r = 2; } return r * x; } static int g(Db db, int x) { int r = 0; try { r = db.get(x); } catch (IOException e) { r = 2; } catch (RuntimeException e) { r = 1; } return r * x; } }"#,
    ),
    (
        "split_nested_try",
        Lang::Python,
        r#"def f(db, x):
    try:
        db.a(x)
    except Exception:
        try:
            db.b(x)
        except Exception:
            db.c(x)
def g(db, x):
    try:
        db.a(x)
    except Exception:
        db.b(x)
        db.c(x)"#,
    ),
];
