//! Loops whose result depends on how often they run, and on the value from before them.

use super::*;

pub(super) const APART: &[Pair] = &[
    (
        "count of another list",
        Lang::Python,
        "def f(xs, ys):\n    n = 0\n    for x in xs:\n        n += 1\n    return n + len(ys)\ndef g(xs, ys):\n    n = 0\n    for y in ys:\n        n += 1\n    return n + len(ys)",
    ),
    (
        "constant step over another list",
        Lang::Python,
        "def f(xs, ys, k):\n    n = 0\n    for x in xs:\n        n += k\n    return n + len(ys)\ndef g(xs, ys, k):\n    n = 0\n    for y in ys:\n        n += k\n    return n + len(ys)",
    ),
    (
        "constant factor over another list",
        Lang::Python,
        "def f(xs, ys, k):\n    n = 1\n    for x in xs:\n        n *= k\n    return n + len(ys)\ndef g(xs, ys, k):\n    n = 1\n    for y in ys:\n        n *= k\n    return n + len(ys)",
    ),
    (
        "maximum with a constant over another list",
        Lang::Python,
        "def f(xs, ys, k):\n    n = 0\n    for x in xs:\n        n = max(n, k)\n    return n + len(ys)\ndef g(xs, ys, k):\n    n = 0\n    for y in ys:\n        n = max(n, k)\n    return n + len(ys)",
    ),
    (
        "constants appended for another list",
        Lang::Python,
        "def f(xs, ys):\n    r = []\n    for x in xs:\n        r.append(0)\n    return r, len(ys)\ndef g(xs, ys):\n    r = []\n    for y in ys:\n        r.append(0)\n    return r, len(ys)",
    ),
    (
        "return of a constant for another list",
        Lang::Python,
        "def f(xs, ys, k):\n    for x in xs:\n        if k > 2:\n            return True\n    return False\ndef g(xs, ys, k):\n    for y in ys:\n        if k > 2:\n            return True\n    return False",
    ),
    (
        "raise for another list",
        Lang::Python,
        "def f(xs, ys, k):\n    for x in xs:\n        raise ValueError(k)\n    return len(ys)\ndef g(xs, ys, k):\n    for y in ys:\n        raise ValueError(k)\n    return len(ys)",
    ),
    (
        "constant dict entries for another list",
        Lang::Python,
        "def f(xs, ys, k):\n    d = {}\n    for x in xs:\n        d[k] = 1\n    return d, len(ys)\ndef g(xs, ys, k):\n    d = {}\n    for y in ys:\n        d[k] = 1\n    return d, len(ys)",
    ),
    (
        "flag and break over another list",
        Lang::Python,
        "def f(xs, ys, k):\n    found = False\n    for x in xs:\n        if k > 2:\n            found = True\n            break\n    return found, len(ys)\ndef g(xs, ys, k):\n    found = False\n    for y in ys:\n        if k > 2:\n            found = True\n            break\n    return found, len(ys)",
    ),
    (
        "count of nested loops",
        Lang::Python,
        "def f(xs, ys):\n    s = 0\n    for x in xs:\n        for y in ys:\n            s += 1\n    return s\ndef g(xs, ys):\n    s = 0\n    for y in ys:\n        s += 1\n    return s",
    ),
    (
        "count of another range",
        Lang::Python,
        "def f(a, b):\n    n = 0\n    for i in range(a):\n        n += 2\n    return n + b\ndef g(a, b):\n    n = 0\n    for i in range(b):\n        n += 2\n    return n + b",
    ),
    (
        "C count to another bound",
        Lang::C,
        "int f(int *a, int n, int *b, int m) { int c = 0; for (int i = 0; i < n; i++) c++; return c + m; }
         int g(int *a, int n, int *b, int m) { int c = 0; for (int i = 0; i < m; i++) c++; return c + m; }",
    ),
    (
        "Java count of another list",
        Lang::Java,
        "class T { int f(int[] xs, int[] ys) { int n = 0; for (int x : xs) { n++; } return n + ys.length; }
         int g(int[] xs, int[] ys) { int n = 0; for (int y : ys) { n++; } return n + ys.length; } }",
    ),
    (
        "last value and its start",
        Lang::Python,
        "def f(xs):\n    last = None\n    for x in xs:\n        last = x\n    return last\ndef g(xs):\n    last = 0\n    for x in xs:\n        last = x\n    return last",
    ),
    (
        "assignment in a loop that may not run",
        Lang::Python,
        "def f(xs):\n    last = 0\n    for x in xs:\n        last = 5\n    return last\ndef g(xs):\n    return 5",
    ),
    (
        "recurrence over another list",
        Lang::Python,
        "def f(xs, ys):\n    n = 1\n    for x in xs:\n        n = n * 2 + 1\n    return n + len(ys)\ndef g(xs, ys):\n    n = 1\n    for y in ys:\n        n = n * 2 + 1\n    return n + len(ys)",
    ),
    (
        "toggle over another list",
        Lang::Python,
        "def f(xs, ys):\n    n = False\n    for x in xs:\n        n = not n\n    return n, len(ys)\ndef g(xs, ys):\n    n = False\n    for y in ys:\n        n = not n\n    return n, len(ys)",
    ),
    (
        "inner range of nested loops",
        Lang::Python,
        "def f(M, r, c):\n    for i in range(r):\n        for j in range(c):\n            if M[i]:\n                return False\n    return True\ndef g(M, r, c):\n    for i in range(r):\n        for j in range(c + 1):\n            if M[i]:\n                return False\n    return True",
    ),
    (
        "repeated effect in a Go range",
        Lang::Go,
        "package p
         func f(b *B, c *C) { for i := 0; b.Loop(); i++ { b.StopTimer(); image := getImage(i, c); b.StartTimer(); getAndCheckMeta(c, image) } }
         func g(b *B, c *C) { for i := 0; b.Loop(); i++ { b.StopTimer(); image := getImage(i, c); b.StartTimer(); for range 10 { getAndCheckMeta(c, image) } } }",
    ),
];

