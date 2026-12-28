use super::markup_surfaces::markup_fp;
use super::*;

// Pairs of templates per dialect: `apart` render something different and must never share an
// exact fingerprint; `equal` differ in formatting or spelling only.

struct Dialect {
    path: &'static str,
    lang: Lang,
    wrap: fn(&str) -> String,
}

const JSX: Dialect = Dialect {
    path: "t.jsx",
    lang: Lang::JavaScript,
    wrap: |markup| format!("const View = (p) => <div>{markup}</div>;"),
};
const TSX: Dialect = Dialect {
    path: "t.tsx",
    lang: Lang::TypeScript,
    wrap: JSX.wrap,
};
const VUE: Dialect = Dialect {
    path: "t.vue",
    lang: Lang::Vue,
    wrap: |markup| format!("<template><div>{markup}</div></template>"),
};
const SVELTE: Dialect = Dialect {
    path: "t.svelte",
    lang: Lang::Svelte,
    wrap: |markup| format!("<div>{markup}</div>"),
};
const HTML: Dialect = Dialect {
    path: "t.html",
    lang: Lang::Html,
    wrap: SVELTE.wrap,
};

impl Dialect {
    fn fingerprint(&self, interner: &Interner, markup: &str) -> Vec<u64> {
        markup_fp(interner, self.path, self.lang, &(self.wrap)(markup))
    }

    fn check(&self, apart: &[(&str, &str)], equal: &[(&str, &str)]) {
        let i = Interner::new();
        let same = |(a, b): &&(&str, &str)| self.fingerprint(&i, a) == self.fingerprint(&i, b);
        let merged = apart.iter().filter(same).collect::<Vec<_>>();
        let split = equal.iter().filter(|pair| !same(pair)).collect::<Vec<_>>();
        assert!(
            merged.is_empty() && split.is_empty(),
            "{}:\nmust stay apart: {merged:#?}\nmust be equal: {split:#?}",
            self.path
        );
    }
}

#[test]
fn jsx_controls_carry_their_condition_or_iterable() {
    let apart = [
        ("{p.a && <b>x</b>}", "{!p.a && <b>x</b>}"),
        ("{p.a && <b>x</b>}", "{p.a ? <b>x</b> : null}"),
        ("{p.a ? <b/> : <i/>}", "{p.b ? <b/> : <i/>}"),
        ("{p.a ? <b/> : <i/>}", "{p.a && <><b/><i/></>}"),
        ("{p.a ? <b/> : 'x'}", "{p.a ? <b/> : 'y'}"),
        (
            "{p.a ? <b/> : p.b ? <i/> : <u/>}",
            "{p.a ? <b/> : p.c ? <i/> : <u/>}",
        ),
        (
            "{(p.a ? p.b : p.c) ? <b/> : 'x'}",
            "{p.a ? p.b : p.c ? <b/> : 'x'}",
        ),
        ("{f((p.a, p.b), <b/>)}", "{f(p.a, p.b, <b/>)}"),
        ("{((p.a: any)) ? <b/> : 'x'}", "{((p.b: any)) ? <b/> : 'x'}"),
        ("{f(() => ({}), <b/>)}", "{f(() => {}, <b/>)}"),
        ("{p.on.map(x => <b/>)}", "{p.off.map(x => <b/>)}"),
        (
            "{p.on.map(x => <b/>)}",
            "{p.on.filter(x => x.y).map(x => <b/>)}",
        ),
        (
            "{p.on.map((x, i) => <b>{i}</b>)}",
            "{p.on.map((i, x) => <b>{i}</b>)}",
        ),
        (
            "{p.on.map(x => { return x.a ? <b/> : <i/>; })}",
            "{p.on.map(x => { return x.b ? <b/> : <i/>; })}",
        ),
        (
            "{p.on.map(x => { const y = f('a  b'); return <b>{y}</b>; })}",
            "{p.on.map(x => { const y = f('a b'); return <b>{y}</b>; })}",
        ),
    ];
    let equal = [
        (
            "{p.a &&\n  // why\n  (\n    <b>x</b>\n  )}",
            "{p.a && <b>x</b>}",
        ),
        ("{p.a ? (\n <b/>\n) : (\n <i/>\n)}", "{p.a ? <b/> : <i/>}"),
        (
            "{p.on.map((x) => (\n  <b>{x}</b>\n))}",
            "{p.on.map(x => <b>{x}</b>)}",
        ),
        (
            "{p.on.map((x) => {\n  return <b>{x}</b>;\n})}",
            "{p.on.map(x => <b>{x}</b>)}",
        ),
        ("{f(\n  p.a,\n  <b/>,\n)}", "{f(p.a, <b/>)}"),
        ("{p.a ? (\n  <b/>\n) : (\n  'x'\n)}", "{p.a ? <b/> : 'x'}"),
        ("<b id={(\n  p.a || p.b\n)}/>", "<b id={p.a || p.b}/>"),
        (
            "{p.on.map(x => { const y = x.y\n return <b>{y}</b> })}",
            "{p.on.map((x) => { const y = x.y; return (<b>{y}</b>); })}",
        ),
    ];
    JSX.check(&apart, &equal);
    TSX.check(&apart, &equal);
    TSX.check(
        &[],
        &[(
            "{p.on.map((x: Item, i: number) => <b>{x.id}</b>)}",
            "{p.on.map((x, i) => <b>{x.id}</b>)}",
        )],
    );
}

