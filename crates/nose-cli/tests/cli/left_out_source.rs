//! `exact` counts source that the IL does not hold: markup, conditions of `#if`, defaults, blocks.
use super::outer_names::check;

fn cases(function: &str, pairs: &[(bool, &str, &str)]) -> Vec<(bool, String)> {
    let named = |name: &str, part: &str| function.replace("NAME", name).replace("@@", part);
    pairs
        .iter()
        .map(|(exact, a, b)| (*exact, format!("{}\n{}", named("aa", a), named("bb", b))))
        .collect()
}

#[test]
fn markup_counts_with_its_attributes_and_names() {
    let function = "function NAME(p, k) {\n  const m = go(3);\n  return IR(@@, { width: m, height: 600 });\n}\n";
    let pairs = [
        (false, "<div id=\"x\">H</div>", "<div id=\"y\">H</div>"),
        (false, "<div a={1}>H</div>", "<div a={2}>H</div>"),
        (false, "<div a={p.x}>H</div>", "<div b={p.x}>H</div>"),
        (false, "<div a={p}/>", "<div a={k}/>"),
        (false, "<div>H</div>", "<p>H</p>"),
        (false, "<Foo {...p}/>", "<Foo {...k}/>"),
        (true, "<div a={p.x}>H</div>", "<div a={p.x}>H</div>"),
    ];
    check("markup", "a.jsx", &cases(function, &pairs));
}

#[test]
fn a_condition_of_the_preprocessor_counts() {
    let function = "int NAME(const stat_t *s) {\n#if@@\n    if (block(s->mode)) return 1;\n#endif\n    log(s);\n    return 0;\n}\n";
    let pairs = [
        (false, " P >= 2", " P > 2"),
        (false, " defined(X)", " !defined(X)"),
        (false, " X && Y", " X || Y"),
        (true, " P >= 2", " P >= 2"),
    ];
    check("preprocessor", "a.c", &cases(function, &pairs));
}

#[test]
fn a_default_counts_with_its_sign_and_escapes() {
    let function = "def NAME(p, sep=@@):\n    out = []\n    for x in p:\n        out.append(go(x) + sep)\n    return sep.join(out)\n";
    let pairs = [
        (false, "'\\n'", "'\\t'"),
        (false, "-1", "1"),
        (false, "b'a'", "'a'"),
        (true, "'\\n'", "'\\n'"),
    ];
    check("defaults", "a.py", &cases(function, &pairs));
}

#[test]
fn a_dropped_body_counts_with_its_grouping_and_blocks() {
    let function = "  It NAME(S s) {\n    final D st = new D(s);\n    return new It(s) {\n      protected N next() {\n        for (N n = v(s); n != null; n = v(s)) {\n          s.add(3);\n@@\n        return s.pop();\n      }\n    };\n  }\n";
    let inside = "          s.push(4 + 3 * 2);\n        }";
    let pairs = [
        (false, inside, "        }\n        s.push(4 + 3 * 2);"),
        (false, inside, "          s.push((4 + 3) * 2);\n        }"),
        (true, inside, inside),
    ];
    let cases: Vec<_> = cases(function, &pairs)
        .into_iter()
        .map(|(exact, methods)| (exact, format!("class K {{\n{methods}}}\n")))
        .collect();
    check("dropped_body", "K.java", &cases);
}

#[test]
fn a_character_is_not_a_string() {
    let pairs = [
        (false, "'a'", "\"a\""),
        (false, "'a'", "'b'"),
        (true, "'a'", "'a'"),
    ];
    let c = "int NAME(int c) {\n    return go(@@, c) + 1;\n}\n";
    check("character_c", "a.c", &cases(c, &pairs));
    let java = cases(c, &pairs).into_iter();
    let java: Vec<_> = java
        .map(|(exact, methods)| (exact, format!("class K {{\n{methods}}}\n")))
        .collect();
    check("character_java", "K.java", &java);
}

#[test]
fn the_else_of_a_try_is_outside_its_handlers() {
    let function = "def NAME(t, c):\n    try:\n        t.a()\n@@\n    return t.z(c)\n";
    let after = "    except E:\n        t.b()\n    else:\n        t.c()";
    let pairs = [
        (false, after, "        t.c()\n    except E:\n        t.b()"),
        (true, after, after),
    ];
    check("try_else", "a.py", &cases(function, &pairs));
}