pub(super) const EQUAL: &[Pair] = &[
    (
        "count and length of a comprehension",
        Lang::Python,
        "def f(xs, ys):\n    n = 0\n    for x in xs:\n        n += 1\n    return n + 5\ndef g(xs, ys):\n    return len([x for x in xs]) + 5",
    ),
    (
        "count by index",
        Lang::Python,
        "def f(xs, ys):\n    n = 0\n    for x in xs:\n        n += 1\n    return n + 5\ndef g(xs, ys):\n    n = 0\n    for i in range(len(xs)):\n        n += 1\n    return n + 5",
    ),
    (
        "count and sum of ones",
        Lang::Python,
        "def f(xs, ys):\n    n = 0\n    for x in xs:\n        n += 1\n    return n + 5\ndef g(xs, ys):\n    return sum(1 for x in xs) + 5",
    ),
    (
        "count under a condition",
        Lang::Python,
        "def f(xs, ys):\n    n = 0\n    for x in xs:\n        if x > 2:\n            n += 1\n    return n + 5\ndef g(xs, ys):\n    return sum(1 for x in xs if x > 2) + 5",
    ),
    (
        "constant builder and comprehension",
        Lang::Python,
        "def f(xs, ys):\n    r = []\n    for x in xs:\n        r.append(0)\n    return r\ndef g(xs, ys):\n    return [0 for x in xs]",
    ),
    (
        "two accumulators",
        Lang::Python,
        "def f(xs):\n    n = 0\n    s = 0\n    for x in xs:\n        s += x\n        n += 1\n    return s / n\ndef g(xs):\n    s = 0\n    n = 0\n    for i in range(len(xs)):\n        n += 1\n        s += xs[i]\n    return s / n",
    ),
    (
        "C count",
        Lang::C,
        "int f(int *a, int n) { int c = 0; for (int i = 0; i < n; i++) c++; return c; }
         int g(int *a, int n) { int c = 0; int i = 0; while (i < n) { c += 1; i++; } return c; }",
    ),
];
