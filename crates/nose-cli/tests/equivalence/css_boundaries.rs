use super::css_surfaces::css_fp;
use super::*;

// Pairs of rules: `apart` compute different styles and must never share an exact
// fingerprint; `equal` compute the same style in another spelling.

fn check(apart: &[(&str, &str)], equal: &[(&str, &str)]) {
    let i = Interner::new();
    let same = |(a, b): &&(&str, &str)| css_fp(&i, a) == css_fp(&i, b);
    let merged = apart.iter().filter(same).collect::<Vec<_>>();
    let split = equal.iter().filter(|pair| !same(pair)).collect::<Vec<_>>();
    assert!(
        merged.is_empty() && split.is_empty(),
        "must stay apart: {merged:#?}\nmust be equal: {split:#?}",
    );
}

/// The declarations of a rule, each pair in `.x { … }`.
fn check_declarations(apart: &[(&str, &str)], equal: &[(&str, &str)]) {
    let rule = |declarations: &str| format!(".x {{ {declarations} }}");
    let rules = |pairs: &[(&str, &str)]| {
        let pairs = pairs.iter().map(|(a, b)| (rule(a), rule(b)));
        pairs.collect::<Vec<_>>()
    };
    let (apart, equal) = (rules(apart), rules(equal));
    let borrow = |pairs: &[(String, String)]| -> Vec<(&'static str, &'static str)> {
        let leak = |text: &String| -> &'static str { text.clone().leak() };
        pairs.iter().map(|(a, b)| (leak(a), leak(b))).collect()
    };
    check(&borrow(&apart), &borrow(&equal));
}

#[test]
fn important_declarations_win_the_cascade() {
    check_declarations(
        &[
            ("color: red !important; color: blue", "color: blue"),
            ("color: red !important", "color: red"),
        ],
        &[
            (
                "color: red !important; color: blue",
                "color: red !important",
            ),
            (
                "color: blue; color: red !important",
                "color: red !important",
            ),
            (
                "margin: 0 !important; margin-top: 1px",
                "margin-top: 1px; margin: 0 0 0 0 !important",
            ),
        ],
    );
}

#[test]
fn order_counts_for_properties_with_a_common_longhand() {
    let overlapping = [
        ("border-top: 1px solid red", "border-color: blue"),
        ("font: 12px a", "line-height: 2"),
        ("inset: 0", "top: 1px"),
        ("flex-flow: row wrap", "flex-direction: column"),
        ("gap: 1px", "row-gap: 2px"),
        ("grid-area: a", "grid-row: 1"),
        ("border-radius: 0", "border-top-left-radius: 1px"),
        ("columns: 2", "column-count: 3"),
        ("place-items: center", "align-items: end"),
        ("margin-inline: 0", "margin-left: 1px"),
        ("all: unset", "color: red"),
        ("-webkit-transform: none", "transform: scale(2)"),
        ("-webkit-mask: none", "mask: url(a)"),
        ("@apply px-4", "padding: 0"),
    ];
    let independent = [
        ("border-top: 0", "border-bottom: 0"),
        ("margin-top: 0", "margin-bottom: 1px"),
        ("-webkit-transform: none", "transform: none"),
        ("--a: 1", "--a-b: 2"),
    ];
    let swapped = |pairs: &[(&str, &str)]| {
        let leak = |text: String| -> &'static str { text.leak() };
        let swap = |(a, b): &(&str, &str)| {
            (
                leak(format!("{a}; {b}; width: 1em")),
                leak(format!("width: 1em; {b}; {a}")),
            )
        };
        pairs.iter().map(swap).collect::<Vec<_>>()
    };
    check_declarations(&swapped(&overlapping), &swapped(&independent));
    // The order of other declarations stays free beside such a pair.
    check_declarations(
        &[],
        &[(
            "margin: 0; margin-top: 1px; color: red; width: 1em",
            "width: 1em; margin: 0; color: red; margin-top: 1px",
        )],
    );
}

