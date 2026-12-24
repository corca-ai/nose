use super::*;

pub(super) const APART: &[Pair] = &[
    (
        "mirrored comparison of calls",
        Lang::Go,
        "package p\nfunc f(a int, b int) bool { return next(a) > next(b) }\nfunc g(a int, b int) bool { return next(b) < next(a) }",
    ),
    (
        "equality of calls",
        Lang::Python,
        "def f(a, b, log):\n    return log(a) == log(b)\ndef g(a, b, log):\n    return log(b) == log(a)\n",
    ),
    (
        "product of calls",
        Lang::Python,
        "def f(a, b, log):\n    return log(a) * log(b)\ndef g(a, b, log):\n    return log(b) * log(a)\n",
    ),
    (
        "bit mask of calls",
        Lang::C,
        "int f(int a, int b) { return rd(a) | rd(b); }\nint g(int a, int b) { return rd(b) | rd(a); }",
    ),
    (
        "negated equality of calls",
        Lang::C,
        "int f(int a, int b) { return rd(a) != rd(b); }\nint g(int a, int b) { return !(rd(b) == rd(a)); }",
    ),
    (
        "call and the field it changes",
        Lang::C,
        "int f(struct S *s) { return pop(s) > s->n; }\nint g(struct S *s) { return s->n < pop(s); }",
    ),
    (
        "python dict union",
        Lang::Python,
        "def f(a, b, c):\n    return (a | b) | c\ndef g(a, b, c):\n    return (b | a) | c\n",
    ),
    (
        "ruby array union",
        Lang::Ruby,
        "def f(a, b)\n  (a | b) + [1]\nend\ndef g(a, b)\n  (b | a) + [1]\nend\n",
    ),
    (
        "ruby array intersection",
        Lang::Ruby,
        "def f(a, b)\n  [a & b, 1]\nend\ndef g(a, b)\n  [b & a, 1]\nend\n",
    ),
    (
        "ruby array difference in a sum",
        Lang::Ruby,
        "def f(a, b, c)\n  (a - b) + c\nend\ndef g(a, b, c)\n  c + (a - b)\nend\n",
    ),
    (
        "ruby append in a sum",
        Lang::Ruby,
        "def f(a, x, c)\n  (a << x) + c\nend\ndef g(a, x, c)\n  c + (a << x)\nend\n",
    ),
    (
        "python format in a sum",
        Lang::Python,
        "def f(fmt, a, b):\n    return fmt % a + b\ndef g(fmt, a, b):\n    return b + fmt % a\n",
    ),
];

pub(super) const EQUAL: &[Pair] = &[
    (
        "call and constant",
        Lang::C,
        "int f(int a) { return rd(a) > 3 && rd(a + 1) * 4 != 8; }\nint g(int a) { return 3 < rd(a) && 8 != 4 * rd(a + 1); }",
    ),
    (
        "call and variable",
        Lang::Python,
        "def f(a: int, b: int, h):\n    return h(a) > b + 1\ndef g(a: int, b: int, h):\n    return b + 1 < h(a)\n",
    ),
    (
        "lengths",
        Lang::Python,
        "def f(a, b):\n    return len(a) > len(b)\ndef g(a, b):\n    return len(b) < len(a)\n",
    ),
    (
        "fields",
        Lang::Java,
        "class T { boolean f(P a, P b) { return a.x > b.x && a.y == b.y; } boolean g(P a, P b) { return b.x < a.x && b.y == a.y; } }",
    ),
    (
        "calls in earlier statements",
        Lang::Go,
        "package p\nfunc f(a int, b int) bool { x := next(a); y := next(b); return x > y }\nfunc g(a int, b int) bool { x := next(a); y := next(b); return y < x }",
    ),
    (
        "integer masks",
        Lang::Python,
        "def f(a, b):\n    return (a & 255) | (b << 8)\ndef g(a, b):\n    return (b << 8) | (255 & a)\n",
    ),
    (
        "typed integers",
        Lang::Python,
        "def f(a: int, b: int):\n    return (a | b) + a % 7\ndef g(a: int, b: int):\n    return a % 7 + (b | a)\n",
    ),
    (
        "javascript bits",
        Lang::JavaScript,
        "function f(a, b) { return a | b; }\nfunction g(a, b) { return b | a; }",
    ),
];
