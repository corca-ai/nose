# Languages

nose parses each language with tree-sitter and lowers it into one shared IL, so
clones are found *across* languages, not just within one. The lowering machinery is
described in [architecture](architecture.md).

The current language frontends are builtin code. The direction is for both
builtin and external languages to enter through the same pack extension
boundary described in [semantic-kernel](semantic-kernel.md), while keeping exact
semantic matching fail-closed unless the required facts and contracts are present.

> **Markdown prose** is handled by a separate engine, not this IL: `nose query` reports
> same-language near-duplicate *prose* via a character-n-gram pipeline (prose is not code),
> as one of its domains. See [markdown-duplication](markdown-duplication.md).

## Supported languages

Nine **imperative** base languages, each with its own CST→IL lowering module tree
(JavaScript and TypeScript share one path):

| language | extensions |
|---|---|
| Python | `.py`, `.pyi` |
| JavaScript | `.js`, `.jsx`, `.mjs`, `.cjs` |
| TypeScript | `.ts`, `.tsx`, `.mts`, `.cts` |
| Go | `.go` |
| Rust | `.rs` |
| Java | `.java` |
| C | `.c`, `.h` |
| Ruby | `.rb` |
| Swift | `.swift` |

`.h` files are treated as C headers unless their source strongly indicates unsupported C++
(`namespace`, `template`, `class`, `std::`, or access specifiers after comments/strings are
ignored); those are skipped rather than parsed as C.

