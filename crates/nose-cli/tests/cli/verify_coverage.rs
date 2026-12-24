//! `nose verify` says how much of what the product calls `exact` it has compared.
use super::*;

/// The lines of the soundness section for one source file.
fn soundness(name: &str, file: &str, source: &str) -> String {
    let dir = std::env::temp_dir().join(format!("nose_coverage_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(file), source).unwrap();
    let out = run(&["verify", dir.to_str().unwrap(), "--max-violations", "0"]);
    fs::remove_dir_all(&dir).unwrap();
    let section = out.split("\nSOUNDNESS").nth(1).unwrap();
    section.split("\nCOMPLETENESS").next().unwrap().to_string()
}

fn assert_counts(section: &str, exact: usize, result: usize, trace: usize, not: usize) {
    for line in [
        format!("units the product calls exact with another: {exact}\n"),
        format!("compared by result: {result}\n"),
        format!("inputs of unknown type: {trace}\n"),
        format!("not compared: {not}\n"),
    ] {
        assert!(section.contains(&line), "{line}{section}");
    }
}

#[test]
fn units_that_ran_are_sound() {
    let source = "def f(a, b):\n    if a > b:\n        return a * 2 + b\n    return b * 3\n\n\
                  def g(x, y):\n    if x > y:\n        return x * 2 + y\n    return y * 3\n";
    let section = soundness("ran", "a.py", source);
    assert!(section.contains("SOUND: no false merges"), "{section}");
    assert!(!section.contains("compared by result: 0\n"), "{section}");
    assert!(section.contains("  not compared: 0\n"), "{section}");
}

#[test]
fn units_that_cannot_run_are_not_called_sound() {
    let source = "function f(n, m) {\n  const r = n++ < m;\n  return r ? n + 1 : m * 2;\n}\n\
                  function g(a, b) {\n  const c = a++ < b;\n  return c ? a + 1 : b * 2;\n}\n";
    let section = soundness("excluded", "a.js", source);
    assert_counts(&section, 2, 0, 0, 2);
    assert!(section.contains("NOT CHECKED"), "{section}");
    assert!(!section.contains("SOUND:"), "{section}");
}

#[test]
fn units_that_use_the_same_outer_names_count() {
    let source = "def f(a, b):\n    c = weird(a + b)\n    return odd(c) * 2\n\n\
                  def g(a, b):\n    z = weird(a + b)\n    return odd(z) * 2\n";
    let section = soundness("outer", "a.py", source);
    assert_counts(&section, 2, 0, 2, 0);
    assert!(section.contains("NO DIFFERENCE FOUND"), "{section}");
}

#[test]
fn nothing_exact_is_nothing_to_check() {
    let section = soundness("none", "a.py", "def f(a, b):\n    return a * 2 + b\n");
    assert_counts(&section, 0, 0, 0, 0);
    assert!(section.contains("NOTHING TO CHECK"), "{section}");
}
