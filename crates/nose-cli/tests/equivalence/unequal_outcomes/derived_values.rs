//! Map defaults, lengths, folded constants and float selections.

use super::*;

pub(super) const APART: &[Pair] = &[
    (
        "eager and lazy default",
        Lang::Java,
        "class T { static int f(java.util.Map<String, Integer> m, String k, C c) { return m.getOrDefault(k, c.compute(k)); }
         static int g(java.util.Map<String, Integer> m, String k, C c) { return m.containsKey(k) ? m.get(k) : c.compute(k); } }",
    ),
    (
        "eager default and guarded return",
        Lang::Java,
        "class T { static int f(java.util.Map<String, Integer> m, String k, C c) { return m.getOrDefault(k, c.compute(k)); }
         static int g(java.util.Map<String, Integer> m, String k, C c) { if (m.containsKey(k)) { return m.get(k); } return c.compute(k); } }",
    ),
    (
        "default that can divide by zero",
        Lang::Java,
        "class T { static int f(java.util.Map<String, Integer> m, String k, int a, int b) { return m.getOrDefault(k, a / b); }
         static int g(java.util.Map<String, Integer> m, String k, int a, int b) { return m.containsKey(k) ? m.get(k) : a / b; } }",
    ),
    (
        "length of two sources",
        Lang::Python,
        "def f(xs, ys):\n    return len([x * 2 for x in xs]) + 1\ndef g(xs, ys):\n    return len([y for y in ys]) + 1\n",
    ),
    (
        "length over two sources with the same outer filter",
        Lang::Python,
        "def f(xs, ys, k):\n    return len([x for x in xs if k > 2]) + 1\ndef g(xs, ys, k):\n    return len([y for y in ys if k > 2]) + 1\n",
    ),
    (
        "calls in a counted list",
        Lang::Python,
        "def f(xs, log):\n    return len([log(x) for x in xs if x > 2])\ndef g(xs, log):\n    return len([x for x in xs if x > 2])\n",
    ),
    (
        "count of two iterators",
        Lang::Rust,
        "fn f(xs: &[i32], ys: &[i32]) -> usize { xs.iter().map(|x| x * 2).count() + 1 }
         fn g(xs: &[i32], ys: &[i32]) -> usize { ys.iter().map(|x| x * 2).count() + 1 }",
    ),
    (
        "product beyond 64 bits",
        Lang::Python,
        "def f(n: int):\n    return n * 1024 * 1024 * 1024 * 1024 * 1024 * 1024 * 1024\ndef g(n: int):\n    return n * 0\n",
    ),
    (
        "sum beyond 64 bits",
        Lang::Python,
        "def f(n: int):\n    return n + 9223372036854775807 + 9223372036854775807 + 2\ndef g(n: int):\n    return n + 0\n",
    ),
    (
        "java double minimum of NaN",
        Lang::Java,
        "class T { static double f(double a, double b) { return a < b ? a : b; }
         static double g(double a, double b) { return b < a ? b : a; } }",
    ),
    (
        "swift double minimum of NaN",
        Lang::Swift,
        "func f(_ a: Double, _ b: Double) -> Double { return a < b ? a : b }
         func g(_ a: Double, _ b: Double) -> Double { return b < a ? b : a }",
    ),
    (
        "rust float maximum of NaN",
        Lang::Rust,
        "fn f(a: f64, b: f64) -> f64 { if a > b { a } else { b } }
         fn g(a: f64, b: f64) -> f64 { if b > a { b } else { a } }",
    ),
];

pub(super) const EQUAL: &[Pair] = &[
    (
        "plain default",
        Lang::Java,
        "class T { static int f(java.util.Map<String, Integer> m, String k, int d) { return m.getOrDefault(k, d + 1); }
         static int g(java.util.Map<String, Integer> m, String k, int d) { if (m.containsKey(k)) { return m.get(k); } return d + 1; } }",
    ),
    (
        "two lazy forms",
        Lang::Java,
        "class T { static int f(java.util.Map<String, Integer> m, String k, C c) { return m.containsKey(k) ? m.get(k) : c.compute(k); }
         static int g(java.util.Map<String, Integer> m, String k, C c) { if (!m.containsKey(k)) { return c.compute(k); } return m.get(k); } }",
    ),
    (
        "mapped value does not change a length",
        Lang::Python,
        "def f(xs, ys):\n    return len([x * 2 for x in xs]) + 1\ndef g(a, b):\n    return len([x for x in a]) + 1\n",
    ),
    (
        "filtered length and sum",
        Lang::Python,
        "def f(xs):\n    return len([x for x in xs if x > 0])\ndef g(xs):\n    return sum(1 for x in xs if x > 0)\n",
    ),
    (
        "java int minimum",
        Lang::Java,
        "class T { static int f(int a, int b) { return a < b ? a : b; }
         static int g(int a, int b) { return b < a ? b : a; } }",
    ),
    (
        "one double selection, two spellings",
        Lang::Java,
        "class T { static double f(double a, double b) { return a < b ? a : b; }
         static double g(double x, double y) { if (y > x) { return x; } return y; } }",
    ),
    (
        "folded constants",
        Lang::Python,
        "def f(n: int):\n    return n * 1024 * 1024 + 2 + 3\ndef g(n: int):\n    return n * 1048576 + 5\n",
    ),
];