#[test]
fn component_names_and_spreads_are_part_of_the_dom() {
    JSX.check(
        &[
            ("<Select>a</Select>", "<select>a</select>"),
            ("<Ui.Card/>", "<Ui.card/>"),
            ("<p {...p.a}>x</p>", "<p {...p.b}>x</p>"),
            ("<img {...p.a}/>", "<img {...p.b}/>"),
            ("<p id='a' {...p.a}>x</p>", "<p {...p.a} id='a'>x</p>"),
            ("<Row to='/a'/>", "<Row href='/a'/>"),
            ("<p title='{x}'/>", "<p title={x}/>"),
            ("<p>{'{x}'}</p>", "<p>{x}</p>"),
        ],
        &[
            ("<Link to='/a'>x</Link>", "<a href='/a'>x</a>"),
            (
                "<p id='a' title='t' {...p.a}/>",
                "<p title='t' id='a' {...p.a}/>",
            ),
            ("<p id={ p.a  ?  1 : 2 }/>", "<p id={p.a ? 1 : 2}/>"),
        ],
    );
    let i = Interner::new();
    for dialect in [VUE, SVELTE] {
        assert_ne!(
            dialect.fingerprint(&i, "<Button>a</Button>"),
            dialect.fingerprint(&i, "<button>a</button>"),
        );
    }
}

#[test]
fn svelte_blocks_carry_their_header_and_branches() {
    SVELTE.check(
        &[
            ("{#if a}<b>x</b>{/if}", "{#if !a}<b>x</b>{/if}"),
            ("{#if a}<b>x</b>{/if}", "{#if a}{:else}<b>x</b>{/if}"),
            (
                "{#if a}<b/>{:else if b}<i/>{/if}",
                "{#if a}<b/>{:else if c}<i/>{/if}",
            ),
            ("{#if a}one{/if}", "{#if a}two{/if}"),
            ("{#if a}<b/>{/if}", "{#await a}<b/>{/await}"),
            ("{#each a as x}<b/>{/each}", "{#each b as x}<b/>{/each}"),
            (
                "{#each a as x, i}<b>{i}</b>{/each}",
                "{#each a as i, x}<b>{i}</b>{/each}",
            ),
            ("<b class:on={a}/>", "<b class:on={b}/>"),
            ("<b {...a}/>", "<b {...b}/>"),
            ("<b {userName}/>", "<b {username}/>"),
            ("<b>{f('a  b')}</b>", "<b>{f('a b')}</b>"),
        ],
        &[
            (
                "{#if a}\n  <b>x</b>\n{:else  if  c }\n  y\n{/if}",
                "{#if a}<b>x</b>{:else if c}y{/if}",
            ),
            (
                "{#each a as {id, n} (id)}<b>{n}</b>{/each}",
                "{#each a as { id, n }}<b>{ n }</b>{/each}",
            ),
            ("<b {id}/>", "<b id={id} />"),
            ("<b id=\"{id}\"/>", "<b id={id} />"),
        ],
    );
}

#[test]
fn vue_directives_carry_their_expression() {
    VUE.check(
        &[
            ("<b v-if='a'>x</b>", "<b v-if='b'>x</b>"),
            ("<b v-if='a'>x</b>", "<b v-show='a'>x</b>"),
            ("<b v-if='a'/><i v-else/>", "<b v-if='a'/><i v-if='a'/>"),
            ("<b v-for='x in a'/>", "<b v-for='x in b'/>"),
            ("<b v-html='a'/>", "<b v-html='b'/>"),
            ("<b v-text='a'/>", "<b v-html='a'/>"),
            ("<component :is='a'/>", "<component :is='b'/>"),
            ("<b :href='url'/>", "<b href='url'/>"),
            ("<b :title='{x}'/>", "<b :title='x'/>"),
            ("<b v-bind='a'/>", "<b v-bind='b'/>"),
            (
                "<Card><template #top>x</template></Card>",
                "<Card><template #end>x</template></Card>",
            ),
            ("<b>{{ f('a  b') }}</b>", "<b>{{ f('a b') }}</b>"),
        ],
        &[
            (
                "<b v-for='(x, i) in a' :key='i'/>",
                "<b v-for='(x,i) of a'/>",
            ),
            (
                "<Card><template #top>x</template></Card>",
                "<Card><template v-slot:top>x</template></Card>",
            ),
            ("<b @click='f' ref='r' id='a'/>", "<b id='a'/>"),
            ("<b>{{ a }}</b>", "<b>{{a}}</b>"),
        ],
    );
}