#[test]
fn declarations_belong_to_their_nested_rule() {
    check(
        &[
            (
                "@media (width > 1px) { .menu { display: none } .open { display: block } }",
                "@media (width > 1px) { .menu { display: block } .open { display: none } }",
            ),
            (
                "@media print { .a { color: red } .a:hover { color: blue } }",
                "@media print { .a { color: red } .b:hover { color: blue } }",
            ),
            (
                "@media print { .a .b { color: red } .c { color: blue } }",
                "@media print { .a.b { color: red } .c { color: blue } }",
            ),
            (
                "@keyframes in { from { opacity: 0 } to { opacity: 1 } }",
                "@keyframes in { from { opacity: 1 } to { opacity: 0 } }",
            ),
            (
                "@keyframes in { 0%, 50% { opacity: 0 } }",
                "@keyframes in { 0%, 60% { opacity: 0 } }",
            ),
            (
                ".a { color: red; &:hover { color: blue } }",
                ".a { color: red; &:focus { color: blue } }",
            ),
            ("@page :first { margin: 0 }", "@page :left { margin: 0 }"),
            (
                "@property --x { syntax: '*'; inherits: false }",
                "@property --y { syntax: '*'; inherits: false }",
            ),
            (
                ".a { @media print { color: red } @media screen { color: blue } }",
                ".a { @media print { color: blue } @media screen { color: red } }",
            ),
        ],
        &[
            (
                "@media print { .a { color: red; width: 1px } }",
                "@media print { .b > p { width: 1px; color: #f00 } }",
            ),
            (
                "@media print { .a { color: red } .a:hover { color: blue } }",
                "@media print { .b { color: red } .b:hover { color: blue } }",
            ),
            (
                "@media print { .a > p, .b:is( i , b ) { color: red } .a p { color: blue } }",
                "@media print { .a>p,.b:is(i,b) { color: red } .a p { color: blue } }",
            ),
            (
                ".a { @at-root (with: media) { color: red } }",
                ".a { @at-root (with:media) { color: red } }",
            ),
        ],
    );
}

#[test]
fn value_tokens_keep_what_the_browser_reads() {
    check_declarations(
        &[
            ("background-size: 10px, 20px", "background-size: 10px 20px"),
            ("content: 'a   b'", "content: 'a b'"),
            ("content: '\u{a0}'", "content: ' '"),
            ("background: url(\"a  b\")", "background: url(\"a b\")"),
            ("src: url('\"x\"')", "src: url(\"x\")"),
            ("@apply px-4 py-2", "@apply hidden absolute"),
            ("@apply a; @apply b", "@apply b"),
            (
                "tab-size: --value(--t-*); tab-size: --value(integer)",
                "tab-size: --value(integer)",
            ),
            ("flex: 1 0px", "flex: 1 0"),
            ("--Foo: 1", "--foo: 1"),
            ("animation-name: Tan", "animation-name: tan"),
            ("animation-name: aqua", "animation-name: cyan"),
            ("z-index: 1.0", "z-index: 1"),
            ("grid-area: 1 / 2", "grid-area: 1 2"),
        ],
        &[
            ("transition: a 1s , b 2s", "transition: a 1s,b 2s"),
            ("font: 12px/1.5 a", "font: 12px / 1.5 a"),
            ("color: red /* why */", "color: red"),
            (
                "box-shadow: 0px 0 1.0px White, 0 0 red",
                "box-shadow: 0 0 1px #fff, 0 0 #f00",
            ),
            ("flex: 1 1 0px", "flex: 1 1 0"),
            ("fill: Tan", "fill: #d2b48c"),
            ("@apply  px-4   py-2", "@apply px-4 py-2"),
            ("background: url( 'x' )", "background: url(x)"),
        ],
    );
}

#[test]
fn conditions_keep_their_nesting_and_commas() {
    let supports = |condition: &str| -> &'static str {
        format!("@supports {condition} {{ .a {{ color: red }} }}").leak()
    };
    let media = |condition: &str| -> &'static str {
        format!("@media {condition} {{ .a {{ color: red }} }}").leak()
    };
    check(
        &[
            (
                supports("(a: b) and (not ((c: d) and (e: f)))"),
                supports("(not ((c: d) and (a: b) and (e: f)))"),
            ),
            (media("screen, print"), media("screen and (color)")),
        ],
        &[
            (
                supports("(a: b) and (not ((c: d) and (e: f)))"),
                supports("(not ((c: d) and (e: f))) and (a: b)"),
            ),
            (media("screen, print"), media("print,screen")),
            (media("/* c */ screen"), media("screen")),
        ],
    );
}
