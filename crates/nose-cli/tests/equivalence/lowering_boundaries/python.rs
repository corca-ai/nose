use super::*;

#[test]
fn python_handlers_and_loop_exits_are_kept() {
    assert_lowering_cases(
        Lang::Python,
        &[
            LoweringCase {
                construct: "raised type under a typed handler",
                source: "def f(a):\n    try:\n        raise KeyError(3)\n    except KeyError:\n        a.close()\n        return 7\n",
                same: &["def g(b):\n    try:\n        raise KeyError(3)\n    except KeyError:\n        b.close()\n        return 7\n"],
                different: &["def f(a):\n    try:\n        raise ValueError(3)\n    except KeyError:\n        a.close()\n        return 7\n"],
            },
            LoweringCase {
                construct: "caught type",
                source: "def f(d, k):\n    try:\n        return d[k] * 2 + 1\n    except KeyError:\n        return None\n",
                same: &["def g(m, i):\n    try:\n        return m[i] * 2 + 1\n    except KeyError as missing:\n        return None\n"],
                different: &[
                    "def f(d, k):\n    try:\n        return d[k] * 2 + 1\n    except TypeError:\n        return None\n",
                    "def f(d, k):\n    try:\n        return d[k] * 2 + 1\n    except:\n        return None\n",
                ],
            },
            LoweringCase {
                construct: "separate handlers",
                source: "def f(a):\n    try:\n        a.run(1)\n    except KeyError:\n        a.x(1)\n    except ValueError:\n        a.y(2)\n",
                same: &["def g(b):\n    try:\n        b.run(1)\n    except KeyError:\n        b.x(1)\n    except ValueError:\n        b.y(2)\n"],
                different: &["def f(a):\n    try:\n        a.run(1)\n    except KeyError:\n        a.x(1)\n        a.y(2)\n"],
            },
            LoweringCase {
                construct: "catching everything",
                source: "def f(a):\n    try:\n        a.run(1)\n    except:\n        a.close(2)\n",
                same: &["def g(b):\n    try:\n        b.run(1)\n    except Exception:\n        b.close(2)\n"],
                different: &["def f(a):\n    try:\n        a.run(1)\n    finally:\n        a.close(2)\n"],
            },
        ],
    );
}

#[test]
fn python_names_and_operands_are_kept() {
    assert_lowering_cases(
        Lang::Python,
        &[
            LoweringCase {
                construct: "several indices",
                source: "def f(m, i, j):\n    return m[i, j] * 2 + 1\n",
                same: &["def g(a, x, y):\n    return a[(x, y)] * 2 + 1\n"],
                different: &[
                    "def f(m, i, j):\n    return m[i, i] * 2 + 1\n",
                    "def f(m, i, j):\n    return m[j, i] * 2 + 1\n",
                    "def f(m, i, j):\n    return m[i] * 2 + 1\n",
                    "def f(m, i, j):\n    return m[i,] * 2 + 1\n",
                    "def f(m, i, j):\n    return m[i, :] * 2 + 1\n",
                ],
            },
            LoweringCase {
                construct: "global store",
                source: "X = 0\ndef f(a):\n    global X\n    X = a + 1\n    return X * 2\n",
                same: &["X = 0\ndef g(b):\n    global X\n    X = b + 1\n    return X * 2\n"],
                different: &[
                    "X = 0\ndef f(a):\n    X = a + 1\n    return X * 2\n",
                    "Y = 0\ndef f(a):\n    global Y\n    Y = a + 1\n    return Y * 2\n",
                ],
            },
            LoweringCase {
                construct: "constant rebound through global",
                source: "X = 1\ndef f(a):\n    return a + X\n",
                same: &["def g(b):\n    return b + 1\n"],
                different: &["X = 1\ndef f(a):\n    return a + X\ndef put():\n    global X\n    X = 5\n"],
            },
            LoweringCase {
                construct: "comment before an operand",
                source: "def f(a, b):\n    if (  # guard\n        a > b\n    ):\n        return (  # total\n            a + b\n        )\n    return -b\n",
                same: &["def g(c, d):\n    if c > d:\n        return c + d\n    return -d\n"],
                different: &[
                    "def f(a, b):\n    if (  # guard\n        a < b\n    ):\n        return (  # total\n            a + b\n        )\n    return -b\n",
                    "def f(a, b):\n    if (  # guard\n        a > b\n    ):\n        return (  # total\n            a - b\n        )\n    return -b\n",
                ],
            },
            LoweringCase {
                construct: "value read by a closure or a spread",
                source: "def f(g, a):\n    y = a * 2\n    return g(lambda x: x + y, *y)\n",
                same: &["def h(k, b):\n    z = b * 2\n    return k(lambda w: w + z, *z)\n"],
                different: &[
                    "def f(g, a):\n    y = a * 3\n    return g(lambda x: x + y, *y)\n",
                    "def f(g, a):\n    y = a * 2\n    return g(lambda x: x + y, **y)\n",
                ],
            },
            LoweringCase {
                construct: "literal inside a spread",
                source: "def f(g, a):\n    return g(*range(2)) + a\n",
                same: &["def h(k, b):\n    return k(*range(2)) + b\n"],
                different: &["def f(g, a):\n    return g(*range(3)) + a\n"],
            },
        ],
    );
}

