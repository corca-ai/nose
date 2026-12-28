# Clone types — what nose covers

The standard clone taxonomy is from Roy, Cordy & Koschke, *"Comparison and evaluation of
code clone detection techniques and tools: A qualitative approach"*, Science of Computer
Programming (2009) — <https://www.sciencedirect.com/science/article/pii/S0167642309000367>.
The four types:

- **Type-1** — identical fragments except whitespace, layout, and comments.
- **Type-2** — syntactically identical except identifiers, literals, and types (plus Type-1
  variations).
- **Type-3** — copied fragments with statements changed, added, or removed (plus Type-2
  variations).
- **Type-4** — fragments that perform the same computation but are implemented by different
  syntactic variants (semantic clones).

This page states what nose does for each — including where it stops. The detection modes are
detector channels, not perfect taxonomy buckets: the default combines `syntax`,
`semantic`, and `near` (the fuzzy Type-3 channel is part of the default). The engine is
described in [architecture](architecture.md).

## Type-1 — fully

Whitespace, layout, and comments never enter the IL, so Type-1 fragments produce identical
fingerprints. They are caught by the same-language `syntax` CPD floor and by the unit
fingerprints.

`semantic` and `near` also retain a narrow whole-source equality floor: admitted
same-language source files with identical bytes can form a `copy-paste` family
even when their individual functions do not reach the reporting surface. This
uses source identity and the ordinary size/line floors, without running the wider
syntax search. Inline suppression excludes a source from this whole-file route.
An existing unit family covering the same complete source lines remains the
preferred boundary. `copy-paste` is a source-copy witness; `exact` remains the
modeled semantic witness. Use `witness=copy-paste` or `witness=exact` to select one.

## Type-2 — identifiers in both channels; types and literals on a two-axis split

- **Identifiers** are alpha-renamed to canonical ids in the normalized unit channels, so
  renamed copies can converge under `semantic` or `near`. A name that is not local, such as
  that of a called function, a member or a type, is part of the behavior, so `semantic` keeps
  it. `near` counts it as some name, like a literal counts as some literal.
- **Types** are not part of the normalized code. `near` ignores them. `semantic` compares them
  apart from the code: when lowering is done, nose records each source token that no part of the
  normalized code stands for, above all types, defaults and `*rest` markers. Units with equal
  code are `exact` only if this record is equal too. Types count within one language only, and
  not in Python, JavaScript, TypeScript and Ruby, which do not use them when the program runs.
  Access modifiers, `throws` clauses and annotations such as `@Override` never count.
  A type also does not count where it adds nothing: it belongs to a parameter that no value
  depends on, lowering has read it (`List<T>` and `Queue<T>` are both sequences), or the compiler
  infers it anyway, as in Java's `int total = 0` within a method that only uses `int`. Where nose
  cannot tell, it counts: `int x = row.today` may convert, so it is not `exact` to using
  `row.today` directly. Two spellings of one type, such as Swift's `[String: Int]` and
  `Dictionary<String, Int>`, count as different. In C and Go, `&x` and `*x` differ from
  `x`; in JavaScript and TypeScript, `new A(x)` differs from `A(x)`.
- **Names from outside** that nose cannot resolve, such as a function from another file, prove
  nothing on their own: `foo` may mean something else elsewhere. Two functions or methods that
  stand directly in the same scope of one file see the same definitions, though. They are
  `exact` if they use the same outer names and are equal otherwise. Because the callee is
  unknown, more is compared here: the order of calls, field and element reads and loops, and
  all source text that lowering otherwise takes for granted, such as the container type of a
  parameter, which can select an overload, or the type in `new Box<T>(x)`. A function that reads an outer
  variable and also calls or changes something stays `similar`, since the call may change the
  variable. So does one whose names depend on its place, such as `__func__`, Ruby's `super` or a
  macro that is redefined in between.
- **Imported names** stand for what the import says, so two files that import the same module
  may use it in `exact` functions. An import relative to the file counts with its place:
  `from .a import go`, `import "./a"` and `use super::a` name the same only in files of the same
  directory (for `..`, of the same parent directory), and `use crate::a` only in one crate.