JSX and TSX are handled by the JavaScript/TypeScript lowering path (the type syntax is
erased during [normalization](normalization.md)). Their **JSX markup** is lowered into
the shared declarative markup IL (below), not an imperative call tree — so a React
component's markup is clone-matched against HTML/Vue/Svelte markup (see
[cross-dialect markup](#cross-dialect-markup-htmlvuesveltejsxtsx)).

## Unit-origin facets

Every clone still has a coarse detector boundary (`Function`, `Method`, `Class`, or
`Block`), but some frontends now attach optional **unit-origin facets** that keep source
domain, body shape, region, and embedded-container facts separate from that boundary. This
prevents one syntactic decomposition from dominating the hint: for example, Swift
`protocol`, Java `interface`, Rust `trait`, and TypeScript `interface` units may still use
the `Class` boundary for detection while reporting `type-contract` /
`declaration-only`, so they render as shared API contracts rather than inheritance advice.
Swift implementation-type facets count reusable bodies from methods and computed
properties, while protocol property/function requirements remain declaration-only.

The same facet model marks CSS rules as `style` / `declarative-denotation`, HTML/JSX/Vue/
Svelte elements as `markup`, JSX fragments as `markup-fragment`, and Vue/Svelte `<style>`
or markup regions with their container (`vue-sfc` or `svelte-component`). Markup evidence
flags are source-surface facts: component-cased JSX tags carry `component-tag`, dynamic
rendered attributes carry `bound-attributes`, and only rendered static attributes carry
`static-attrs-only`. Unknown origin is normal; it falls back to the legacy hint and never
changes actionability, baselines, family ids, or structured ignores. Machine consumers can
read the additive `locations[].origin` object in [query-JSON](query-json.md).

## Declarative languages: CSS

| language | extensions |
|---|---|
| CSS | `.css` |

CSS is **declarative**: a rule's meaning is its *computed style*, not imperative
execution. So CSS does not ride the imperative value graph (GVN). Instead each CSS
**rule** is a detection unit whose exact `semantic` fingerprint is the **canonical
computed/declared style** of its declaration block — see
[normalization › declarative (CSS) fingerprint](normalization.md). Two rules are an
exact clone when they compute the same style, so the same duplicated declaration block
under different selectors is one family. Concretely the fingerprint is invariant to:

- **selector** — `.btn { … }` and `.cta { … }` with the same declarations merge;
- **declaration order** — except where it changes the cascade (see below);
- **value spelling** — `#fff` ≡ `#ffffff` ≡ `white` ≡ `rgb(255 255 255)`; `0px` ≡ `0`;
  `margin: 0 0 0 0` ≡ `margin: 0`; trailing-zero/sign noise.

It is deliberately kept apart (no false merge) by:

- **cascade** — a repeated property keeps the last (`color:red; color:blue` ≢ reverse),
  an `!important` declaration beats a later normal one, and two properties that set a
  common longhand cascade by order (`margin:0; margin-top:5px` ≢ reverse, likewise
  `border-top` with `border-color`);
- **at-rule context** — a `@media`-scoped rule never merges with an unconditional one,
  nor `@page :first` with `@page :left`;
- **nesting** — which rule of a `@media` block or step of a `@keyframes` a declaration
  belongs to;
- **names and text** — commas, strings, URLs, custom-property case, and author-chosen names
  that look like colors (`animation-name: tan`);
- **domain disjointness** — a CSS fingerprint can never equal an imperative one, so the
  (language-blind) exact channel cannot merge CSS with code.

Soundness for CSS is **by construction** (the fingerprint *is* the canonical computed
style) plus the connected 19-row/25-hard-negative
[declarative claim matrix](../bench/type4/declarative_claim_matrix.v1.json) (the project's
primary trust mechanism — see [design](design.md)); the value normalizations live in
`nose-normalize::css_value`, each with positive and hard-negative tests. A standalone interpreter oracle (as for the
imperative languages) is redundant for a declarative domain where the fingerprint is the
denotation. Lowering coverage is first-class: the [Raw-node ratio](#coverage-and-adding-a-language)
for CSS distinguishes computed-style gaps from parser-owned residue. Known PostCSS
bookkeeping surfaces are ignored when they do not affect the computed style, while a
statement among declarations (`@apply px-4`, `@include box`) counts by its text; the current
full-corpus CSS tail is dominated by tree-sitter `ERROR` from generated or malformed
fixtures, left as honest `Raw`.

## Declarative languages: HTML markup

| language | extensions |
|---|---|
| HTML | `.html`, `.htm` (markup) |

HTML markup is also **declarative**: an element's meaning is the **rendered DOM** it
produces. Each `HtmlElement` subtree is a detection unit whose exact `semantic`
fingerprint is the canonical DOM of that subtree (`nose-normalize::html`), so two
markup blocks are an exact clone when they render the same DOM. The fingerprint
normalizes the DOM-insignificant: **attribute order**, **boolean-attribute form**
(`disabled` ≡ `disabled=""`), **`class` token order** (a set), tag/attribute-name case,
and insignificant whitespace. It keeps **tag/structure**, **child order**, **text**, and
**attribute values** distinct, so a content difference never merges. Whitespace counts where
it renders: a space between running text and an inline element (`Read <a>` ≢ `Read<a>`),
no-break and other non-ASCII spaces, everything inside `<pre>` and `<textarea>`, and the
exact text of an attribute value. Indentation around block elements, and a line break
between two inline boxes such as `<img>` and `<button>`, do not count. As with CSS, the
structural `near` channel additionally scores **structure-only** similarity (text and
volatile values abstracted), which is what surfaces "the same repeated component shell
with different content" — the highest-value markup clone. Soundness is by construction
plus the same connected declarative claim matrix; HTML and CSS fingerprints are domain-disjoint from each other
and from imperative code. Real-world markup lowers at a first-class Raw-node ratio (~0.4%;
the rare residue is malformed/generated pages, left as honest `Raw`).

## Embedded `<script>` / `<style>` in HTML / Vue / Svelte

| language | extensions |
|---|---|
| Vue component | `.vue` |
| Svelte component | `.svelte` |

`.html`/`.htm`, `.vue`, and `.svelte` files mix logic, style, and markup. nose lowers
each file into **several regions**, analyzed independently and all sharing the file's
path: `<script>` blocks as JS/TS, `<style>` blocks as CSS, and the markup tree as HTML
(a `.vue`/`.svelte` `<template>` parses as markup too). Region extraction **blanks** the
other bytes (replacing them with spaces while keeping newlines), so reported line numbers
point at the exact lines in the original file; `<script>`/`<style>` *internals* are not
double-counted in the markup tree. Preprocessor `<style lang="scss"|"less"|…>` blocks are
skipped (out of scope). So are `<script>` blocks whose `type` marks data rather than a
program: JSON, import maps, and HTML templates. `lang="tsx"` selects the TSX grammar.

So a helper duplicated across a Svelte component and a TypeScript module — or a
declaration block shared between a component's `<style>` and a plain `.css` file, or a
repeated card across two HTML pages — shows up as one cross-container family (script
cross-container confirmed on real projects in [field-evaluation](field-evaluation.md)).

## Cross-dialect markup (HTML/Vue/Svelte/JSX/TSX)

The five markup dialects render to the same thing — a DOM tree — so nose lowers them all
into the **one** declarative markup IL and clone-matches across them. The same component
written in React, Vue, and Svelte converges. This works because each dialect's frontend
normalizes its idioms into the shared IL:

- **control flow** → an `HtmlControl` wrapper: Vue `v-for`/`v-if`, Svelte
  `{#each}`/`{#if}`, and JSX `.map`/`&&`/ternary all become a `repeat`/`if` control. The
  wrapper is structurally distinct from a plain element, so a loop never exact-merges with
  a single element (sound). It carries **what it repeats over or depends on**, with its
  `else` branches, so two lists over different data, or two different conditions, stay
  distinct on the exact channel. `v-for="(x, i) in xs"`, `{#each xs as x, i}`, and
  `xs.map((x, i) => …)` share one spelling, as do `{#if a}…{:else}…{/if}` and
  `a ? … : …`; `a && …` keeps its own, because it renders a falsy `0`. The `near` channel
  abstracts all of this so the control idioms converge;
- **directives** are classified: events/lifecycle/bookkeeping (`@click`/`v-on:`, `on:`,
  `use:`, `key`, `ref`) are dropped (not rendered); a bound real attribute
  (`:src`/`v-bind:`, Svelte `bind:value`, `v-model`) keeps the rendered attribute name
  with its **expression as the value** — so two different bound expressions, and a bound
  and a literal value, stay distinct on the exact channel. `v-html`, `v-text`, `:is`, slot
  names, `class:name`, and spread attributes are kept the same way;
- **attribute/tag aliases** that render the same DOM are unified: JSX `className`→`class`,
  `htmlFor`→`for`; routing components `router-link`/`<Link>`→`a`, with their `to`→`href`.
  Any other component keeps its name and case, so `<Select>` is not `<select>`;
- **interpolation** (`{x}`, `{{ x }}`) keeps its verbatim text on the exact channel (so
  different expressions never merge) and is abstracted by `node_tag` on the `near` channel
  (so same-shell-different-content components converge — the headline cross-dialect clone);
- `<script>`/`<style>` elements are dropped from the markup tree (analyzed as their own
  regions, above), and inline `style="…"` is computed-canonicalized via the CSS path.

Soundness is preserved end-to-end: a cross-dialect match lands on the exact channel only
when the rendered DOM is genuinely identical (e.g. a static nav link), otherwise on the
structural `near` channel — never a false claim of behavioral equality. See the adversarial
batteries in `crates/nose-cli/tests/equivalence/markup_surfaces.rs` and `markup_controls.rs`.

Out of scope (see [clone-types](clone-types.md)): SCSS/Less/Sass and CSS `var()`
resolution across files. Component composition that differs across dialects (one dialect
extracts a sub-component where another inlines it) is matched at the shared-subtree level,
not whole-component, which is correct.

## Control flow, types and calls in JavaScript, Java, C and Go

These frontends lower a construct to the shared nodes when the IL can express it, keep a
visible mark on the operand when it cannot, and close the unit when neither is possible.

- **`switch`** becomes an if-chain in source order, with `default` last. Grouped labels are
  joined with `or`, and the `break` that ends an arm disappears. JavaScript compares strictly.
  An arm that falls through into the next one, or a `break` that cannot become a branch, closes
  the unit.
- **`do`/`while`** runs its body before the first test, so it stays apart from `while`. C's
  `do { … } while (0)` is its body.
- **Labels**: a jump that names the innermost loop is the plain jump. A jump out of an outer loop
  or a labeled block, and C `goto`, close the unit.
- **Marked operands**: a cast, conversion, type assertion or Java `instanceof` keeps its type;
  `a?.b` stays apart from `a.b`, `f(...xs)` from `f(xs)`, a tagged template from a call, and
  `a[i++]` from `a[++i]`. Two uses of the same form and type still converge, and an update whose
  value nobody reads is the plain assignment. The mark is a one-operand `Field` whose name starts
  with a backslash, which no source field can have.
- **Java exceptions**: `catch` types, `finally`, the implicit `close` of try-with-resources and
  the lock of `synchronized` are part of the unit's behavior.
- **Java constructors**: `new T(…)`, `this(…)` and `super(…)` can match exactly when a
  single-type import or a declaration in scope shows which class `T` is. A same-package,
  `java.lang` or wildcard-imported name does not show that, so it closes the unit.
- **Go** parallel assignment reads every operand before the first write.
- An integer literal with a leading zero is octal, except `08` and `09` forms in JavaScript.
- **Java and C number suffixes** are part of the value: `1L << n` is not `1 << n`, and `x * 0.1f`
  is not `x * 0.1`. Where the code around the literal converts it anyway (`long n = 0L`, `n > 5L`,
  `n += 1L`), `0L` equals `0`.
- **Field names in Go and C literals** are part of the value: `T{a: 1}` is not `T{b: 1}`, and
  `{ .a = 1 }` is not `{ 1 }`.
- The channels that compare shapes ignore these field names and the suffix of an integer.
- **JavaScript `for await`** differs from `for ... of`.

## Coverage and adding a language

Lowering quality is measured by the **Raw-node ratio** — the fraction of CST
nodes that fall through to an opaque `Raw` IL node instead of a real one. Lower
is better. `nose stats` distinguishes genuine **lowering-gap** Raw from by-design
**intentional-boundary** Raw: async/protocol surfaces (`await`, try/`?`, defer, go,
channel operations, select, yield), plus syntax/preprocessor boundaries that must
stay fail-closed (for example Rust `macro_rule_body` and Swift availability checks).
It reports `boundary_raw` and tags each unhandled construct `boundary` or `gap`. On
the current pinned `bench/repos` corpus, after the 2026-06-20 parser-artifact
hygiene/routing pass, `nose stats` reports 45,852,725 IL nodes and 149,276 Raw
nodes (0.326%): 28,444 lowering gaps plus 120,832 intentional boundaries. That
puts fixable lowering-gap Raw at about 0.062% corpus-wide; re-run `nose stats`
for the current figure, with language-specific gaps visible per construct. Check
it per language with:

```sh
nose stats <paths…>
```

An operator that the IL has no node for must not disappear either: `x as u8`, `x?.y`, `a&.b`,
`f(&a)`, `xs[1...]`, `defined?(x)` and Ruby `@x` lower to their operand under a named tag. Equal
code then still matches exactly, and never equals the code without the operator. The same rule
covers a caught exception type, the value of a `break`, and a name that a function assigns but does
not declare: a Python `global` or `nonlocal`, a Swift property used without `self.`, a Rust `static mut`, a Java
field without `this.`, a Go package variable, a C global or `static` local, a variable around a
JavaScript function. A C global whose address is taken and a C function known only by its prototype
keep their names too. Only jumps that the IL cannot follow (labeled exits, Swift `fallthrough`,
`continue` in a loop that tests at its end) stay `Raw`.

A name that a construct binds lowers to an assignment: the variable of `except E as e`, `catch (e)`
and `rescue => e` (when the handler mentions it), the targets of a Python `with … as p`, and the
captures of a Python `case`. Renaming one then makes no difference, and a variable that had the
name before is seen to change.

A high *gap* ratio for a construct (not a by-design boundary) means that construct
isn't lowering to a meaningful IL shape, so clones involving it won't converge. Closing those
gaps is how a language becomes a first-class citizen — for example, the Go
composite-literal/`slice_expression`/`type_assertion` work that took Go from
0.40% to 0.03%, lowering Rust and Python `match` arms to if-chains so
pattern-matched code converges with its conditional equivalent, or the Swift
pattern/key-path/directive/`if case`/ternary/catch/selector/typealias/operator-label work, Ruby
rescue/string/lambda/operator/`case` work, Go type-switch/`iota`/label/goto/fallthrough work,
Go parser-ambiguous generic/index and type-surface cleanup,
TypeScript decorator/static-block work, Python line-continuation, Java declaration/module, Rust
nested constructor-pattern and macro/path/shorthand-pattern/`let`-chain surfaces, JS/TS
object-surface, C type/preprocessor recovery, and CSS extension-surface tranches recorded in
[experiments](experiments.md). The log records the
full sequence of gap closures (Java records, Rust `async` blocks, Go/JS/TS/C/Java/Ruby/Swift
`switch`/`case` shapes, and more); the
convergence-test discipline that keeps each one honest is in [contributing](contributing.md).

For the current pack-based language onboarding contract, see
[semantic-pack architecture](semantic-pack-architecture.md) for the owner rules.

## Source classification and resource errors

A clean C parse takes precedence over C++ lexical hints in `.h` files. Legal C
identifiers such as `namespace` or `class` therefore do not exclude a header.
Excluded artifacts are listed in the query dashboard's `summary.skipped_sources`.
Repeated raw ANSI escape bytes normally identify highlighted-output artifacts.
Rust literals and comments can legitimately contain those bytes, including
expected-output fixtures. Rust source remains analyzable when every sampled ANSI
sequence belongs to an error-free string-literal or comment syntax node; escapes
outside those nodes still identify artifacts. This distinction does not apply to
other language classifiers. Ordinary files incur no additional parse; Rust files
that trigger the ANSI heuristic require a syntax check before classification.
Syntax depth and node-count limits are checked before recursive lowering; an
exceeded limit fails the analysis explicitly. See [architecture](architecture.md#analysis-resource-boundaries).