#[test]
fn python_case_patterns_keep_their_parts() {
    assert_lowering_cases(
        Lang::Python,
        &[
            LoweringCase {
                construct: "captured name in a guard",
                source: "def f(n, m):\n    match n:\n        case x if x > 9: return 1\n        case x if x > 3: return 2\n        case _: return 0\n",
                same: &[
                    "def f(n, m):\n    match n:\n        case y if y > 9: return 1\n        case z if z > 3: return 2\n        case _: return 0\n",
                    "def f(n, m):\n    if n > 9: return 1\n    elif n > 3: return 2\n    else: return 0\n",
                ],
                different: &[
                    "def f(n, m):\n    match m:\n        case x if x > 9: return 1\n        case x if x > 3: return 2\n        case _: return 0\n",
                    "def f(n, m):\n    match n:\n        case x if m > 9: return 1\n        case x if x > 3: return 2\n        case _: return 0\n",
                ],
            },
            LoweringCase {
                construct: "captured name after an alternative",
                source: "def f(n, x):\n    match n:\n        case 1 | 2 as x if x > 1: return x * 5\n        case _: return 0\n",
                same: &["def f(n, x):\n    match n:\n        case 1 | 2 as y if y > 1: return y * 5\n        case _: return 0\n"],
                different: &["def f(n, x):\n    match n:\n        case 1 | 2 as y if x > 1: return y * 5\n        case _: return 0\n"],
            },
            LoweringCase {
                construct: "sequence without parentheses",
                source: "def f(n, s):\n    match n:\n        case 1, 2: return s\n        case _: return 0\n",
                same: &["def f(n, s):\n    match n:\n        case (1, 2): return s\n        case _: return 0\n"],
                different: &[
                    "def f(n, s):\n    match n:\n        case 1, 3: return s\n        case _: return 0\n",
                    "def f(n, s):\n    match n:\n        case 1,: return s\n        case _: return 0\n",
                    "def f(n, s):\n    match n:\n        case 1: return s\n        case _: return 0\n",
                ],
            },
            LoweringCase {
                construct: "negative number",
                source: "def f(n, s):\n    match n:\n        case -1 | 2.5: return s\n        case _: return 0\n",
                same: &["def f(n, s):\n    if n == -1 or n == 2.5: return s\n    else: return 0\n"],
                different: &[
                    "def f(n, s):\n    match n:\n        case 1 | 2.5: return s\n        case _: return 0\n",
                    "def f(n, s):\n    match n:\n        case -1 | -2.5: return s\n        case _: return 0\n",
                ],
            },
        ],
    );
}

#[test]
fn python_and_binds_tighter_than_xor() {
    assert_lowering_cases(
        Lang::Python,
        &[
            LoweringCase {
                construct: "& before ^",
                source: "def f(a, b, c, d):\n    return a & b ^ c\n",
                same: &["def f(a, b, c, d):\n    return (a & b) ^ c\n"],
                different: &["def f(a, b, c, d):\n    return a & (b ^ c)\n"],
            },
            LoweringCase {
                construct: "^ before &",
                source: "def f(a, b, c, d):\n    return a ^ b & c | d\n",
                same: &["def f(a, b, c, d):\n    return (a ^ (b & c)) | d\n"],
                different: &["def f(a, b, c, d):\n    return (a ^ b) & c | d\n"],
            },
        ],
    );
}

#[test]
fn python_caught_types_are_values_or_names() {
    let interner = Interner::new();
    let value = |parameters: &str, before: &str, caught: &str| {
        let source = format!(
            "def f({parameters}):\n{before}    try:\n        run(1)\n    except{caught}:\n        return 1\n    return 2\n"
        );
        value_fp(&interner, &source, Lang::Python)
    };
    let caught = |types: &str| value("run, errors, other", "", types);
    let local = |class: &str| value("run", &format!("    E = {class}\n"), " E");

    assert_eq!(caught(" errors"), value("run, kinds, other", "", " kinds"));
    assert_ne!(
        caught(" errors"),
        value("run, other, errors", "", " errors")
    );
    assert_ne!(local("KeyError"), local("ValueError"));

    assert_eq!(caught(" KeyError"), caught(" KeyError as error"));
    assert_eq!(caught("* KeyError"), caught("* KeyError as group"));
    assert_ne!(caught("* KeyError"), caught(" KeyError"));
    assert_ne!(caught("* Exception"), caught(" Exception"));
    assert_ne!(
        caught(" KeyError, ValueError"),
        caught(" KeyError, OSError")
    );
}

#[test]
fn python_sets_are_not_lists() {
    assert_lowering_cases(
        Lang::Python,
        &[
            LoweringCase {
                construct: "value",
                source: "def f(a, b):\n    return {a, b}\n",
                same: &["def g(x, y):\n    return {x, y}\n"],
                different: &["def f(a, b):\n    return [a, b]\n"],
            },
            LoweringCase {
                construct: "length",
                source: "def f(a, b):\n    return len({a, b})\n",
                same: &[],
                different: &["def f(a, b):\n    return len([a, b])\n"],
            },
            LoweringCase {
                construct: "membership",
                source: "def f(a):\n    return a in {1, 2}\n",
                same: &[
                    "def f(a):\n    return a in [1, 2]\n",
                    "def f(a):\n    return a in frozenset({1, 2})\n",
                ],
                different: &["def f(a):\n    return a in {1, 3}\n"],
            },
        ],
    );
}