- **Names of local variables** do not count, unless other code can see them: Python's `locals()`,
  Ruby's `binding`, `eval`, or a macro that turns its argument into text. A local variable has its
  name only within its block, lambda or function; the same name elsewhere stands for something else.
- **Known names** count by what they stand for, so functions of different files and types can be
  `exact`. nose looks a name up as the language does, from the function outwards. In Java, Rust,
  Swift, Go, C, Python and JavaScript it knows imports, constants with a written-out value and
  functions of the same file; such a function stands for its source and what the names in it stand
  for. It also knows Java types by their package, macros of C, and the fields and methods that
  `self` or `this` offers, by their types. In Go and C a name that the file does not define
  belongs to the package or to the included files, and means the same only in one directory. The same holds for a function that the file only declares,
  such as `int f(int);`. A Java `native` method is not known. Where
  a name could be hidden, such as by `use a::*` of a relative path, nose does not know it, and the
  function is `exact` only to others in its scope.
  This rests on two assumptions: the same qualified name or absolute import path is the same thing
  in the whole analyzed tree, also if it holds two versions of a library; and types that are spelled
  the same are the same. Annotations of Java and attributes of Rust are compared with what their
  names are imported from. Those that only inform, such as `@Nullable`, `#[inline]` and `#[test]`,
  do not count, and `@Test` or `@Before` is the same from every test library. A Java method that a
  parent class of another file defines can hide a static import; nose does not see that.
  In Ruby nose knows classes that the file does not define, as names of the language, and calls on
  the object itself within one class; `super`, class variables and `eval` are not known.
- **Definitions change.** If a file sets a variable or defines a macro again between two functions,
  a default value, decorator or macro in them stands for something else, and they are not `exact`.
  A constant or function of the file counts with its declared type, so `K / 2` is not the same for a
  `float64` and an untyped `K`.
- **The end of a Rust value** counts where a block holds the result of a call, and where a lock or a
  borrow of the standard library is used without a variable. A temporary value of another type with
  a `Drop` of its own may end elsewhere in functions that are `exact`.
- **Changed libraries.** `JSON.parse = f` in a file keeps its functions from being `exact` to those of
  others. nose does not see `Object.assign(JSON, ..)` or Python's `globals()["len"] = f`.
- **Numbers of Java.** `return c ? a : b` counts as `if (c) return a; return b`, although the first one
  converts both to one type if one is an `int` and the other a `double`.
- **Tables** such as `const known = new Set(["a", "b"])` count with their contents if the file sets
  them once and never changes them.
- **`await`, `yield` and `try`** count with the place where they stand, like a call: they can
  suspend or leave the function. Whether a function is `async`, a generator or `throws` counts too.
  `near` still matches an async function with its sync twin. `async for`, `async with` and `defer`
  are not modeled and rule out the claim.
- **Names of the language**, such as Python's `isinstance` and `ValueError` or JavaScript's `JSON`,
  mean the same in every file that does nothing but read them. A file that defines or imports the
  name anywhere, or has a `from a import *`, is left out. So is what depends on its place:
  `locals`, `eval`, `__name__`, `require`. Other names from outside mean the same in one scope. In
  Python and JavaScript a class is no such scope, so methods of two classes in one file can be equal
  unless they use `super` or a private name (`self.__a`, `this.#a`). Python's `super` is the same in
  the classes of one file that list the same parents.
- **Python decorators** must be the same on both sides. `@classmethod`, `@staticmethod` and
  `@property` are known everywhere. Any other one can do anything with the function, so it only
  counts as the same if it is spelled the same and its names stand for the same, as above.
- **The same source** in the same scope of one file does the same, even if nose does not model
  every construct in it. In other scopes it does if every name in it is known and stands for the
  same. Two such functions that differ only in their name, in comments and layout, and in the names
  of local variables are `exact`. A local name counts if it also stands in a string or for a field.
  Excluded are functions that stand inside another function, that keep
  state of their own (a C `static` variable that is not `const`, a Python default such as `seen=[]`), or whose meaning
  depends on their place, as above.
- **Literal values** are handled deliberately on two axes. The *behavioral* fingerprint
  RETAINS behavior-defining literals (`0` ≠ `1`, `true` ≠ `false`, distinct strings/floats) —
  different literals are different behavior. The *structural* fingerprint abstracts them to
  their class. So a Type-2 clone that differs only in literal values is matched by
  `--mode near`, but deliberately kept distinct by exact `--mode semantic`.