#[test]
fn controls_converge_across_dialects() {
    let i = Interner::new();
    // Without the `<template>` shell, which only Vue has.
    let list = |dialect: Dialect, markup| {
        let wrap = if dialect.path == VUE.path {
            SVELTE.wrap
        } else {
            dialect.wrap
        };
        Dialect { wrap, ..dialect }.fingerprint(&i, markup)
    };
    let svelte = list(SVELTE, "{#each p.xs as x, i (x.id)}<li>row</li>{/each}");
    assert_eq!(
        svelte,
        list(JSX, "{p.xs.map((x, i) => <li key={x.id}>row</li>)}")
    );
    assert_eq!(
        svelte,
        list(VUE, "<li v-for='(x, i) in p.xs' :key='x.id'>row</li>")
    );
    assert_eq!(
        list(
            SVELTE,
            "{#if p.a}<b>x</b>{:else if p.b}<i>y</i>{:else}<u>z</u>{/if}"
        ),
        list(JSX, "{p.a ? <b>x</b> : p.b ? <i>y</i> : <u>z</u>}")
    );
    assert_ne!(
        list(SVELTE, "<b>{x}</b>"),
        list(HTML, "<b>{x}</b>"),
        "braces are text in plain HTML"
    );
}

#[test]
fn whitespace_counts_where_it_renders() {
    HTML.check(
        &[
            ("Read <a>more</a>", "Read<a>more</a>"),
            ("<a>x</a> <a>y</a>", "<a>x</a><a>y</a>"),
            ("<p>a\u{a0}b</p>", "<p>a b</p>"),
            ("<p>a\u{3000}\u{3000}b</p>", "<p>a\u{3000}b</p>"),
            ("<pre>  a</pre>", "<pre>a</pre>"),
            ("<pre>\n\na</pre>", "<pre>\na</pre>"),
            ("<textarea>a </textarea>", "<textarea>a</textarea>"),
            ("<input value=' '>", "<input value=''>"),
            ("<input value='a  b'>", "<input value='a b'>"),
            ("<p>a &lt; b</p>", "<p>a &gt; b</p>"),
        ],
        &[
            ("\n  <p>\n    a\n  </p>\n  <p>b</p>\n", "<p>a</p><p>b</p>"),
            ("Read\n  <a>more</a>", "Read <a>more</a>"),
            ("<b>a</b><!-- c --> <b>b</b>", "<b>a</b> <!-- d --><b>b</b>"),
            ("<pre>\na</pre>", "<pre>a</pre>"),
            ("<i class=' x  y '></i>", "<i class='y x'></i>"),
        ],
    );
    JSX.check(
        &[
            ("Read <a>more</a>", "Read<a>more</a>"),
            ("Read <a>more</a>", "Read\n  <a>more</a>"),
            ("{p.a} {p.b}", "{p.a}{p.b}"),
            ("a&nbsp;b", "a&copy;b"),
        ],
        &[
            ("Read{' '}\n  <a>more</a>", "Read <a>more</a>"),
            ("{p.a}\n  {p.b}", "{p.a}{p.b}"),
            ("{/* c */}<b>x</b>", "<b>x</b>"),
        ],
    );
}

#[test]
fn attributes_keep_what_the_browser_keeps() {
    HTML.check(
        &[
            ("<b id='a' id='b'></b>", "<b id='b' id='a'></b>"),
            ("<b slot='top'></b>", "<b slot='end'></b>"),
            ("<b is='x-a'></b>", "<b is='x-b'></b>"),
            (
                "<b style='background:url(data:image/png;base64,AAAA)'></b>",
                "<b style='background:url(data:image/png;base64,BBBB)'></b>",
            ),
            ("<b style='{{ a }}'></b>", "<b style='{{ b }}'></b>"),
        ],
        &[
            ("<b id='a' id='b'></b>", "<b id='a'></b>"),
            (
                "<b style='color: #fff; margin: 0px'></b>",
                "<b style='margin:0;color:white;'></b>",
            ),
        ],
    );
    SVELTE.check(&[("<b style={a}/>", "<b style={b}/>")], &[]);
}