`--mode syntax` is intentionally the CPD floor: it is excellent for same-language copied
runs that a token detector should catch, including runs that cross function boundaries, but
it is not the renamed/literal-varied Type-2 story by itself. Use the default (which
includes `near`) when renamed or literal-varied copies matter.

The hidden experimental `abstraction` mode narrows one slice of this space for tools:
it starts from low-threshold `near` candidates, then reports only same-language pairs
whose normalized IL differs by exactly one supported literal leaf. The output is a typed
template witness, not a claim that the copies are behavior-equivalent.

## Type-3 — near-duplicate via similarity (the primary use)

Unit pairs are scored by value-graph + shape similarity and structural alignment, and
accepted above a threshold (0.70 by default in `--mode near`). A copy with added/removed/changed
statements scores below 1.0 but above the threshold, so it surfaces as a near-duplicate
family. How much divergence still matches is bounded by the threshold (raise it for tighter
matches, lower it for more recall).

## Type-4 — a modeled subset, not arbitrary equivalence

This is nose's distinguishing capability, but it is **bounded, not total** — arbitrary
semantic equivalence is undecidable. nose converges the equivalence classes its IL, value
graph, and canonicalizations actually model:

- loop ↔ `reduce`/`sum` ↔ comprehension ↔ proof-backed `.append`/`.map` builder loop;
  nested list builders ↔ Python multi-clause comprehensions ↔ proven flat-map
  surfaces; inner method chains such as `xs.map(...)` require nested element
  collection proof before they enter exact matching; an `any`/`all` loop ↔ the
  functional form; pure aggregate consumers over flat-map streams ↔ nested
  reduction loops; a `reduce`-lambda min/max ↔ `max`/`min`;
  `len([… if p]) ↔ Σ(p?1:0)`; a dict-building loop `d={}; for x: d[k]=v` ↔ the dict
  comprehension `{k: v for x in xs}`;
- literal map-default lookup through proven map/key/fallback coordinates, including
  Python `dict.get(key, fallback)` and Ruby literal `Hash#fetch(key, fallback)` or
  zero-arg pure fallback blocks such as `Hash#fetch(key) { fallback }`, plus Python
  sibling-module `from module import LOOKUP` literal bindings, Java static imports from
  class `Map.of` fields, and Rust `use` imports of const entry arrays consumed by
  `HashMap::from`/`BTreeMap::from` when the provider binding is unique, immutable, and
  unambiguous;
- `filter q (filter p) ↔ filter (p∧q)` (and the filtered comprehension / `.filter().filter()`
  chain / filtered builder loop), plus the direct Rust `filter_map` / guarded-builder slice
  where `None` means absence and emitted falsey values remain values;
- guard-clause ↔ nested-if, ternary ↔ early-return, min/max and proof-backed integer clamp
  idioms, commutativity +
  associativity (AC-canonical operands), distribution `a·c + b·c ≡ (a+b)·c` (numeric),
  `a − b ≡ a + (−b)`, De Morgan, short-circuit `and`/`or`;
- the same algorithm written in a **different language** when the relevant API
  contracts and receiver domains are proven (for example Rust
  `it.iter().filter(p).sum()` ↔ Python `sum(x for x in xs if p)` under a collection
  proof).

For the classes it captures, equal fingerprint -> equal behavior is the design invariant:
guarded by the hidden `nose verify` oracle, regression tests, and Lean obligations for the
core canonicalizations, but not a per-run or whole-pipeline proof. See
[normalization](normalization.md) for the full pass list.

### What nose does *not* do (no overclaim)

- **Different algorithms with the same result** — e.g. bubble sort vs quicksort, or two
  different primality tests — are **not** recognized. Only the modeled transformations
  converge; nose does not search for arbitrary input/output equivalence.
- **General collection flattening** — depth-parameterized flattening such as
  `Array.prototype.flat(depth)` is not canonicalized. The modeled flattening is the
  one-level flat-map shape (`FlatMap[A, λa. Map[B, λb. e]]`) used by Python multi-clause
  comprehensions, proof-backed JS `.flatMap`, and equivalent nested builder loops.
- **Name-only library semantics** are not accepted. A method named `map`, `then`,
  `collect`, or `contains` is exact only when the language, symbol/receiver,
  shadowing/import, arity, and effect/demand obligations for that API are proven.
- **Unproven method calls share an opaque identity keyed by the method name.** An
  unresolved `obj.foo(x)` is modeled as one opaque operation keyed by `foo`, so two
  callers of same-named methods whose `foo` bodies differ, but where nose cannot resolve
  which is called, converge. Receivers that are parameters with different declared types
  stay apart; for other receivers this needs type analysis that the value model lacks. A consequence: a behavior-changing
  decorator on a method (`@cached`, `@retry`) is invisible to its callers' fingerprints
  (the decorator is dropped in lowering and the call is name-keyed) — see
  [experiments §CG](experiments.md). Free-function calls do NOT share this hazard:
  decorated function definitions fail closed (no `DirectFunction` evidence).
- **Recursion ↔ iteration** is partially modeled — a bounded subset converges (see
  [normalization](normalization.md)); general recursion↔iteration remains out of scope.
- The behavioral *proof* (`nose verify`) covers only interpretable (≈ pure) units; detection
  itself runs on every unit via the fingerprint, but pairs outside that interpretable slice
  carry no per-pair behavioral proof. `nose verify` prints how many units
  that is, as [benchmark](benchmark.md) explains.
- Type-4 coverage is a **growing set of modeled equivalences**, not a guarantee about any
  given pair of semantically-equal fragments.
- **JS loose equality is fail-closed outside the null-ish contract**: `a == b` over
  non-null operands does not merge with `a === b`, because the value model does not
  implement JS coercions such as `false == 0`, `"0" == 0`, or `[] == 0`. Loose
  equality still converges with the same loose surface, including symmetric operand
  order. Null-ish checks are handled precisely — `x == null` remains the modeled
  nullish check that can converge with `x ?? d`, while `x === null` never merges
  with `x == null` / `x ?? d`, and `null` and `undefined` spellings stay distinct
  in strict checks.
- **JS `instanceof` is exact-closed rather than equality-modeled**: `x instanceof C`
  and `!(x instanceof C)` can converge with the same membership surface, but they
  do not merge with `x === C` or `x !== C`. The value model does not attempt to
  prove prototype-chain type membership equivalent to other predicates.
- **JS-family relational comparisons need numeric proof**: untyped `<`, `<=`, `>`,
  and `>=` stay exact-closed because JS compares two strings lexicographically but
  otherwise coerces toward numeric comparison (`"2" < "10"` differs from `2 < 10`).
  Scalar/literal/operator-proven numeric TypeScript comparisons still use the
  primitive comparison laws. TypeScript `number[]` callback or loop elements are
  not yet treated as numeric proof, so those higher-order relational predicates
  stay closed until element-domain facts are modeled. Negated order comparisons
  such as `!(a < b)` and branch-swapped order conditionals lower to the apparent
  dual (`a >= b`) only with integer-domain proof, because `NaN` makes the two differ.
  Numeric clamp bound-order facts additionally require asserted `Guard(BoundOrder)`
  evidence anchored to the active comparison; parameter names are not proof.
- **Float-sensitive min/max APIs stay exact-closed**: the modeled Min/Max value
  nodes represent integer/ternary selection idioms. JS-family `Math.min`/`Math.max`
  and Go `math.Min`/`math.Max` return `NaN` if any argument is `NaN`; Java
  `Math.min`/`Math.max` lower only with unshadowed `Math` plus integer-domain
  proof for their value arguments. Free `min`/`max` lowering needs integer-domain
  proof before it can use the modeled Min/Max node. A ternary over an operand that is
  proven to be a float stays a plain selection, because `a < b ? a : b` and
  `b < a ? b : a` differ for `NaN`.
- **Float-sensitive abs APIs stay exact-closed**: JS-family `Math.abs` and Go
  `math.Abs` differ from ternary absolute-value idioms on signed zero; Java
  `Math.abs` likewise lowers only with unshadowed `Math` plus integer-domain
  proof. Python free `abs(...)` and sign-test ternary absolute-value idioms also
  need integer-domain proof before they use the modeled Abs node. Float overloads
  need a signed-zero-aware numeric model before entering exact matching.
- Sub-function semantic coverage is intentionally bounded. nose extracts whole control-flow
  blocks plus a fixed catalog of **exact-safe** fragments — direct return/throw expressions,
  simple conditional return/throw/effect guards, bounded ForEach append/index-assign effect
  loops, short local-temp chains that feed one such effect, and Java fixed-`this` self-field
  bodies — never arbitrary statement windows with unmodeled free-variable, live-out,
  receiver-overload, or effect boundaries. Effect order is significant: swapping appends/emits
  on one execution path is a behavior change, not a Type-4 clone. The full grammar of admitted
  fragment shapes is in [fragment-contracts](fragment-contracts.md).

The bounded same-unit route is deliberately separate from that exact-fragment catalog. It may
surface two disjoint, concrete subtrees in one enclosing unit as a `near` refactoring candidate
when their control/effect roles and value-hole mapping agree. Its `bounded-window` witness does
not assert behavior equality, does not set exact-fragment metadata, and never reports the whole
enclosing unit in place of the two actionable spans. See [bounded same-unit
windows](bounded-same-unit-windows-832.md) for the full boundary.

Exact fragment proof is not the same thing as user-facing refactorability. Fragment
locations carry stable proof metadata explaining why a region is exact-safe, but product
placement — which surface a family lands on — is decided separately. See
[fragment-contracts](fragment-contracts.md) for the exact-fragment contract; the stable
output field names and curation tiers are documented under the
[query-JSON](query-json.md) contract.

## Declarative languages (CSS / HTML) — the taxonomy on a different denotation

The taxonomy above is for imperative code, where Type-4 means *same computation*. For
declarative languages it is re-based on the right denotation: **CSS** equivalence is
*same computed style*, **HTML markup** equivalence is *same rendered DOM*. These ride the
same channels but a declarative-specific fingerprint, dispatched by unit-root kind rather
than the value graph. The fingerprints, value canonicalization, cascade rules, and the
out-of-scope list live in [languages](languages.md); the taxonomy mapping is:

- **Type-1/2/3** behave as elsewhere: identical/whitespace-varied blocks converge; the
  `near` channel scores *structural* similarity with leaf values (text, CSS values)
  abstracted, so "the same repeated component shell or rule shape with different content"
  surfaces as a near family — the highest-value declarative clone.
- **Type-4 analog (the exact `semantic` channel)** is *computed-equivalence*, not textual
  identity: a CSS declaration block duplicated under different selectors is one exact
  family even when values are spelled differently, and two markup blocks that render the
  same DOM are one exact family. The canonicalization and cascade rules that keep this
  sound — and where it deliberately refuses to merge — are in
  [languages › declarative CSS](languages.md#declarative-languages-css) and [HTML markup](languages.md#declarative-languages-html-markup).

**Soundness** is by construction plus adversarial batteries (the mechanism, value
canonicalization, and cascade rules are in the [languages](languages.md) links above); the
taxonomy-relevant consequence is that the CSS, HTML, and imperative fingerprints are
domain-disjoint, so the language-blind exact channel can never merge across them. What
declarative detection does **not** do — SCSS/Less, cross-file `var()` resolution, full
Svelte block grammar — is in [languages › cross-dialect markup](languages.md#cross-dialect-markup-htmlvuesveltejsxtsx).

## Detection modes, and cross-language

Each type maps to a detection channel by evidence surface: **Type-1 and token-level
copy floors → `syntax`**, identifier/type-normalized **Type-2 → `semantic` or `near`**,
literal-varied Type-2 and **Type-3 → `near`** (fuzzy; the threshold rides on the mode,
`near:0.70` by default), and exact **Type-4 → `semantic`**. The experimental
`abstraction[:T]` mode is a weak family-wide witness layer over a narrow `near` subset;
it does not feed `semantic` or `verify`. The default is `syntax,semantic,near`; see
[usage → Detection modes](usage.md#detection-modes) for the full table and how to compose channels.

The taxonomy is usually stated within a single language; because every language lowers to
one shared IL, nose applies Type-1–4 **across languages** as well — though in practice
rarely, since cross-language fragments seldom converge to the same fingerprint.
