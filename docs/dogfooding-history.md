# Dogfooding history

This page preserves the detailed nose-on-nose duplication review trail. The
current gate, current baseline source of truth, and baseline-update workflow
live in [dogfooding](dogfooding.md). This append-only page is retained through
the [historical records index](historical-records.md); its existing headings
remain stable for baseline and source-code citations.

## Original critical review

Goal: honestly assess whether `nose query crates all top=0 --mode near --min-value 40` produces *real* design-level
refactoring opportunities on its own codebase, act on the genuine ones, and record
where the tool is weak. The third-party counterpart is [field evaluation](field-evaluation.md);
the duplication gate that grew out of this lives in [contributing](contributing.md#the-duplication-gate-dogfooding).

Original review scope: the then-production crates only (6 Rust crates, 8-language
frontends). Result at the start of this review: 34 candidate families, ~662 duplicated
lines (the arc below took it to 23 / ~411). The numbers are a dated snapshot of *this*
review pass; re-running on today's larger codebase reports more, since the crates have
since grown.

The duplication gate that grew out of this review is the
[check-duplication script](../scripts/check-duplication.sh): it runs
`nose query crates all top=0 --mode near --min-value 40 --format json` and
compares the default-surface family IDs with
[`scripts/duplication-baseline.json`](../scripts/duplication-baseline.json). Tests are
included in the ratchet so fixture/scaffolding copy-paste stays visible instead of
being policed only by the file-length gate. A family disappearing also requires a
baseline/docs update, so an unrelated removal cannot mask a newly introduced duplicate.

## 2026-06-19 tests-included ratchet baseline snapshot

Reviewed on 2026-06-19 with the current binary and current tree. The production-only
default surface reports 24 substantial families; the tests-included default surface
reports 36. The reviewed default-surface families below are accepted as pre-existing
debt, not as permission to add more. Update the baseline only when the corresponding
family delta is reviewed here.

This is a historical snapshot of the first tests-included ratchet baseline. The exact
current machine baseline is [`scripts/duplication-baseline.json`](../scripts/duplication-baseline.json);
later sections record reviewed deltas from this 36-family state.

`0a5ac734c56c9f54`, `0a5cdb261739af70`, `1267c115f7832175`, `1639812e75927a23`,
`18b10c46c5eef924`, `1dfaba2582163d7c`, `1fc08105c8b5d5c0`, `209fdc39157ececd`,
`28594d5cfe2a2c75`, `3e76e062e630928d`, `4890b7227d416249`, `49cf43940d7ba72c`,
`4ac4a88371e43e72`, `4fcb322e2465279d`, `60806a4da1fcff4f`, `6a34db62d843f27d`,
`6e37683225332c86`, `77d8e8012b2ac08a`, `d723f2396fdd67de`, `84df147de864f719`,
`8d3e36bdd11cf2c0`, `8f9c8cadbe769f47`, `90809d0e27461ac4`, `936f238ab2e0d6b2`,
`98f5617cbcf09658`, `ab38dd94000926e1`, `b527e97155167c1b`, `bf4255f2994b1d65`,
`c5f1969d0a866135`, `c9fe4dc9d9cd14f5`, `d7dea9009200ed08`, `e479623ccf355d32`,
`e633f3912604730d`, `f010e9908081b902`, `f380654d807c1e90`, `f57a5ee0ebbdf114`.

| family | scope | judgment | action |
|---|---|---|---|
| `49cf43940d7ba72c` | mixed | `evidence_with_dependencies` / `evidence` test-support builders repeat across semantics, detect, and normalize; real shared fixture shape, but crossing crate support boundaries. | Track as visible fixture debt; extract only with a deliberate shared evidence-fixture boundary. |
| `7afae0406480a99e` | mixed | `evidence_anchor_span` appears in JS/TS test support and production evidence helpers; tiny same-purpose accessor. | Candidate for a small helper when the evidence APIs are next touched. |
| `9dfc900a8a39f8c9` | production | `source_*_at_node` evidence accessors repeat the same `evidence_at_span` wrapper; this whole-accessor representative leaves the old `c5f1969d0a` inner slice below the default surface. | Accepted as existing local helper debt; not introduced by the query multi-root PR. |
| `1267c115f7832175` | test | method-call IL fixture builders differ by receiver/argument shape but share a large construction skeleton. | Candidate for a fixture builder; keep until it improves readability. |
| `d7dea9009200ed08` | test | receiver-domain fail-closed tests share setup for three distinct evidence-break cases. | Accepted test scaffold; consolidate only around named receiver-domain scenarios. |
| `248e283bde49aaf6` | test | strict-exact receiver/binding-domain tests share evidence setup across detect unit surfaces. | Visible cross-test debt; extract if a common strict-exact receiver fixture emerges. |
| `90809d0e27461ac4` | test | interpreter field-state tests repeat state construction across read/write scenarios. | Candidate for a state-fixture builder when interpreter tests are next reorganized. |
| `8f9c8cadbe769f47` | test | HOF demand and strict-exact lazy receiver tests share library-HOF fixture setup. | Accepted cross-boundary test scaffold; extract only if it names the HOF demand scenario. |
| `f380654d807c1e90` | test | typed/free call IL fixture builders share a construction skeleton. | Candidate for a small fixture builder. |
| `0a5cdb261739af70` | test | library API admission resolver tests share resolver/evidence setup for node and call paths. | Accepted as paired behavior tests; extract if resolver fixture setup grows again. |
| `e633f3912604730d` | production | `UnionFind` exists independently in detect clustering and markdown detection. | Real shared utility candidate, but cross-crate extraction is out of scope for the CLI prelude isolation pass; keep visible under the ratchet. |
| `4890b7227d416249` | test | ordered loop-conditional exact-fragment tests share the same branch fixture skeleton with the ordered conditional tests. | Accepted as visible test-fixture debt; extract only if a named ordered-branch fixture reduces the per-case signal. |
| `77d8e8012b2ac08a` | production | query origin-hint helpers share scoring/reason collection shape inside `query_opportunities`. | Small real local helper candidate; keep visible until that module is next simplified. |
| `84df147de864f719` | test | guard/static-import/library-API semantic tests share the same query fixture harness. | Accepted named behavior tests; table only if it keeps failure messages specific. |
| `8d3e36bdd11cf2c0` | test | list/map/module literal convergence tests repeat cross-language fixture structure. | Candidate for a literal-fixture table; keep visible until it improves readability. |
| `98f5617cbcf09658` | test | JS/Python/Ruby literal-preservation and `typeof` guard tests share the same semantic query scaffold. | Accepted test scaffold across boundary cases. |
| `b527e97155167c1b` | test | ordered conditional/effect exact-fragment tests still share a large branch fixture shape. | Real refactor candidate; keep visible under the ratchet. |

The 2026-06-19 query-only/prelude refresh removed nine stale IDs from the old
baseline and added the six reviewed rows above. Net current count: 39 → 36. Later
query-surface and multi-root PRs refreshed the evidence-accessor representative without
changing the count: `9dfc900a8a39f8c9` is the current default-surface whole-accessor
family, while `c5f1969d0a866135` remains the shallow inner slice.

The 2026-06-20 CI repair split overlong tests and production diagnostic/lowering
dispatch functions to satisfy the file-length and clippy ratchets. The substantial
default-surface count stayed at 36, but 11 family IDs changed because helper extraction
and line-span movement shifted the representative spans: strict-exact fixture setup,
async/protocol-boundary tests, evidence accessors, evidence-anchor helpers, switch-label
folding, frontend call/dispatch parallelism, raw-name test helpers, and the coverage /
gap-impact census loop. These are the same reviewed debt classes above or
parallel-by-design helper boundaries; no budget increase was accepted.

The 2026-06-26 JS/TS string-affix receiver hardening (#550) inserted stricter
case-preserving and optional-parameter TypeScript annotation helpers in
`type_domain.rs`. That moved the `rust_integer_type` span inside the
already-reviewed small predicate/helper family with `css::is_selector_kind` and
`python::expressions::is_op_tok`; the family ID changed from `7f4ff361137cc14a`
to `d723f2396fdd67de`, then to `1e76918c4878bab0`, but members, value, and
scope were unchanged.

The same #550 PR added the durable
`crates/nose-cli/tests/fixtures/string_affix_550` product-regression corpus so
closeout evidence no longer depends on `/tmp` scratch files. That fixture is
intentionally repetitive: `340cd841f428840f` is the cross-language proved
prefix family, and `f4bd533cf627ba92` is the matching JS/TS hard-negative
scaffold for optional/nullable/prototype-patched, nested-shadow, and
block-scoped-shadow receiver shapes. These are accepted test-evidence families,
not production refactor opportunities; the reviewed default-surface budget moves
from 52 to 54.

The 2026-06-26 string-affix coordinate-boundary pass (#552) adds a more focused
`string_affix_552` product-regression corpus for parameter, immutable binding,
multi-affix, and offset boundaries. With the current clustering, the earlier
cross-language proved-prefix fixture family `340cd841f428840f` is no longer
reported as a substantial default-surface near-duplicate. This tightens the
reviewed default-surface budget from 54 to 53; no new family is accepted.

The 2026-06-27 recall-loss attribution pass (#570) adds a local JSON
`soundness_gate` beside the existing human `report_falsify` path. Both walk
fingerprint groups and count hard-gate/advisory outcomes, so the current binary
now reports `6f1baed465ffcde9` for that accepted reporting/oracle grouping
overlap while the old accepted representative `e88e8f81d527af19` is no longer
reported. The reviewed default-surface count remains 53; no budget increase is
accepted.

The 2026-06-27 Rust brace-import evidence slice (#576) adds a focused Rust
frontend import-test module. That line movement changes the accepted
async/yield/try protocol-boundary scaffold family ID from `60806a4da1fcff4f` to
`55390d59f97e804b`; members and judgment stay the same (`python/tests.rs`
await/yield protocol tests plus the Rust try-expression protocol test). The
reviewed default-surface count remains 53; no budget increase is accepted.

The 2026-06-27 import-backed Rust scoped call-target slice (#578) adds focused
call-target proof and hard-negative tests. The current detector no longer
reports two accepted test-scaffold representatives (`0b353c6f21118d2d`,
`522c5d5dc73163e7`) and instead reports `cc9936001342542f`, a test-only
construction scaffold shared by direct/scoped call-target evidence fixtures,
plus `016becf550d84d34`, the tiny shared `sp` helper repeated across test
support and local fixture modules. These are accepted as fixture debt for named
fail-closed scenarios, not production refactoring debt. The reviewed
default-surface count remains 53; no budget increase is accepted.

The 2026-06-27 Rust struct-expression surface slice (#580) adds a
`rust_struct_expression` sequence-surface contract row and moves Rust
struct-literal surface assertions into a focused module. This shifts two
already accepted representative IDs without increasing the reviewed
default-surface count: `55390d59f97e804b` becomes `57be5bd4067b5967` for the
source-backed async/yield/try protocol-boundary fixture family, and
`cf86f9ad6c5a533a` becomes `d48c1b96caba9588` for the semantic-kernel
language-core provenance helper family covering binding, library API, import
facts, and sequence-surface records. The reviewed default-surface count remains
53; no budget increase is accepted.

The 2026-06-27 receiver-domain recovery slice (#582) changes value-graph
module/static binding seeding enough to move the already accepted
context/export assignment-counting family from `209fdc39157ececd` to
`d0198581ac228459`; the members and judgment remain the same
(`value_graph/context.rs` module binding seeding and
`module_imports/exports.rs` imported literal export collection). The same
self-query now reports `318c7eb92b77189f`, a production value-graph whole-impl
span between `field_state.rs` and `stdlib/bindings.rs` with one shared line and
one removable line. That is detector span noise over small helper impl blocks,
not extractable duplication. The reviewed default-surface count moves from
53 to 54; the budget increase accepts this surfacing without accepting new
avoidable duplication.

The 2026-06-28 Rust module-resolution slice (#587 1-3) moves imported literal
export collection into a richer context-aware shape. That shifts the already
accepted context/export assignment-counting family ID from `d0198581ac228459`
to `5d2ee58ae63af599`; the members and judgment remain the same
(`value_graph/context.rs` module binding seeding and
`module_imports/exports.rs` imported literal export collection). The reviewed
default-surface count remains 54; no budget increase is accepted.

The 2026-06-28 Rust direct re-export slice (#587) adds one-hop public `use`
alias evidence to imported literal export collection. This shifts three already
reviewed production representatives without increasing the default-surface
count: the context/export assignment-counting family moves from
`5d2ee58ae63af599` to `2a3ff0019f8a1765`; the value-graph whole-impl span
moves from `61c01561e227df11` to `2a5aa3db45d33592` after `value_dag.rs`
learns to ignore re-export alias proof as a value referent; and the
semantic-kernel language-core provenance helper family moves from
`d48c1b96caba9588` to `40de0ff958ad1b55` as
`module_imports/exports.rs::trusted_language_core_record` joins the existing
binding/library/import/sequence provenance shape. These remain reviewed
plumbing/span-noise families, not new avoidable duplication. The reviewed
default-surface count remains 54; no budget increase is accepted.

The 2026-06-29 CI repair splits overlong recall-loss reporting,
exact-admission attribution, library-API idiom tests, strict-exact factory
tests, and post-lower LibraryApi dispatch into file-length-compliant modules.
That moves five already reviewed representatives without increasing the
default-surface count: the reporting/oracle overlap moves from
`190f0a721624d635` to `1f785cf0498fe78d`; the semantic-kernel
language-core provenance helper family moves from `40de0ff958ad1b55` to
`475fa037b992d31d`; the guard/static-import/library-API semantic query
harness moves from `84df147de864f719` to `e91ec2b8c9d99c30`; the
`eleven_entry_payloads` fixture family moves from `678befa6db9e5c5d` to
`f2646ca6f31a0c0b`; and the Guava map factory IL builder family moves from
`8a02be14d3980cd3` to `6b3b0c88a12efe80`. A newly surfaced
`verify_admission` attribution-helper family was deduped by extracting the
shared `visit_subtree` traversal, so the reviewed default-surface count
remains 54; no budget increase is accepted.

The 2026-06-29 Promise local-continuation recovery slice moves the expanded
Promise value-graph fixtures into `value_graph/tests/support/promise.rs` to
stay under the file-length ratchet. That changes three already reviewed
fixture-helper representatives without increasing the default-surface count:
the tiny shared `sp` helper moves from `016becf550d84d34` to
`17b5d7672d8502a0`; the language-core evidence helper family moves from
`1bcf5beffb5c2932` to `60083cfa5d4da06d`; and the cross-crate
`evidence_with_dependencies` builder family moves from `42cc257ba613ae19`
to `dec85ed3ec0be74e`. These remain accepted test/helper debt, not new
production refactoring debt. The reviewed default-surface count remains 54;
no budget increase is accepted.

The 2026-06-29 Promise `.finally` settlement recovery slice first surfaced two
avoidable test-helper families: a copied `promise_static_call` fixture builder
and parallel Promise continuation admission checks. Both were deduped in the
same change by sharing the Promise static-call helper and extracting
`push_promise_receiver_api_evidence`. The remaining drift is representative
churn for the same reviewed helper families: `sp` moves from
`17b5d7672d8502a0` to `314d2b14120bd2a4`, language-core evidence helpers move
from `60083cfa5d4da06d` to `fbd1cc4abe27b98d`, and
`evidence_with_dependencies` moves from `dec85ed3ec0be74e` to
`ac51c88919bc3122`. The reviewed default-surface count remains 53; no budget
increase is accepted.

The 2026-06-29 Promise imported settled-value contract slice first surfaced
avoidable duplication in the new builtin settled-value evidence scanner and
Promise settled-value tests. The scanner now reuses the semantic facade's
unique asserted record resolver, and the tests share the imported-function
target fixture. The remaining drift is representative churn for reviewed
families: the `sp` helper moves from `314d2b14120bd2a4` to
`99f8c8a9192a0930`; language-core evidence helpers move from
`fbd1cc4abe27b98d` to `8fba27133717de21`; `evidence_with_dependencies`
moves from `ac51c88919bc3122` to `52cb1ae313158c0c`; the production
`source_*_at_node` accessor family moves from `56b37252f08a8696` to
`1b952c1370c4f637` after evidence resolver line movement; and the
direct-call-target negative fixture family moves from `1af33fd980c0e8b9`
to `5e2b99978272a129`. The reviewed default-surface count remains 53; no
budget increase is accepted.

The 2026-06-29 Node timers Promise-domain slice adds the dependency-backed
`JsImportedPromiseFactory` contract and splits LibraryApi occurrence recording
into a focused helper module. That moves the already reviewed semantic-kernel
language-core provenance helper family from `475fa037b992d31d` to
`c67046264486c003`; the members and judgment remain the same
(`trusted_language_core_record`, sequence-surface provenance helpers, and
language-core record constructors across frontend, normalize, and semantics).
The reviewed default-surface count remains 53; no budget increase is accepted.

The 2026-06-29 Node timers safe-payload slice reuses the imported Promise
settled-value kernel for the no-options `setTimeout(delay, value)` and
`setImmediate(value)` arities. It only moves the same reviewed
semantic-kernel language-core provenance helper family from
`c67046264486c003` to `46eafe785a6f3517`; the members and judgment remain the
same, and no new substantial default-surface duplicate family is accepted. The
reviewed default-surface count remains 53; no budget increase is accepted.

The 2026-06-29 `Promise.all` literal aggregate slice first surfaced one
avoidable production helper family: the new qualified-global symbol evidence
lookup repeated the existing asserted-evidence lookup shape. Rewriting that
lookup as an explicit proof check removed the new family. The remaining drift
only moves the same reviewed semantic-kernel language-core provenance helper
family from `46eafe785a6f3517` to `551e7992e1632597`; the members and judgment
remain the same (`trusted_language_core_record`, sequence-surface provenance
helpers, and language-core record constructors across frontend, normalize, and
semantics). The reviewed default-surface count remains 53; no budget increase
is accepted.

The 2026-06-30 oracle-exclusion obligation reporting slice adds diagnostics-only
rollups for runtime/protocol units that fail closed before oracle
interpretation. That shifts the already reviewed reporting/oracle overlap
family from `1f785cf0498fe78d` to `cdfa7334daa1135b`. The 2026-07-05
`recall_loss_report` module split moves the same reviewed family again to
`41586dd06dff63b5`; the members remain `verify_report.rs::report_falsify` and
`recall_loss_report.rs::soundness_gate`. This is representative-ID churn from
nearby report-shape movement, not new extractable duplication. The reviewed
default-surface count remains unchanged; no budget increase is accepted.

## Verdict by candidate (critically)

| family | what it is | judgment | action |
|---|---|---|---|
| `lang_str` (detect + coverage) | an **exact** `Lang→&str` duplicate | real, clear | ✅ unified into `Lang::name()` |
| `*_bin_op` (js/go/rust) | near-identical operator tables | real, low-risk | ✅ extracted `lower::common_bin_op` |
| `lower` entry points (all 8 frontends, sim 1.00) | parse → lower-root → build FileMeta → finish | reconsidered → **real** | ✅ extracted `lower::lower_file(…, key, lang_fn, lang, lower_root)`; each frontend passes only its grammar, `Lang` tag, and root-lowering closure (~80 lines removed). Earlier judged "leave it" at 3 sites; at 8 the boilerplate clearly dominated the 3 specific lines. |
| `lower_while` (c/java/python/ruby/rust, 5 sites) | "extract cond + body, build `While` Loop" | real, clean | ✅ extracted `lower::while_loop(node, cond_fn, body_fn)` — closures supply the per-language cond/body lowering |
| `lower_block`/`lower_source`/`lower_items` (11 sites, value 227 — top family) | per-frontend "iterate children → Block/Module" | reconsidered → **real** | ✅ extracted `lower::collect_into(node, kind, lower_one)`; the fn-arg is a closure, not a pointer, and it removed ~110 lines across 7 builders with byte-identical IL. (Earlier judged "leave it"; at 11 sites the duplication clearly outweighed the one line of indirection.) |
| `lower_binary`/`lower_binop` (6 frontends) | extract left/op/right → `BinOp` | reconsidered → **real** | ✅ extracted `lower::binary(node, op_of, lower_operand)`; standardized the name (Python's was `lower_binop`) and the fallback (go/py/js wrongly defaulted unknown ops to `Add`; now all use the correct `Raw` fallback). The fields (`left`/`operator`/`right`) are *shared* across grammars, so no quirk leaks. |
| `lower_func` (python/go/js/rust, sim 0.86) | name + params + body → `Func` unit | reconsidered → **real** | ✅ extracted `lower::function_unit(node, method, lower_params, lower_body)`; the per-grammar param/body lowering are closures. c/java/ruby keep bespoke versions (genuinely divergent param handling). |
| `lower_switch` (c/java, sim 0.89) | switch → if/else-if chain | real, clean | ✅ extracted `lower::switch_to_if_chain(node, is_case, …)`; the case-node predicate is a clean parameter, not a leaked quirk. Centralizing it also documents the "case values not matched yet" limitation in one place. |
| `lower_if` (c/java/js_ts, 3 sites) | cond + then + optional else → `If` | real, clean | ✅ extracted `lower::if_stmt(node, cond_fn, then_fn, else_fn)`. The `condition`/`consequence`/`alternative` field names are *shared* across the three grammars (no wart leaks, like `binary`); only the else-branch resolution (bare block vs else-if recursion) varies, supplied as a closure. go/rust/python/ruby keep bespoke `if` lowering — init-prefix, if-let, elif chains: genuinely divergent shape. |
| `stmt_as_block` (c/java/js_ts, 3 sites) | "already a block? lower it : wrap the single statement" | real, clean | ✅ extracted `lower::stmt_as_block(node, block_kind, lower_block, lower_stmt)`; only the grammar's block-node name (`compound_statement`/`block`/`statement_block`) and the two lowerings vary. The c/java `lower_for`+`stmt_as_block` copy-paste was the single cleanest family (32 lines) on the re-run that drove this pass. |
| `lower_for` C-style (c/java/js_ts, 3 sites) | init/cond/update/body → `CStyle` Loop | real, clean | ✅ extracted `lower::c_style_for(node, init_field, update_field, …closures)`; the two clause field names that differ (`initializer`/`init`, `update`/`increment`) are params, the four sub-lowerings are closures. c↔java differed by a *single* field name over a ~30-line body — boilerplate dominates (cf. `lower_file`). go's `range_clause`/init-prefix `for` stays bespoke. |
| `lower_while`/`lower_do` (js_ts, 2 sites) | identical `condition`/`body` While Loop | real, clean | ✅ routed both through the existing `lower::while_loop` and collapsed the dispatch to `while_statement \| do_statement`, deleting the byte-identical `lower_do` (do-while's run-body-first semantics stay unmodelled, as before). The other frontends already used `while_loop`; js_ts was the last inlined copy. |
| `mark`/`mark_defs` (dce/dataflow, sim 1.00) | collect scope params/defs/nested-fns | real, clean | ✅ extracted `normalize::collect_scope` (free fns, no borrow obstacle). |
| `generic` node-copy (cfg_norm/dataflow/dce/desugar, 4 sites, sim 1.00) | recurse over children via `self.go`, then `rebuild_like` | real dup, extractable via **macro** | ✅ extracted into a `rebuild_generic!()` macro — re-opened when a later re-run pushed the duplication gate to 5 > 4. The earlier verdict (below) correctly ruled out a *trait* (a default method routes the disjoint `&mut self.b` + `&self.old` field borrows through `&self`/`&mut self` accessors, which the borrow checker can't see as disjoint), but didn't consider a **`macro_rules!`** — it expands in-place, preserving the disjoint field access. The right tool for "identical method body, sibling structs." |
| `lower_unary` (go/js, sim 0.82) | unary op → `UnOp` or strip | real but **left** | ⚠️ the operand field name differs per grammar (`operand` vs `argument`); a shared helper would take that name as a parameter, leaking a grammar wart into the abstraction for only two callers — the duplication is the lesser evil. |
| `lower_call` / `lower_new` (go/js/python) | per-grammar shapes | parallel-by-design | ⚠️ left: callee/arguments node shapes differ per grammar; coupling would leak quirks across frontends |
| `NodeKind`/`UnitFeat`/`DetectOptions`/`ValOp`/`Payload` | enum/struct **type definitions** with similar field-count shape | **false positive for refactoring** | ❌ distinct domain types; no shared logic to extract |

## What this says about the tool (honest)

**Genuinely useful.** Acting on its own findings drove a real consistency pass over the
frontends — every cross-frontend "parallel" shape now routes through one shared helper in
`lower.rs`: `lang_str`→`Lang::name()`, operator tables→`common_bin_op`, `lower_while`→
`while_loop`, the module/block builders→`collect_into`, the `lower` entry points→`lower_file`,
binary expressions→`binary`, `Func` units→`function_unit`, `switch`→`switch_to_if_chain`,
`if`→`if_stmt`, the block-or-wrap helper→`stmt_as_block`, the C-style `for`→`c_style_for`, and
in `normalize` the dce/dataflow scope walk→`collect_scope`. The control-flow set
(`if_stmt`/`stmt_as_block`/`c_style_for`) and the js_ts `while`/`do` merge landed in a later pass
once the crates had grown enough to re-surface them; each left the IL byte-identical (verified by
re-running `nose query` on the C/Java/JS/Rust/Python corpus and diffing the family output). The dogfood report shrank from 34
families / ~662 duplicated lines to 23 / ~411, and two latent inconsistencies were fixed in the
process (Python's `lower_binop` name; go/py/js's wrong `Add` fallback for unknown operators).
Each was reviewer-confirmed and left the IL byte-identical. Alongside them are families where
the right answer is "leave it" — for example, `lower_unary`, where a per-grammar field-name
would leak into the abstraction, and the remaining per-grammar frontend parallelism that is
clearer than a forced shared helper. That human-in-the-loop judgment is the point: surfacing
candidates is the tool's job, deciding is the reviewer's.

**Known weakness — type-definition false positives.** The top family by value was a
cluster of unrelated `enum`/`struct` definitions that merely share a "block of field
declarations" shape. These are *not* refactoring candidates (they're distinct types
with no shared behavior). A ranking-time discount for computation-poor type-definition
families has landed; a future `--kind fn|type|all` filter would make this easier to
control explicitly when a user is hunting only behavioral duplication.

## Conclusion

On its own codebase nose behaves as intended: high-recall surfacing of similar code,
ranked so the genuine wins (exact dups, operator tables) rise, with the reviewer
dismissing parallel-by-design families. The one clear gap — type-definition shape
false positives — is logged as a future candidate-mode improvement.

## Re-run (a later pass, after the IL-convergence work)

Re-running the duplication gate found it over budget (5 > 4). Triage held up the original
verdicts: the top families were the per-language frontend lowering arms — each mapping a
*grammar-specific* node-kind string to an *already-shared* `lower.rs` helper, so the residual
similarity is the parallel match structure, not extractable logic (parallel-by-design, the
[experiments](experiments.md) §AV "judgment-deep precision" thesis confirmed on our own code). The one
genuinely actionable family was the `generic` wrapper — promoted from "kept" to ✅ via the
`rebuild_generic!` macro (see the table), which restored the gate to 4/4. Net lesson: on a
well-factored codebase the gate's job is mostly to catch *new* avoidable duplication (here, a
pre-existing 4-copy wrapper a `macro_rules!` cleanly removes), while the standing top families
are correctly-dismissed intentional parallelism.

## Re-run (2026-06-05, while versioning machine JSON)

The duplication gate reported 6 substantial near-duplicate families against a budget of 4.
The two additional families were not introduced by the machine-JSON schema work: the PR changed
CLI JSON wrapping, tests, and docs, while the findings are all in existing frontend lowering
code (`lower_call`/`lower_new`, map/object/hash lowering, per-language parse roots, module
lowering arms, and small C/Java/Rust root wrappers). They are the same class of residual
per-grammar parallelism described above: reviewed design debt, not accidental new duplication
from the JSON contract change.

The gate budget is therefore refreshed to 6 for the current accepted state. Future PRs should
still treat any count above 6 as a ratchet failure: either remove the new duplication or record
why it is intentionally accepted.

## PR #82 — budget re-baselined 6 → 20 (stronger `near` detection)

PR #82 added value-fingerprint candidate generation + high-`vj` acceptance for impure code
(async/IO/opaque-call) and sub-DAG anchor pairing to the `near` channel. The detector therefore
now surfaces 14 additional **pre-existing** substantial near-duplicate families in nose's own
source — chiefly the per-grammar frontend helpers and the `proven_*` value-graph collection/map
factories (genuinely parallel functions, like the frontend parallelism already accepted here).
These are dedup candidates, not duplication introduced by the PR. The gate budget is re-baselined
to 20 so it keeps ratcheting against NEW duplication on top of the stronger detector.

## Budget 20 → 21 and sub-DAG anchors with line ranges

A later PR weight-grades the sub-DAG score (a larger shared computation scores higher), which
lifts one pre-existing partial-clone family past the substantial threshold — budget re-baselined
20 → 21. Each sub-DAG anchor also now carries the **source line range** of the shared computation
(stamped from the enclosing expression during value-graph evaluation), exposed per unit in
`nose features` (which emits JSON by default), as `anchors[].line_start` / `line_end`.

Those line ranges are now surfaced at the **family** level too: when every member of a clone family
shares a heavy sub-DAG, each site in the report carries `locations[].shared_subdag = [start, end]`
— its OWN source range for the shared computation — and `nose query`'s text output appends
`(shared computation: lines X-Y)` to each site. So a partial / sub-DAG clone points at *where* the
shared logic lives in every copy, not just that one exists.

## Budget 21 → 22 and receiver-method LibraryApi occurrence evidence

Moving receiver-method APIs onto admitted `LibraryApi` occurrence evidence briefly raised the
dogfooding count to 25. The new occurrence-producer and strict-exact gate duplication was real and
was deduped: receiver-method contract selection now lives in the semantic kernel, shadow checks use
one semantic helper, bulk dependency lookup reuses a cache, and strict-exact call evidence gates
share admitted-contract helpers.

The remaining 22nd family was pre-existing domain/binding helper similarity
(`domain_evidence_for_var_reference` and `binding_lhs_name` after the receiver-domain cache moved
behind `nose-semantics`). It crosses the substantial threshold because receiver-method occurrence
evidence lets the near channel recognize more of the existing semantic proof plumbing, not because
this PR added another copy. The gate budget is therefore re-baselined to 22 while continuing to
ratchet against new avoidable duplication.

## Budget 22 → 23 and the Java collection constructor exact-safe recognizer

Restoring exact-safety for wildcard-imported Java empty collection constructors (PR #141) adds one
`strict_exact_java_collection_constructor_safe` recognizer and wires it into the
`strict_exact_safe_call` dispatch chain with a single `if recognizer { return true }` line. That
one line lengthens `strict_exact_safe_call` just enough to lift a **pre-existing** near-family —
`strict_exact_safe_call` ↔ `strict_exact_in_membership_safe` — past the substantial (value ≥ 40)
line. The overlap is incidental (~4 removable lines between a recognizer dispatch and a membership
checker that merely share the early-return / `strict_exact_safe_tree`-recursion shape); it is not
extractable duplication, and merging the two would conflate unrelated responsibilities. No new copy
of the recognizer logic was introduced — the new recognizer mirrors the value graph's existing
admission check rather than re-implementing it. The gate budget is therefore re-baselined to 23
while continuing to ratchet against new avoidable duplication.

## Budget 24 → 25 and the effect-free-reorder soundness guard

The #283-A fix (coevo §CE) stops the value-graph canonicalizer from sorting the operands of a
commutative/AC operator when any operand carries an observable effect — `print(a) + print(b)` must
not converge with `print(b) + print(a)`. Holding effectful operands in source order shifts a few of
nose's own value-graph fingerprints, which nudges one **pre-existing** large-span dispatch
near-family — `interp.rs` ↔ `value_graph/eval/*` ↔ `value_graph/control/*`, sharing ~12 of ~1082
lines — past the substantial (value ≥ 40) line. That is a spurious whole-function-span match (three
big match-dispatch bodies that share a sliver of control shape), not extractable duplication and not
new code. The gate budget is re-baselined to 25 while continuing to ratchet against new avoidable
duplication.

## Budget 25 → 26 and the graded-witness module

The [graded-witness](graded-witness.md) PR (#315) adds `value_graph/value_dag.rs`. Its
`impl<'a> FileReferents<'a>` block (~270 lines) incidentally shares ~7 boilerplate lines — the
`impl<'a>` header plus a `for u in &il.units { def_*.entry(..).or_insert(..) }` skeleton — with the
`impl<'a> Builder<'a>` block in `value_graph/builders.rs`. nose's own near channel matches them at
the whole-impl span (8 varying spots, ~7 of ~270 lines shared), but the two impls do unrelated work
(value-DAG referent resolution vs the value-graph builder's dict-entry/index-write methods) — there
is nothing extractable. Another spurious whole-impl-span match, not new avoidable duplication; the
budget is re-baselined to 26.

## Budget 26 → 27 and the series-9 dataflow fix

The series-9 dataflow inline-soundness fix (oracle-value-model §7.2 — `collect_writes` records
indexed/field-store base mutations, and the inliner skips uses in conditional/repeated positions) is
fingerprint-neutral on the corpus (family delta ≈ 0), but the small structural shift pushed one
**pre-existing** test near-family over the substantial line: the two table-driven decidability-filter
tests in nose-cli's inline `tests` module, `declaration_spans_fail_open_per_language` ↔
`declaration_spans_classify_per_language`. They are near-identical by construction — a
`&[(&str, &str)]` case table plus an `assert!(…ast_classifies…)` loop, differing only in the asserted
direction — benign test scaffolding with nothing extractable. The budget is re-baselined to 27.

## Budget 27 → 28 and semantic false-merge boundaries

The semantic false-merge boundary fix moves order-comparison orientation behind integer-domain
evidence and keeps NaN/signed-zero-sensitive APIs fail-closed. That changes canonicalized value
fingerprints enough that this branch's release binary reports the same 28 substantial families even
when pointed at an unmodified `origin/main` worktree: the count increase is detector behavior, not
new copy-paste in the PR tree.

The extra counted family is the pre-existing overlap slice
`body_depends_on_iter` ↔ `foreach_effect_body_depends_on_iter` ↔ `single_branch_statement`, folded
under the broader loop-effect family in the human report. It shares the recursive "recognized
statement body" skeleton, but the two loop-effect paths deliberately differ in their effect-site
recording and recognizer contracts while `single_branch_statement` belongs to conditional-guard
summarization. Extracting it would be a high-parameter helper that couples separate detector
responsibilities, so the family is recorded as design debt and the budget is re-baselined to 28.

## Budget 36 → 55 and builtin semantic-pack migration

The builtin semantic-pack migration splits a large amount of semantic evidence coverage into
pack-owned producer/provenance tests and smaller file-length-compliant modules. Re-running the
dogfooding gate reports 55 default-surface substantial near families against the prior 36-family
baseline: 28 current IDs are newly visible and 9 old baseline IDs are no longer reported.

The new families were reviewed during the migration. Most are test scaffolding around pack-owned
`LibraryApi` evidence records, resolver hard negatives, and generated-style builtin-pack report
assertions. A few production families are known semantic-kernel plumbing that this PR intentionally
made more explicit rather than abstracting away: language-core provenance helpers, sequence-surface
provenance checks, span callee-dependency matchers, builtin evidence upsert helpers, and the
pre-existing `Builder`/`FileReferents` whole-impl span. They are candidates for later cleanup, but
deduping them inside this migration would couple unrelated pack slices and slow the safer
architecture move. The baseline is therefore refreshed to 55 while keeping the gate as a ratchet:
future increases still need dedupe or a fresh documented acceptance.

The builtin inventory report PR kept the count at 55 but refreshed two representative IDs:
`b12e6a4ee3b107b6`/`b4311277f23891dd` disappeared and
`641c27f8c0ae37ed`/`758beda0d0ed65da` appeared. The current representatives are still
test-scope semantic-pack migration debt: pack-owned `LibraryApi` record builders and
Rust map-get canonical builtin dependency/hard-negative fixtures. No new budget is accepted.

The #509 admitted API result-domain PR also keeps the count at 55 while refreshing one
representative ID: `39a46b1fa7e4804c` disappears and `0dd2be502b5af83e` appears. Both IDs
refer to the same production-scope helper family,
`call_target_evidence.rs::upsert` and
`library_api_evidence/recording.rs::upsert_builtin_evidence_with_pack_id`; adding receiver-method
result-domain emission in `recording.rs` shifts that function's source span and therefore the
family ID. This is still the reviewed builtin evidence upsert-helper debt from the migration, not
new avoidable duplication, so no new budget is accepted.

The #511 admitted API result-domain materializer PR keeps the count at 55 while refreshing two
representative IDs. `0dd2be502b5af83e` changes back to `39a46b1fa7e4804c` for the same
`call_target_evidence.rs::upsert` / `library_api_evidence/recording.rs::upsert_builtin_evidence_with_pack_id`
family after the result-domain emission path is centralized. `caf459299b305432` changes to
`be538d60b289f5ba` for the same language-core provenance helper family involving
`sequence_surface_record_has_language_core_provenance` and
`language_core_sequence_surface_record`. A new receiver-method test helper initially surfaced as
avoidable test duplication and was removed by reusing the existing receiver-method IL fixture
helper. No new budget is accepted.

The #516 CPD blind-spot recall PR first kept the count below the 55-family budget after deduping
avoidable Guava positive-fixture helper repetition. The review-hardening pass then added required
Guava hard negatives for unsupported `ImmutableMap.of` arity, static null elements/key-values, and
duplicate static map keys across frontend/result-domain, value-graph, strict-exact, and export
surfaces. The current release binary reports 56 default-surface families. The two new accepted
families are test-scope Guava hard-negative IL fixture builders repeated across the three crates
that own those independent gates:
`crates/nose-detect/src/units/tests/strict_exact_factories.rs`,
`crates/nose-normalize/src/value_graph/tests/factories/guava_factories.rs`, and
`crates/nose-semantics/src/tests/semantic_evidence/sequence_surfaces.rs`. The smaller family
(`84edbf7d317212c7`) is the shared `eleven_entry_payloads` fixture; the larger family
(`99408319bd080594`) is the Java `ImmutableMap.of` IL/evidence builder. Extracting them into
production code would couple unrelated crate test surfaces, and there is no shared test-support
crate for this boundary. The budget is therefore re-baselined to 56 while preserving the gate as a
ratchet for future production or avoidable test duplication.

The #521 Java Collections stdlib factory PR keeps the count at 56 while refreshing the same two
Guava hard-negative fixture IDs after the file-length ratchet split tests into child modules:
`84edbf7d317212c7` changes to `46c7ab6a624ab637` for the shared `eleven_entry_payloads` helper,
and `99408319bd080594` changes to `0ca8c1c2117a5fa4` for the Java `ImmutableMap.of` IL/evidence
builder family. A temporary production near-family between Java collection and map value-graph
recognizers was removed by sharing the internal Java static-member call-shape helper, so no new
budget is accepted.

The #522 Swift stdlib collection factory PR also keeps the count at 56. The Swift
`Array`/`Set`/`Dictionary(uniqueKeysWithValues:)` slice moved new tests into child modules to keep
the file-length ratchet green, and it added the general `LabeledFreeName` callee capability for
first-argument-label proof. That shifted eight representative family IDs:
`0ca8c1c2117a5fa4`, `13835f6b499ba385`, `1b239d6003d12d2f`, `26775d07eef0a114`,
`2c454f3fdff599c8`, `3ff060916c96600f`, `46c7ab6a624ab637`, and `b5c1ae278fc77802`
disappeared; `04d39fd18168311f`, `070c8818af8421e9`, `072b0b3003cf2698`,
`3280184026a6a7c9`, `4f5e190b35a2dac2`, `a72c9bc5138a4045`, `d984ca7d5210611e`, and
`dbbb03b3c0fa93e8` appeared. The new test-scope IDs are the same evidence-builder,
method-call `LibraryApi`, and Guava hard-negative fixture debt already reviewed above. The two
production-scope IDs are the existing node/span callee-dependency matcher parallelism now including
labeled free-name checks; unifying those paths would be a separate dependency-matcher abstraction,
not part of the Swift stdlib capability slice. Two avoidable draft families were removed before
acceptance by sharing the post-lower `LibraryApi` emission helper and the strict-exact
collection-factory recognizer helper. No new budget is accepted.

The #523 Go `strings.Contains` stdlib helper PR keeps the count at 56. Supporting the `Contains`
selector for both `slices` and `strings` first surfaced an avoidable production family between
post-lower and normalize receiver-method `LibraryApi` recorders; that was removed by centralizing
the receiver-method candidate/dependency-proof selection in the semantic kernel while leaving each
caller to seed and record its own evidence. The remaining drift is representative-ID churn:
`072b0b3003cf2698`, `3280184026a6a7c9`, `39a46b1fa7e4804c`, `758beda0d0ed65da`, and
`be538d60b289f5ba` disappear; `0715a8712c2fdb76`, `0a126db1cbf0faa6`,
`6faabbec4e234610`, `85074f64d038d1a0`, and `b1570372c0d34139` appear. They cover the
same reviewed evidence test helpers, canonical builtin evidence fixtures, language-core provenance
helpers, and builtin evidence upsert-helper debt from the semantic-pack migration. No new budget is
accepted.

The #525 Rust `Result` channel capability PR keeps the count at 56. Supporting `Ok`/`Err`
constructors and `is_ok`/`is_err` predicates first surfaced production family `275bb8c2e5e605a0`
between the Option and Result post-lower sum-type pattern recorders; that was removed by sharing
the free-name variable `LibraryApi` recorder while leaving each capability slice to select its own
contracts and evidence domains. The remaining drift is representative-ID churn:
`641c27f8c0ae37ed`, `6faabbec4e234610`, and `8aefdf6c558af0bc` disappear;
`78872d78308c99fd`, `868d099f88f94cfa`, and `b981263fc2a3f950` appear. The two test-scope IDs
cover the same semantic-pack migration fixture debt in `LibraryApi` record builders and stdlib
receiver/API record builders already accepted above. The production-scope ID covers the existing
language-core provenance helper family that keeps sequence-surface and import-fact records tied to
the semantic kernel. No new budget is accepted.

The #532 Rust `Result` API-evidence runtime follow-up keeps the count at 56. Caching constructor
shadow-root visibility for the Rust `Some`/`Ok`/`Err` recorder and preserving fail-closed
result-domain materialization moves line spans in `library_api_evidence`, so the already reviewed
production-scope language-core provenance helper family changes representative ID:
`868d099f88f94cfa` disappears and `cf86f9ad6c5a533a` appears. The new representative covers the
same semantic-kernel provenance records in `binding_evidence`, `library_api_evidence`,
`import_facts`, and `sequence_surface`. No new budget is accepted.

The #534 Rust iterator sequence-HOF capability PR keeps the count at 56. Moving Rust iterator
HOFs into `nose.protocols.sequence_hof_adapters`, splitting the value-graph `LibraryApi` test
helper to satisfy the file-length ratchet, and adding explicit custom-`map`/`collect_vec`
hard-negative tests shifts representative line spans without adding a new substantial family:
`0715a8712c2fdb76`, `b1570372c0d34139`, `cd016e6bfca96acb`, and `eddf659f3c346592` disappear;
`03a902cddc7077f2`, `32b92ef22cfabecd`, `8cfb7e836850848f`, and `d9278c329fce1b6b` appear. The
new IDs cover the same reviewed test/helper debt: cross-crate `evidence_with_dependencies`
fixtures, language-core evidence fixtures, Python collection factory evidence fixtures, and HOF
demand/materialization negative tests. No new budget is accepted.

The #535 Python iterator builtin capability PR also keeps the count at 56. A draft-only frontend
test helper family between `call_span_with_callee_named`, `call_span_with_field_callee_named`, and
the new Python iterator tests was removed by sharing the call-node lookup helper in the lowerer
test module. The remaining drift is representative-ID churn:
`03a902cddc7077f2`, `32b92ef22cfabecd`, `78872d78308c99fd`, and `b981263fc2a3f950` disappear;
`4184990de7be5a2e`, `48b9d4234768340d`, `8a741b956dc35bad`, and `a14558ef919c3e76` appear. The
new IDs cover the same reviewed fixture debt: cross-crate `evidence_with_dependencies` builders,
language-core evidence helpers, and semantic-pack `LibraryApi` record builders now including the
Python iterator builtin protocol record. No new budget is accepted.

The #536 JS/TS Array HOF capability PR first keeps the count at 56. Adding exact Array receiver
obligations and JS Array-pack HOF provenance shifts representative spans in the already reviewed
semantic-evidence and HOF-demand test scaffolding:
`4184990de7be5a2e`, `48b9d4234768340d`, `8cfb7e836850848f`, `d7dea9009200ed08`, and
`d9278c329fce1b6b` disappear; `1096a4a828c21a80`, `1a260c845757db00`,
`1bcf5beffb5c2932`, `42cc257ba613ae19`, and `4e655a7c9a3d22dd` appear. The new IDs cover
the same accepted fixture debt: cross-crate `evidence_with_dependencies` builders, language-core
evidence helpers, Python collection-factory `LibraryApi` record helpers, receiver-domain
fail-closed tests, and HOF demand/materialization negatives now carrying JS Array HOF pack
evidence. The sparse-array hard-negative then moves two more existing representatives:
`3e76e062e630928d` and `7df8f46c267d1092` disappear; `2b26aa8a17d81eae` and
`7b134f23e922f405` appear. Those cover the already reviewed `evidence_anchor_span` helper
family and per-frontend call/constructor lowering parallelism. The callback-obligation review fix
then drops the count from 56 to 54: `1267c115f7832175` and `f380654d807c1e90` disappear because the
method-call and typed/free call IL fixtures now share the inline callback shape required by JS Array
HOF admission. A final release-binary rebuild after the nested normalized-HOF callback fix moves one
value-graph collection representative: `1639812e75927a23` disappears and `44bfd76822ddbe95`
appears. The new representative is a whole-impl-span `cardinality`/small `reductions` match with
only 2 shared lines, not new extractable duplication. No new family appears, so the baseline budget
is tightened to 54.

The #537 Swift Sequence HOF capability PR tightens the count from 54 to 53. The first draft
surfaced two avoidable test-scope families while adding Swift `map`/`filter`/`flatMap` admission:
JS/Swift callback fixture builders and receiver-domain fail-closed IL setup. Both were deduped by
sharing a callback fixture node helper in the admission resolver support module and a named
cid-param/receiver fixture in receiver-domain tests. After that cleanup, accepted representative
`1096a4a828c21a80` no longer reports and no new family appears, so the baseline budget is tightened
again.

The #538 Ruby Enumerable HOF capability PR keeps the count at 53. The first draft surfaced
avoidable test-scope families while adding Ruby `map`/`collect`/`select`/`filter`/`reject`
admission: Ruby/Swift sequence-HOF pack requirement tests and HOF demand fixture setup. Those were
deduped by sharing the ordered sequence-HOF pack requirement helper and the map/predicate HOF
fixture builders. The remaining drift is representative-ID churn: `4e655a7c9a3d22dd` disappears
and `d836cac640ba27ba` appears. The new representative covers the same reviewed HOF
demand/materialization negative scaffolding, now anchored on the shared `map_len_il_with_lambda`
helper plus the strict-exact pull-lazy `len` boundary test. No new budget is accepted.

The #557 string affix protocol-pack extraction tightens the count from 53 to 52. Adding
`string_affix_call_il` first joined the existing receiver-method `LibraryApi` fixture family
covering `map_get_default_call_il`, `map_key_view_call_il`, and
`receiver_membership_call_il`. That was avoidable test scaffolding, so the resolver tests now share
one named `receiver_method_call_il` helper. Accepted representative `b7a3fa1f37880138` no longer
reports and no new default-surface family appears.

The #567 import-snapshot recall-loss census keeps the count at 54 after the
earlier phase 1/2 imported-provider snapshot fixtures expanded the baseline.
Adding `import_snapshot_census` to the local recall-loss report shifts the
already reviewed reporting/oracle representative from `6f1baed465ffcde9` to
`190f0a721624d635`. The reported locations remain the same
`report_falsify`/`soundness_gate` production overlap recorded for #570, so this
is representative-ID churn rather than new extractable duplication. No new
budget is accepted.

The #567 aggregate-boundary triage keeps the count at 54. Adding focused
semantic evidence tests shifts two already reviewed Guava/collection-factory
test helper representatives: `070c8818af8421e9` becomes `678befa6db9e5c5d`
for the repeated `eleven_entry_payloads` hard-negative fixture, and
`d984ca7d5210611e` becomes `8a02be14d3980cd3` for the Guava map factory IL
builder family across detect, normalize, and semantics tests. These remain
test-scope fixture debt already accepted in the collection-factory capability
work; no new budget is accepted.

The Promise async-function return recovery slice tightens the count from 54 to
53. The first draft surfaced an avoidable production family between the new
call-target evidence `upsert` helper and the existing `LibraryApi` evidence
recorder; splitting the call-target match lookup removed that production
family. Adding focused direct-call evidence tests also shifted representative
spans for an already reviewed direct-call-target fixture family: `0a126db1cbf0faa6`
and `cc9936001342542f` no longer report, while `727e41b9e3e96f1e` reports the
same test-scope call-target negative scaffolding. No new budget is accepted, so
the baseline budget is tightened to 53.

The Promise direct-function return recovery slice keeps the count at 53. The
first draft surfaced avoidable duplication across the new Promise call-target
evidence tests; extracting a shared direct-return fixture removed that family.
The only remaining delta is representative-ID churn for the same reviewed
direct-call-target negative fixture family: `727e41b9e3e96f1e` no longer
reports, and `32ed015840375d04` reports the same three test-scope locations
(`does_not_emit_*` direct-call-target negatives plus the semantics selector
shape guard). No new budget is accepted.

The Promise branch-return producer recovery slice also keeps the count at 53.
The DirectMethod branch-return test initially surfaced a small five-line
test-fixture family against the semantics DirectMethod selector guard; extracting
shared Promise-like and DirectMethod fixture helpers removed that new family.
The remaining delta is the same reviewed direct-call-target negative fixture
family moving from `32ed015840375d04` to `1af33fd980c0e8b9` after new branch
fixtures shifted line spans. No new budget is accepted.

The cross-language async-function obligation reporting slice tightens the count
from 53 to 52. The first draft added a third Python protocol-boundary lowering
test and surfaced avoidable test scaffolding duplication against the existing
await/yield protocol tests; extracting `expect_python_protocol_boundary` removed
that new family. After cleanup, accepted representative `57be5bd4067b5967` no
longer reports and no new default-surface family appears, so the baseline budget
is tightened.

The follow-up review fix for that slice keeps the count at 52. Gating JS
`PromiseLike` producer evidence away from Python/Rust/Swift async functions adds
one focused negative test, which shifts the already reviewed direct-call-target
negative fixture representative from `5e2b99978272a129` to
`f6a2c8af9c3fd791`. The reported locations are still the same test-scope
`does_not_emit_*` direct-call-target negatives plus the semantics selector shape
guard. No new budget is accepted.

The async protocol near-channel mirror slice keeps the count at 52. Extending
the value-graph dual-view handling from `await` to supported async protocol
boundaries moves a large evaluator whole-impl span: accepted representative
`c9fe4dc9d9cd14f5` no longer reports, and `149bb759833d2d51` now covers
`interp/eval.rs`'s oracle evaluator impl and `value_graph/eval/core.rs`'s
value-graph evaluator impl. The family is a `shared-sub-dag` whole-impl match
with 7 shared/removable lines and 8 parameter spots across two different
execution models. Extracting it would couple oracle interpretation to
fingerprint construction, so this is recorded as evaluator span noise rather
than avoidable duplication. No new budget is accepted.

The Java Future/Executor local and `this`-field receiver provenance slice keeps
the count at 52. Recording exact Java receiver-domain evidence shifts line
spans in `java/expressions.rs`, so two already reviewed frontend-lowering
representatives move without changing members or values:
`7b134f23e922f405` becomes `596f602568ace201` for the per-frontend
call/constructor/enum-constant lowering family, and `6e37683225332c86`
becomes `a54e8f6b173a160a` for the Java/C expression-dispatch family. Both are
the same language-frontend parallelism recorded above; no new budget is
accepted.

The Java `CompletableFuture` constructor/package-shadow reporting slice keeps
the count at 52. The first duplication-gate run surfaced a real, avoidable
near-family between the Java collection constructor lowerer and the new
`CompletableFuture` constructor lowerer; extracting the shared construct-call
builder removed it. The remaining delta is representative churn for the same
reviewed frontend-lowering families: `596f602568ace201` becomes
`ac31c3c9bc390d55` for the per-frontend call/constructor/enum-constant lowering
family, and `a54e8f6b173a160a` becomes `ebf5e40476ceff32` for the Java/C
expression-dispatch family. No new budget is accepted.

The 0.17.0 release-prep performance slice keeps the count at 52. Making
import-use indexes lazy and tightening release-runtime hot paths shifts two
already reviewed representatives: `2a3ff0019f8a1765` becomes
`1d565f1e57ac5d8b` for the context/export assignment-counting family
(`value_graph/context.rs` module binding seeding plus
`module_imports/exports.rs` literal export collection), and
`551e7992e1632597` becomes `7c8432da3fcb2c67` for the semantic-kernel
language-core provenance helper family (`trusted_language_core_record`,
sequence-surface provenance helpers, and language-core record constructors).
The first family is still domain-parallel top-level binding triage, not a
shared abstraction worth extracting; the second remains kernel provenance
plumbing. No new budget is accepted.

The post-0.17.0 runtime pass moves the reviewed default-surface count from 52
to 53. Two IDs are representative churn from profile-guided candidate/indexing
changes: `1d565f1e57ac5d8b` becomes `c967b3bcff5a2b58` for the same
context/export assignment-counting family, and `77d8e8012b2ac08a` becomes
`a7f4d8398c1920e6` for the same `query_opportunities` origin-hint/reason
family (`origin_extract_hint` and `hint_reasons`). The new family,
`cc48beefc6a85976`, is a real production cross-crate similarity between
Markdown fingerprint candidate-pair generation and semantic anchor candidate
generation. Both enumerate bounded pairs from bucketed members, but they live
in different engines with different bucket semantics, stop rules, and output
policies. Pulling that into a lower shared crate would add an abstraction for
loop shape rather than domain meaning, so it is accepted as visible algorithm
debt rather than deduped in this CI repair.

The query-opportunities dogfood cleanup tightens the count from 53 to 52.
The self-query report flagged `a7f4d8398c1920e6`, the local production overlap
between `origin_extract_hint` and `hint_reasons`, and correctly warned that a
large extraction would need too many parameters. Extracting the smaller
invariant `OriginFactSummary` keeps the public query API unchanged while sharing
the domain/body/subkind/name facts used by both decisions. The family no longer
reports, so the baseline removes `a7f4d8398c1920e6` and tightens the ratchet.

The switch-label dogfood cleanup tightens the count from 52 to 51. The
self-query report flagged `f57a5ee0ebbdf114`, the identical production
OR-chain fold used by Java switch expressions, JS/TS switch cases, and the
shared C-family `switch_to_if_chain` helper. Unlike the cross-engine candidate
pair loop above, this is one frontend-domain operation: turn case labels into
`scrutinee == label` conditions joined by `Or`. Moving it to
`lower::fold_switch_labels` removes the family while preserving lowering order.
The paired product query-regression on `axios`, `date-fns`, `pixijs`, `jsoup`,
and `guava` reported byte-identical JSON hashes for every repo, and the
5-iteration runtime triage was neutral at aggregate scale (+0.6%, with only
small/noisy repo-level deltas).

The fragment block-shape dogfood cleanup tightens the count from 51 to 50.
The self-query report flagged `4ac4a88371e43e72`, the repeated production
pattern where conditional/direct-effect and self-field recognizers accept an
empty branch block, accept exactly one child, and reject multi-statement blocks.
Extracting the crate-internal `empty_or_single_block_child` helper keeps the
effect-specific recognizers local while single-sourcing the shared IL block
shape. The cleanup also shifts the already reviewed fragment span-noise family
from `bf4255f2994b1d65` to `9a228db20ad1a68b`; members, value, and judgment
remain the same. Product query-regression on `guava`, `jsoup`, `axios`,
`requests`, `hugo`, and `alacritty` reported byte-identical JSON hashes for
every repo. The 5-iteration runtime triage was neutral at aggregate scale
(+0.3%), with only `small-or-noisy` positive deltas.

The strict-exact HOF dogfood cleanup tightens the count from 50 to 49. The
self-query report flagged `f010e9908081b902`, the local production overlap
between `strict_exact_safe_hof`, `strict_exact_terminal_reduction_arg_safe`,
and `strict_exact_len_arg_safe`. Extracting `StrictExactHofUse` keeps the three
admission policies explicit: general tree HOFs, terminal reduction arguments,
and `len` arguments still allow different comprehension and demand profiles
while sharing the common source-comprehension / HOF payload / children-safe
flow. Product query-regression on `axios`, `date-fns`, `pixijs`, `requests`,
`boltons`, and `guava` reported byte-identical JSON hashes for every repo. The
first 5-iteration runtime triage was neutral at aggregate scale (+1.8%) but
flagged `pixijs` once as a value hot-path candidate; a focused 9-iteration
rerun on `pixijs` classified the delta as `small-or-noisy` (+1.9%,
hash-identical), so no performance regression is accepted.

The documentation/design cleanup keeps the reviewed default-surface count at
49 but fixes a scope attribution error surfaced by the same self-query loop.
The `6a34db62d8` family in `crates/nose-frontend/src/go/tests.rs` is modular
Rust test code (`#[cfg(test)] mod tests;` lowered through `src/*/tests.rs`),
not production frontend code. Moving the path convention into one shared
`nose-detect` helper makes report scoping and unit-extraction gates agree:
`test.rs`/`tests.rs`, root `spec/`, and root `__tests__/` paths now classify as
test scope everywhere. Re-running
`nose query crates all top=30 --mode near --min-value 40 group=dir` reports
the Go frontend helper family as `test`, and `scripts/check-duplication.sh`
still reports `49` default-surface families against budget `49`; no budget
change is accepted.

The callee-dependency matcher cleanup tightens the count from 49 to 48. The
self-query report flagged `04d39fd18168311f`, the static-import half of the
node/span LibraryApi callee-dependency matcher parallelism first accepted during
the Swift stdlib capability slice. The node-backed call matcher now extracts
call/callee/receiver spans, checks the ordinary callee shape, and delegates to
the span-backed dependency matcher for non-method callees. Method-family callees
still use call-aware dependency extraction so argument-sensitive contracts such
as Rust `Iterator::zip` keep requiring both receiver and pair-argument protocol
proofs. This removed the static-import parallel family and the now-dead
node-specific dependency helper wrappers while preserving the node-anchored
`FreeName`/`Property` admission path. The remaining `dbbb03b3c0fa93e8` family is
no longer node/span drift; it is same-file similarity between named-callee and
static-import span matchers with nine varying spots, so extracting it would
create a high-parameter helper rather than a clearer policy owner. No new budget
is accepted.

The frontend test-helper cleanup tightens the count from 48 to 47. The
self-query report flagged `6a34db62d843f27d`, repeated `raw_names`/`seq_names`
and adjacent payload-name collectors across Go, Java, Ruby, Python, Rust, and
Swift frontend tests. Moving the `NodeKind` + `Payload::Name` extraction into
the crate-local `test_helpers::payload_names_for_kind` keeps per-language
lowering fixtures local while removing the repeated name-collection loop. No
new family appears, so the baseline budget is tightened to 47.

The language-core provenance cleanup tightens the count from 47 to 46. The
self-query report flagged `7c8432da3fcb2c67`, the repeated builtin
language-core provenance checks across frontend module exports, normalize
sequence-surface consumers, and semantic import/sequence-surface admission.
Moving the provenance-only and asserted/dependency-closed checks into
`nose-semantics` removes that production helper family. Two accepted production
families only changed representative IDs: `1b952c1370c4f637` becomes
`7a67923c4ee93aca` for the `source_*_at_node` accessor family after evidence
facade line movement, and `c967b3bcff5a2b58` becomes `fc4edd8f87a8a8f0` for the
same context/export assignment-counting family. The reviewer-driven follow-up
that routed symbol and iterator admission through the same helper also moves the
already reviewed `evidence_anchor_span` helper representative from
`2b26aa8a17d81eae` to `734ee4c50e4d001e`. No new family appears, so the baseline
budget is tightened to 46.

The multiset-similarity cleanup tightens the count from 46 to 45. The self-query
report flagged `1fc08105c8b5d5c0`, the repeated sorted multiset/set
intersection loop across the code-clone detector, CLI verify reporting, and the
Markdown prose engine. Moving the CLI verify and recall-loss reports to the
`nose_detect::multiset_jaccard` helper removes the avoidable code-clone/CLI
duplication without making the deliberately separate Markdown prose engine depend
on the code-clone engine. The same line movement changes the already reviewed
`report_falsify`/`soundness_gate` representative from `41586dd06dff63b5` to
`1f922efb624c7f79`. No new family appears, so the baseline budget is tightened
to 45.

The source-fact accessor cleanup tightens the count from 45 to 44. The self-query
report flagged `7a67923c4ee93aca`, the repeated `source_*_at_node` lookup shape
inside `nose-semantics/src/evidence.rs`. Moving the common span-keyed
`SourceFactKind` projection into `source_fact_value_at_node` keeps the
provenance-specialized `source_cast_at_node` path separate while removing the
repeated asserted-evidence lookup wrappers. No new family appears, so the
baseline budget is tightened to 44.

The cross-crate evidence-fixture cleanup tightens the count from 44 to 42. The
self-query report flagged `52cb1ae313158c0c`, repeated compatibility-pack
`EvidenceRecord` fixture construction across normalize, semantics, and detect
tests. `EvidenceRecord::new`, `EvidenceRecord::builtin`, and the feature-gated
`nose-semantics::test_support` fixture builders remove that repeated record
literal shape while keeping crate-local fixture names stable. The cleanup also
removes the already reviewed language-core evidence helper representatives
`8fba27133717de21` and `99f8c8a9192a0930`. Three accepted test-scope
representatives move with the line changes: `4f5e190b35a2dac2` becomes
`8977e7bce9b8d9a5` for the `library_api_contract_evidence` fixture pair,
`a72c9bc5138a4045` becomes `e5b8f23a075e9657` for the
`method_call_library_api_evidence` fixture pair, and `eadc678efab56738` is the
tiny `sp` helper representative. No production family appears, so the baseline
budget is tightened to 42.

The LibraryApi fixture-builder cleanup tightens the count from 42 to 39. The
self-query report flagged `8a741b956dc35bad` and `a14558ef919c3e76`, repeated
LibraryApi test record wrappers in `nose-semantics`, plus `1a260c845757db00`,
the Python collection-factory fixture overlap between `nose-semantics` and
`nose-normalize`. Moving the semantics wrappers through a test-local
`LibraryApiFixturePack`/`LibraryApiFixtureContract` path and routing provenanced
records through `EvidenceRecord::builtin` removes the repeated contract
id/callee/arity/provenance literal shape while preserving each fixture's named
pack policy. No new family appears, so the baseline budget is tightened to 39.

The exact-fragment ordered-branch fixture cleanup tightens the count from 39 to
37. The self-query report flagged `4890b7227d416249` and `b527e97155167c1b`,
the repeated temp-project/query/assertion skeleton across ordered conditional,
ordered loop-conditional, and ordered effect branch CLI tests. Moving the
fragment-only query path and branch positive/negative checks into
`exact_fragments/support.rs` keeps each fixture matrix local while removing the
duplicated harness. No new family appears, so the baseline budget is tightened
to 37.

The exact-fragment branch-shape cleanup keeps the count at 37 while narrowing
the reviewed production fragment mirror representative. The old
`9a228db20ad1a68b` family mixed contract loop-effect recognition, legacy
loop-effect predicates, conditional guard summarization, and self-field branch
handling. Moving the shared `if` branch-block shape into
`il_utils::if_branch_blocks` removes that broad cross-shape representative, and
splitting the loop-effect body scanners keeps the contract recognizer and the
legacy differential guard independent. The remaining `5ad08a3c9ab9f5c3`
representative is the narrower two-copy loop temp-window scanner mirror. It is
kept as reviewed differential-test debt rather than extracted into a shared
recognizer helper, because sharing that scanner would couple the production
contract path to its independent predicate oracle. No new budget is accepted.

The value-graph binary node inspection cleanup tightens the count from 37 to
36. The self-query report flagged `1dfaba2582163d7c`, a whole-impl span between
Phi selection canonicalization and loop-reduction recognition. The semantic
policies stay separate: selection still owns ternary/Phi canonicalization, and
reductions still own accumulator-step recognition. The cleanup only generalizes
the existing `bin_args` structural helper to `bin_op_args`, then routes both
modules through that low-level `ValOp::Bin` argument reader. That removes the
reviewed cross-module representative without introducing a shared min/max or
reduction policy helper. The already reviewed `2a5aa3db45d33592` builder/value
DAG whole-impl span and `149bb759833d2d51` oracle/value-graph evaluator span
remain accepted span-noise families.

The UnionFind boundary review leaves `e633f3912604730d` accepted. The duplicate
shape is real, but it crosses the deliberately separate code-clone and Markdown
prose engines: `nose-detect` owns clone clustering over IL units, while
`nose-markdown` is a self-contained prose detector with no `nose-detect`
dependency. Introducing a shared crate or making Markdown depend on the code
detector just for this data structure would make dependency direction less clear
than the duplicated implementation. Keep the family visible under the ratchet
until a broader shared utility crate exists for multiple domain-neutral
structures, not just this one helper.

The pre-large-work design/docs cleanup tightens the count from 36 to 34. The
self-query report no longer reports `9510e3368e161f45`, the repeated
`language_profile.rs` language/provenance match family, because
`language_core_evidence_provenance_hashes` now derives both stable hashes from
`language_core_evidence_provenance` instead of maintaining a second language
match. It also no longer reports `936f238ab2e0d6b2`, the production Raw-node
classification overlap between frontend coverage and CLI gap-impact
diagnostics, because `nose_frontend::raw_node_surface` now owns the shared
`NodeKind::Raw`/surface-kind/boundary projection. No new default-surface family
appears, so the baseline budget is tightened to 34.

The verify soundness classification cleanup tightens the count from 34 to 33.
The self-query report no longer reports `1f922efb624c7f79`, the reviewed
overlap between `verify_report.rs::report_falsify` and
`recall_loss_report.rs::soundness_gate`. `verify_soundness` now owns the shared
fingerprint-group classification, while falsification search consumes the same
hard-gate equal-pair selection instead of repeating the grouping logic. No new
default-surface family appears, so the baseline budget is tightened to 33.

The LibraryApi test evidence builder integration tightens the count from 33 to
31. The self-query report no longer reports `8977e7bce9b8d9a5`, the repeated
`library_api_contract_evidence` fixture pair across normalize and detect tests,
or `e5b8f23a075e9657`, the repeated detect-only
`method_call_library_api_evidence` fixture pair. `nose_semantics::test_support`
now owns the shared LibraryApi contract evidence construction and builtin
method-call provenance policy, while crate-local helpers keep their scenario
names. The already reviewed tiny `sp` test helper representative moves from
`eadc678efab56738` to `e46ab190592b0850`; it still has no meaningful shared
removable body. No production family appears, so the baseline budget is
tightened to 31.

The Guava map factory fixture cleanup tightens the count from 31 to 29. The
self-query report no longer reports `6b3b0c88a12efe80`, the repeated
`ImmutableMap.of` hard-negative IL/evidence builder across semantic evidence,
value-graph, and strict-exact tests, or `f2646ca6f31a0c0b`, the identical
unsupported-arity `eleven_entry_payloads` helper. `nose_semantics::test_support`
now owns the shared Guava map fixture, including import evidence and Guava
LibraryApi occurrence provenance, while callers keep their axis-specific root
shape, Unit metadata, and span-line choices. The already reviewed tiny `sp` test
helper representative moves from `e46ab190592b0850` to `c2c6dbcb3016eb40`; it
still has no meaningful shared removable body. No production family appears, so
the baseline budget is tightened to 29.

The callee-dependency matcher policy-helper cleanup keeps the reviewed
default-surface count at 29. The span matcher now names the repeated free-name
proof plus shadow-safety check and the static receiver import plus shadow-safety
check as local helpers. The remaining named-callee/static-import matcher family
moves from `dbbb03b3c0fa93e8` to `95e83331abfa623f`, with the shared body reduced
from 21 to 18 lines and varying spots from 9 to 7. It is still same-file
policy-shape similarity rather than a clearer shared abstraction, so no new
budget is accepted.

The admission-resolver dogfooding debt burn-down (#679) tightens the count from
29 to 26. The self-query no longer reports three avoidable test-fixture
families: `f88aeebdec4f2c68`, the Rust `HashMap::from` call/span pack-provenance
pair; `e6d039006310127f`, the Java `Map.of` call/span pack-provenance pair; and
`7c1aef5590dfeefc`, the JavaScript `Set`/`Map` constructor pack-provenance pair.
Those tests now share narrow admission-provenance helpers that preserve the
raw-shape, missing-dependency, wrong-pack, wrong-producer, external-emitter, and
admitted-case assertions with resolver-specific failure labels. The already
reviewed Java collection factory call/span scaffold remains visible but moves
from `e3fa2e4c707e342a` to `eb2f9fe7da72f8dd` because line movement changed the
representative span; its members and judgment are unchanged. No production code
or query hot path changed, so no runtime degradation is accepted.

The proof-carrying frontier gate keeps the count at 26. Adding
`bench/type4/proof_carrying_frontier.py` shifts the reviewed cross-engine
candidate-pair enumeration representative from `cc48beefc6a85976` to
`ec66a9b9f2569018`. The current family is still
`crates/nose-markdown/src/fingerprint.rs::candidate_pairs` paired with
`crates/nose-detect/src/candidates.rs::anchor_candidates`, with the same
judgment as the post-0.17.0 runtime pass: visible cross-engine algorithm debt,
not a reason to introduce a lower-layer utility dependency for one helper. No
new budget is accepted.

The numeric-clamp proof-facts slice moves the reviewed default-surface count
from 26 to 27 after deduping the avoidable test-helper family
`b1d3bffa405a6386` in the new clamp proof fixtures. The remaining new family
`d9eaf862103c02a7` is a production whole-impl span between
`interp/exec.rs` and `value_graph/control/statements.rs`: the drilldown reports
only 16 shared lines across roughly 270-line `NodeKind` dispatchers, with 14
varying spots. This is detector span noise from two intentionally independent
statement walkers, not a useful base class/helper extraction; coupling the
interpreter to the value-graph builder would make the boundary worse. The
budget is raised to 27 for this reviewed span-noise family.

The Python loop/De Morgan detector admission moves the reviewed default-surface
count from 27 to 30. The new logical De Morgan plus literal-absence
canonicalization improves nose's own near-channel enough to surface three
pre-existing production families: `856ea94f585f0c67`, the integer and float
binary operator dispatchers in `interp/ops.rs`; `f918559454acf9c4`, the Java map
factory enum projections across constructor contracts and LibraryApi rows; and
`ea682c9db2126d8a`, the language profile/type-domain vocabulary projections.
These are real review signals, but none is useful to extract in this PR:
numeric dispatch keeps integer wrapping, float IEEE, and division/modulo
boundaries explicit; Java map factory projections intentionally keep argument
domain, contract-key, and pack-id vocabulary separate; and the language profile
matches are small exhaustiveness boundaries over different semantic surfaces.
The budget is raised to 30 for this detector-improvement surfacing, not for new
avoidable duplication.

The dense-literal TypeScript `every` proof-boundary slice keeps the reviewed
default-surface count at 30. The first CI pass surfaced avoidable draft
duplication: repeated JS-like language predicates and normalize idiom fixture
scaffolding. The shared `nose_semantics::js_like_lang` predicate and the common
normalize test module builders remove those families before baseline update.
The only remaining drift is representative churn: `44bfd76822ddbe95` no longer
reports and `2fb6d5f9c8c6d045` appears for the same reviewed value-graph
collection span-noise class, now represented by a broad
`collections/cardinality.rs` impl span and a small `collections/reductions.rs`
span with only two shared lines. This is still detector span noise, not a
useful collection-policy abstraction. No new budget is accepted.

The option absence-channel identity slice moves the reviewed default-surface
count from 30 to 31. The first pass surfaced an avoidable null-presence semantic
query fixture scaffold; switching that test to the shared `make_temp_dir` /
`write_files` helpers removed it before baseline update. Two remaining deltas
are representative churn for already reviewed semantic-query harness families:
`98f5617cbcf09658` moves to `1c3ae05377f90f1c` for the `typeof`/literal-key
boundary scaffold, and `e91ec2b8c9d99c30` moves to `b59e5826da2acff8` for the
sequence/import/static-builtin scaffold. The only new family is
`770bd29db214f114`, a tiny production match-shape overlap between
`method_receiver_domain_requirement` and `method_receiver_contract_key` after
adding `RubyCoreNilPredicate`. Those functions intentionally project the same
closed enum into different domains: semantic receiver requirements versus
stable LibraryApi contract keys. Sharing them would couple two separate policy
tables and make exhaustiveness less explicit. The budget is raised to 31 for
this reviewed enum-projection span, not for avoidable duplication.

The accepted-pair endpoint coverage fix (#817) keeps the reviewed default-surface
count at 31. Compact accepted-edge tracing added ahead of
`candidates.rs::anchor_candidates`, moving that function's source span and the
already reviewed cross-engine candidate-pair enumeration representative from
`ec66a9b9f2569018` to `0f873b1c184596cb`. Its members remain
`nose-markdown`'s `fingerprint.rs::candidate_pairs` and `nose-detect`'s
`candidates.rs::anchor_candidates`; this is representative-ID churn for the same
visible cross-engine algorithm debt, not a new duplicate family. No new budget is
accepted.

The HOF callback-purity slice (#794) tightens the reviewed default-surface count
from 31 to 30. The first self-query reported 32 families, including two
avoidable helper families introduced or enlarged by this work. Three modules
were repeating the span projection already owned by `EvidenceAnchor::span`, and
four crates maintained equivalent byte-range containment functions. Removing
those wrappers and adding the domain-neutral `Span::contains` method eliminates
the new `3929d0b5bb2cdef6` / `d25a506b4942c20e` findings and the stale accepted
evidence-anchor representative `734ee4c50e4d001e`.

The final 30-family report contains three reviewed representative moves:
`2a5aa3db45d33592` becomes `1faed9f36902890e` for the existing
builder/value-DAG whole-impl span after the containment cleanup;
`ac31c3c9bc390d55` becomes `af4b6d3f13df0fcb` for the per-frontend
call/constructor/enum-constant lowering family; and `ebf5e40476ceff32`
becomes `6bd7fd9ff22dcd0f` for the per-language expression-dispatch family,
now also represented by Ruby after its source-boundary hardening. These remain
the previously reviewed language-frontend parallelism and value-graph span-noise
classes. The old string-affix fixture family `f4bd533cf627ba92` no longer crosses
the substantial threshold. The sole new accepted representative,
`a679fd9cdbda1be2`, is a broad whole-impl match between the 489-line general
operator-semantics implementation and the 17-line callback literal-domain
matcher: only four literal projection lines are shared/removable, while the
callback matcher deliberately preserves the narrower Number/BigInt and
effect-closure policy. Sharing that policy would weaken the boundary rather
than clarify it. With the real helper duplication removed and one stale family
gone, the budget is tightened to 30.

The Swift `compactMap` option-emission slice (#795) tightens the reviewed
default-surface count from 30 to 29. The first self-query showed two apparent
new test-family IDs because the new strict-exact regression was inserted ahead
of existing receiver tests. Moving that regression after the existing tests
preserves the accepted HOF-demand and receiver-domain representatives. A final
boundary-hardening run then exposed real repeated setup across four new
cross-file `compactMap` corpus tests and pushed the pre-existing
`lower_expr`/`lower_pattern_value` Swift lowering overlap over the substantial
threshold. A shared corpus assertion helper removes the repeated setup; routing
expression-shaped patterns through `lower_expr` with guard-clause control flow
removes the overlap without adding a high-parameter abstraction. The only final
baseline delta is that the pre-existing
`interp/ops.rs::int_bin` / `float_bin` dispatcher family
`856ea94f585f0c67` no longer reports after the FilterMap semantic changes; a
member-set comparison against `origin/main` confirms that all other 29 families
are unchanged. No new duplication is accepted, so the stale family is removed
and the budget is tightened to 29.

The Swift one-level `flatMap` slice (#796) keeps the reviewed default-surface
count at 29. The final release-binary gate matches every accepted family ID in
`scripts/duplication-baseline.json`; the dedicated FlatMap callback obligation,
lexical parameter resolution, non-plain callback markers, raw-selector exact
guard, Swift dispatch barriers, cross-file tombstones, focused fixtures, and
generated proof artifacts introduce no substantial default-surface family. No
new duplication or budget change is accepted.

The guarded `flatMap` aggregate slice (#797) moves the reviewed default-surface
count from 29 to 30. Its first self-query exposed `2284c1cbcb9277f1`, repeated
temporary-corpus setup across the new cross-file Swift `filter` and
`allSatisfy` boundary tests. Routing those cases, along with the existing
`flatMap` and `compactMap` cases, through a narrow method-contract assertion
helper removes that avoidable test family before the baseline update.

The sole remaining delta is `856ea94f585f0c67`, the pre-existing
`interp/ops.rs::int_bin` / `float_bin` dispatcher family already reviewed during
the Python loop/De Morgan admission. Neither member changes in #797. The new
aggregate semantic admission shifts nose's self-query fingerprints enough for
the family to cross the value >= 40 boundary again after it had fallen below
that boundary in #795. Integer wrapping and divide/modulo checks still differ
materially from float IEEE behavior, so extracting their ten shared dispatch
lines would obscure rather than simplify the numeric boundary. The reviewed ID
is restored and the budget is raised to 30; no new avoidable duplication is
accepted.

Final reducer-cardinality hardening also moves the previously reviewed
value-graph collection whole-impl span-noise representative from
`2fb6d5f9c8c6d045` to `cf7e3e2870c92ccb`. The replacement pairs the 384-line
`cardinality.rs` `impl Builder` span with a ten-line slice in `reductions.rs`,
sharing only two lines. That is not a useful shared abstraction; it is
representative churn caused by the new fail-closed reducer guards. The family
count remains 30, so no additional budget or avoidable duplication is accepted.

The bounded #829 stabilization pass tightens the reviewed default-surface count
from 30 to 29. The removed test family `85074f64d038d1a0` repeated the complete
Rust `Map.get(...).unwrap_or(...)` evidence setup across one positive and two
adjacent hard negatives. A test-only fixture now owns the shared IL and evidence
construction while each test retains its observable admission assertion. The
fixture exposes only the two behavior-defining variations: whether map-domain
proof belongs to the call receiver, and the nested `MapGet` source arity. No
production policy is shared, no family is added, and the three focused tests
still exercise receiver dependency, arity, and builtin-kind boundaries. The
stale ID is removed and the budget is tightened to 29.

The #821 connected-witness closeout tightens the count from 29 to 28. Its first
self-query surfaced repeated async-await oracle-exclusion setup across the
obligation and classification tests; `await_oracle_exclusion_report` now owns
that shared project/report fixture, so the new connected family is removed.
Three remaining deltas are representative churn for reviewed families:
`0f873b1c184596cb` -> `17e10a85fc7439bc` for Markdown/detect candidate-pair
enumeration, `6bd7fd9ff22dcd0f` -> `1c0371a3681dc8ca` for cross-frontend
expression dispatch, and `af4b6d3f13df0fcb` -> `f6d422cfc56ae976` for
call/constructor/enum-constant lowering. The old numeric dispatcher
representative `856ea94f585f0c67` no longer crosses the threshold. No new
avoidable duplication is accepted, and the budget tightens to 28.

The #832 bounded same-unit route keeps the reviewed count at 28. Adding the
separately priced same-unit candidate arm shifts `anchor_candidates` in
`candidates.rs`, so the existing Markdown/detect candidate-pair enumeration
representative moves from `17e10a85fc7439bc` to `8462d08908be9e8a`. The members
remain exactly `fingerprint.rs::candidate_pairs` and
`candidates.rs::anchor_candidates`; the replacement shares ten lines across
roughly 50-line spans and still carries five presentation parameters. No new
family, budget, or useful shared abstraction is accepted.

The #842 generated-provenance slice moves the reviewed count from 28 to 29. Its
only final delta is `856ea94f585f0c67`, the pre-existing
`interp/ops.rs::int_bin` / `float_bin` dispatcher family; neither member changes
in #842. The source-aware CLI, fold, and evidence additions shift nose's
self-query fingerprints enough for this reviewed family to cross the value >=
40 boundary again. Integer wrapping, division/modulo, floor, and bitwise
semantics still differ materially from float IEEE behavior, so sharing the ten
common dispatch lines would blur rather than clarify the numeric policy
boundary. Reusing the existing `fam_at` helper keeps the new surface-selection
test scaffolding small without introducing another substantial family. The
accepted ID is restored and the budget is raised to 29; no new avoidable
duplication is accepted.

The #843 declaration-only type-contract slice tightens the reviewed count from
29 to 28. The only gate delta is again `856ea94f585f0c67`, the existing
`interp/ops.rs::int_bin` / `float_bin` dispatcher family; neither numeric
member changes in #843. The language-neutral surface classifier, focused
frontend boundary corrections, and their tests shift nose's self-query
fingerprints enough for this representative to fall below value 40. All other
28 accepted IDs remain exact, and no new substantial default-surface family is
introduced. The stale ID is therefore removed and the budget tightens without
accepting new duplication.

The #857 exclusion-attribution slice moves the reviewed default-surface count
from 28 to 29. Structured first-blocker propagation changes the oracle
interpreter evaluator and statement-walker spans, so the two existing
whole-implementation span-noise representatives move without changing their
members: `149bb759833d2d51` becomes `20d66ad9ef0c1f42` for
`interp/eval.rs` and `value_graph/eval/core.rs`, while `d9eaf862103c02a7`
becomes `30ae71e90215f0cc` for `interp/exec.rs` and
`value_graph/control/statements.rs`. These remain intentionally independent
execution models; sharing their 9- and 16-line dispatch skeletons would couple
oracle interpretation to exact-fingerprint construction.

The only count increase is `856ea94f585f0c67`, the pre-existing
`interp/ops.rs::int_bin` / `float_bin` dispatcher family already reviewed in
the Python loop/De Morgan and generated-provenance slices. Capability-specific
unsupported outcomes shift the self-query fingerprints enough for it to cross
value 40 again. Integer wrapping, division/modulo, floor, and bitwise semantics
remain deliberately separate from float IEEE behavior, so extracting the ten
shared dispatch lines would blur the soundness boundary. No new avoidable
duplication is accepted; the two representative IDs are replaced and the
budget is raised to 29 for the returning reviewed family.

The #858 final JavaScript Number review tightens the reviewed count from 29 to
27. The long-standing field-state test fixture family `90809d0e27461ac4` is
removed by giving the interpreter tests shared helpers for `this.field` IL
construction and Java fixture finalization; each test still owns its distinct
read, write, error, ordering, and evidence assertions. The pre-existing numeric
`int_bin` / `float_bin` dispatcher representative `856ea94f585f0c67` falls
below value 40 after the Number-result hardening shifts the self-query, so its
stale ID is removed without accepting a replacement.

The remaining two deltas are representative churn for the same independent
oracle/value-graph implementation pairs reviewed in #857:
`20d66ad9ef0c1f42` becomes `1a27aef1c8aa5d25` for `interp/eval.rs` and
`value_graph/eval/core.rs`, while `30ae71e90215f0cc` becomes
`0028e1c168824352` for `interp/exec.rs` and
`value_graph/control/statements.rs`. Their members and rationale are unchanged;
no new family is accepted, and the budget is tightened to 27.

The bounded #859 oracle expansion keeps the reviewed count at 27. The existing
small-predicate family moves from `2584eb6878354c38` to `53dc1560776f2450` after
the retained Swift String and parameter-shape evidence shifts self-query spans.
Its members remain `css.rs::is_selector_kind`,
`python/expressions.rs::is_op_tok`, and `type_domain.rs::rust_integer_type`;
they are three unrelated vocabulary predicates with zero shared lines and no
useful common abstraction. No new family or budget is accepted.

The #859 closeout split tightens the reviewed count from 27 to 26. Moving the
oracle projection tests and Swift String proof helpers into focused modules
brings all touched Rust files below the 599-line default ceiling. That source
layout shift also moves the pre-existing `int_bin` / `float_bin` dispatcher
representative `aa2b95cf822a1cd2` below the value-40 duplication threshold;
neither numeric policy changes. The stale ID is removed and the budget tightens
without accepting a new family or file-length exception.

The #861 formal proof-coverage pass keeps the reviewed count at 26. Adding a
source claim marker inside `value_graph/field_state.rs` moves the previously
reviewed whole-impl span-noise representative from `318c7eb92b77189f` to
`90373a49a4b8174d`. Its members remain `field_state.rs` and
`stdlib/bindings.rs`, with one shared line and one removable line across
unrelated value-graph helpers. No useful common abstraction or new duplication
is introduced, so the representative ID changes without a budget increase.

The #854 divergent-edit closeout raises the reviewed count from 26 to 27 as a
consequence of restoring the ordinary-query accepted-coverage contract that
#850 had unintentionally changed. The restored folding behavior moves the
already reviewed Markdown/detect candidate-pair representative from
`8462d08908be9e8a` to `3fefab5ac16598ec`; its only members remain
`fingerprint.rs::candidate_pairs` and `candidates.rs::anchor_candidates`. It
also makes the long-standing `int_bin` / `float_bin` dispatcher family
`aa2b95cf822a1cd2` cross value 40 again. Neither pair was introduced or edited
by #854. Sharing either pair would couple independent engines or numeric
policies for the sake of incidental structure, so no new abstraction is
accepted. The baseline records the corrected detector behavior rather than
hiding the query-compatibility fix.

The #870 semantic-pack epic closeout keeps the reviewed count at 27. Its first
self-query found one avoidable test family: the external-exact CLI fixture and
the v1 compiler unit fixture each carried a nearly complete inline manifest.
The CLI test now derives its isolated FastList scenario from the shipped Vavr
v1 reference manifest, then changes only the pack-specific coordinates and
fixture names. All six exact-lane tests retain their source, receipt, stale,
resource, and symlink assertions, while family `346987af8dd29546` disappears.

The final ID delta replaces the returning numeric `int_bin` / `float_bin`
representative `aa2b95cf822a1cd2` with `2bca2e8582b7d7a7`, a broad whole-impl
overlap between `SemanticPackNearRegistry` and
`SemanticPackExternalExactRegistry`. The two registries share 21 lines across
roughly 200-line implementations, but own different trust mechanics: near
builds protocol evidence and joins builtins, while exact requires a receipt,
records separate assurance, and adds kernel evidence to the corpus. A common
base registry would couple those security boundaries for incidental structure.
The members are kept separate, the stale numeric ID is replaced, and no budget
increase or new avoidable duplication is accepted.

The post-#872 completion audit raises the reviewed count from 27 to 28. The
bounded mutation/oracle additions shift self-query fingerprints enough for the
long-standing `interp/ops.rs::int_bin` / `float_bin` dispatcher family
`aa2b95cf822a1cd2` to cross value 40 again; neither function was changed by the
CI-contract repair. The family shares ten dispatch lines, but integer wrapping,
floor/modulo, and bitwise semantics deliberately differ from float IEEE
arithmetic and unsupported-operation behavior. Extracting a common numeric
dispatcher would couple those soundness policies for incidental structure, so
the already reviewed family is restored to the baseline rather than hidden by
an abstraction. No new avoidable duplication is accepted.

The #873 portable-artifact and layered-CAS work tightens the reviewed count from
28 to 27. The new cache modules and raw/resolved lowering boundary shift the
self-query fingerprints enough for the same long-standing `int_bin` /
`float_bin` dispatcher representative `aa2b95cf822a1cd2` to fall below value 40;
neither numeric function changed. No replacement family appears, so the stale
ID is removed and the budget tightens without accepting new duplication.

The #874 dependency-aware invalidation closeout moves the reviewed count from
27 to 28. Its first self-query exposed `feeab17bbf2ef795`, a real production
duplication between export-surface canonicalization and portable-cache
relocation: both independently enumerated every `EvidenceKind` payload that
carries a source span. `EvidenceKind::map_spans` now owns that domain operation,
so a new span-bearing evidence variant cannot make the two consumers drift and
the avoidable family no longer reports.

The two remaining deltas are previously reviewed families. The long-standing
`interp/ops.rs::int_bin` / `float_bin` dispatcher `aa2b95cf822a1cd2` crosses
value 40 again even though neither numeric function changed. Integer wrapping,
floor/modulo, bitwise, and unsupported-operation policy remains intentionally
separate from float IEEE behavior, so no common dispatcher is introduced. The
context/export assignment-counting representative moves from
`31843a5052bcb8fe` to `fbb4f5bc351a745e` after line movement in
`module_imports/exports.rs`; its three members and all metrics are identical,
including only two shared lines across 204 reported lines. No new avoidable
duplication is accepted; the budget increase records only the returning numeric
policy family.

The #876 transactional-store closeout keeps the reviewed count at 28. The
cache and accepted-coverage source movement changes the representative ID of
the already reviewed cross-engine candidate enumeration family from
`3fefab5ac16598ec` to `0225963d07a476fe`. Its only members remain
`nose-markdown::fingerprint::candidate_pairs` and
`nose-detect::candidates::anchor_candidates`; the family still shares ten lines
across independent Markdown and semantic-detection candidate engines. No new
duplication or budget is accepted.

The #877 policy-base integration closeout tightens the reviewed count from 28
to 27. Splitting the cache implementation into focused source modules changes
the self-query fingerprints enough for the long-standing
`interp/ops.rs::int_bin` / `float_bin` dispatcher representative
`aa2b95cf822a1cd2` to fall below value 40; neither numeric policy was changed.
No replacement family appears, so the stale ID is removed without accepting
new duplication.

The #878 watch-session integration moves the reviewed count from 27 to 28. The
new session and incremental-orchestration modules shift nose's self-query
fingerprints enough for the same long-standing `interp/ops.rs::int_bin` /
`float_bin` dispatcher representative `aa2b95cf822a1cd2` to cross value 40
again; neither function was changed. The family shares ten dispatch lines, but
integer wrapping, floor/modulo, bitwise, and unsupported-operation policy must
remain separate from float IEEE arithmetic. Extracting a common dispatcher
would couple those soundness boundaries for incidental structure, so the
already reviewed family is restored to the baseline. No new avoidable
duplication is accepted.

The #943 final release candidate keeps the reviewed count at 28. Two deltas are
representative churn with identical members and metrics: the Markdown/detect
candidate enumeration family moves from `0225963d07a476fe` to
`0fba8db9b311bd86`, and the context/export assignment-counting family moves
from `fbb4f5bc351a745e` to `fa4513e797e66fbd`. The former still contains only
`fingerprint.rs::candidate_pairs` and `candidates.rs::anchor_candidates`; the
latter still contains the value-graph context impl,
`collect_statement_exports`, and `assignment_name_counts` with two shared
lines across 204 reported lines.

The previous builder/value-DAG whole-impl span `c7af525b1b9ed3af` falls below
the substantial threshold. Its replacement `22b278f1f3e6c0e7` contains
`preload_files` and `preload_base_unit_projections`, the two sequential phases
of divergence witness preloading. They share the bounded base-site traversal
but own different work: the first materializes whole file projections and the
second projects selected units from those files. Keeping the phases explicit
avoids hiding their different caps, caches, and parallel work behind a release-
only abstraction. This is accepted same-file performance-pipeline debt on the
already measured candidate, not a budget increase; the gate remains at 28.

The post-v0.20 quality cleanup moves the reviewed count from 28 to 29. The
tree-sitter 0.26 migration centralizes dynamic child-index conversion in a
frontend adapter. Its added imports move two existing cross-frontend
representatives without changing their members or metrics:
`1c0371a3681dc8ca` becomes `0ad48a9c8c816e67` for expression dispatch, and
`f6d422cfc56ae976` becomes `3157af5787fd407a` for
call/constructor/enum-constant lowering.

The remaining new representative, `c2698e293c4c4d57`, appears after
declaration classification moves out of `surfaces.rs`. It groups seven
pre-existing surface-policy functions on only two shared function-signature
lines; the functions otherwise decide distinct generated, declaration,
actionability, and CSS-pipeline policies. A common helper would join unrelated
policy boundaries without owning shared behavior, so this span noise is
reviewed instead of extracted. No avoidable duplication is accepted; the
explicit baseline rises by one to 29.

The five-part post-v0.20 quality follow-up keeps the reviewed count at 29.
Typed Java API reference policy moves three existing representatives without
changing any family members. The method-receiver policy-table family moves
from `770bd29db214f114` to `0b51b6310b2f7504`, and the four-member Java map
factory projection family moves from `f918559454acf9c4` to
`9cc68991edd9e364`; both retain identical metrics. The callee-dependency
matcher family moves from `95e83331abfa623f` to `6f76ca34bf54735e` with the
same two functions and 18 shared lines, while the typed request refactor
reduces its reported duplicate span from 81 to 66 lines. No new family or
avoidable duplication is accepted, so the budget remains 29.

The final post-v0.20 quality follow-up also keeps the reviewed count at 29.
Collapsing Java type resolution to the single policy supported by library API
contracts moves the same three representatives again. The method-receiver
policy-table family moves from `0b51b6310b2f7504` to `faaaa56b67e0870a`, and
the four-member Java map factory projection family moves from
`9cc68991edd9e364` to `8d25d95857065748`; both retain identical members and
metrics. The callee-dependency matcher family moves from `6f76ca34bf54735e` to
`6ea43f3112542ece` with the same two functions, 66 duplicate lines, 18 shared
lines, and value 48.114. Removing the unused policy branches reduces only its
mean semantic size from 89 to 85. No new family or avoidable duplication is
accepted, so the budget remains 29.

The post-readiness CI and CLI-test-support cleanup tightens the reviewed count
from 29 to 28. Splitting the CLI test-support facade into focused fixture,
process, and query modules changes the self-query corpus enough for the
long-standing `interp/ops.rs::int_bin` / `float_bin` dispatcher representative
`aa2b95cf822a1cd2` to fall below value 40; neither numeric function changed.
No replacement family appears, so the stale ID is removed without accepting
new duplication.

The responsibility-boundary refactor restores the reviewed count from 28 to
29 without introducing extractable duplication. Moving value-domain operator
policy into its owning module changes the previously reviewed broad
operator-impl/callback-literal representative from `a679fd9cdbda1be2` to
`f1d4dd2de41aca2e`; it still shares only four literal-projection lines with the
17-line callback matcher, whose narrower Number/BigInt and effect-closure policy
must remain independent. The same self-query layout change makes the unchanged
`interp/ops.rs::int_bin` / `float_bin` representative `aa2b95cf822a1cd2`
cross value 40 again. Those functions share ten dispatch lines, but integer
wrapping, floor/modulo, bitwise, and unsupported-operation policy remains
deliberately separate from float IEEE behavior. The baseline records the
returning reviewed family and representative churn; its budget remains 29.

The admission-test DSL follow-up tightens the reviewed count from 29 to 28.
Java `List.of` call and span resolvers previously duplicated the same five-step
provenance contract: raw-shape rejection, missing-dependency rejection, wrong-
pack rejection, wrong-producer rejection, and successful admission. A shared
contract fixture now owns that lifecycle while small `Call` and `Span` adapters
retain their distinct result assertions. The self-query removes family
`eb2f9fe7da72f8dd`; no replacement family or representative churn appears.

The contract-fixture and Java Map policy cleanup tightens the reviewed count
from 28 to 20. A single semantic-query fixture now owns temp-project lifecycle,
query execution, the one-family invariant, and positive/negative membership;
this removes `b59e5826da2acff8`, `1c3ae05377f90f1c`, and
`8d3e36bdd11cf2c0`. Domain fixtures remove four more copied workflows:
Call/Node Rust `Some` provenance (`3cdf8f9a869d1932`), binding-domain evidence
ordering (`ea0bb003c4b01bf8`), import-fact provenance and ambiguity
(`c8961b547fcb59c7`), and cross-crate pull-lazy `map`/`len` demand setup
(`d836cac640ba27ba`). Finally, Java Map factory stable keys, pack ownership,
positional arity, and result-domain arity now derive from one policy row, which
removes `8d25d95857065748`.

Two accepted families change representative IDs without changing their review
outcome. Adding the shared binding-domain fixture adds one more three-line span
helper to the zero-removable test utility family, moving
`c392c8b50a07d6b8` to `97f69f1bf638e2d7`. Moving Java Map policy changes line
coordinates for the existing six-shared-line method-receiver policy family,
moving `faaaa56b67e0870a` to `f315bdc04ec06036`. No new avoidable family is
accepted.

The focused responsibility follow-up reduces the reviewed count from 20 to 16
while retaining the explicit budget ceiling of 20. C, Java, and Ruby ternaries
now share their common field-coordinate lowering, and ordinary call argument
lists share one CST adapter while callee identity and language-specific special
arguments remain local. This removes the cross-frontend expression-dispatch
and call/constructor representatives `0ad48a9c8c816e67` and
`3157af5787fd407a`. A typed callee-dependency query and one identity matcher now
own named, imported, Java static/constructor, and Ruby require proof dispatch,
removing `6ea43f3112542ece`. Finally, normalize producer negatives and semantics
consumer selector negatives use one direct-function call-target contract
fixture, removing `f6a2c8af9c3fd791`. Promise settlement tests now use a small
evidence DSL and focused direct-return support modules; that change improves
scenario readability without adding or accepting a replacement family.

The full-project review follow-up reduces the reviewed count from 16 to 15,
with the existing budget ceiling of 20 unchanged. Clean LSH, exact-value,
anchor, and incremental candidate generation now share `lsh::bucket_pairs`.
This removes the candidate-enumeration family `0fba8db9b311bd86`; the initial
full-pair fix had temporarily added `exact_value_candidates` to that existing
family, so the shared iterator removes the duplication instead of accepting it.
The six three-line test span helpers retain identical members and metrics
(value 75, zero removable lines); the evidence append API changes one member's
line coordinate and moves `97f69f1bf638e2d7` to `08bef91578054823`. No new
avoidable family is accepted.


## Exploration consistency and advice follow-through (2026-09-05)

An interactive nose-on-nose pass started at `nose --help` and `nose query .`, then
followed production, directory, witness, family and saved-analysis navigation. The
original `path~crates scope=prod top=0` population changed from 339 to 336 families
when only `sort=value` changed (11 IDs disappeared and eight appeared). Canonical
opportunity folding now precedes display ordering; sorting is a view operation.

A zero-invariant source match was ranked first and given an extraction proposal.
Extractability now requires source invariants for same-language families, and empty
or punctuation-only skeletons explain their lack of extraction support. Cross-language
helper containment remains useful evidence, with comparison advice instead of an
unestablished direct call. Scope now inherits native Rust test attributes and conventional
test-function/module spans, including cached syntax regions; `_tests` path components
cover conventional out-of-line test helpers. Arbitrary module/configuration resolution
is not claimed.

Two independent read-only agents explored the updated CLI. They confirmed stable
production selection under value/extractability sorting, actionable import-evidence and
shadow-guard candidates, and a common Python audit-module loader. Comparison dogfooding
used historical CLI sources: 141 observations narrowed to two rechecks and 139 retained;
fresh captures, JSON/human drilldowns, explicit budget recovery, empty-filter recovery,
and non-overwriting capture writes all behaved as advertised. Debug runs provided no
performance evidence.

Their reproducible remaining concerns were accepted: connected-core counts now have
their own dashboard bucket/link; `full` lists all family locations and compact views
name omissions; emitted filters retain shell quoting and JSON list navigation retains
its selection; test helper path conventions and punctuation-only advice were tightened;
group comparison headings distinguish groups from observation rows. Detailed capture
context lives behind `full`, while incomplete-source diagnostics remain immediately
visible. These improvements change exploration/advice, not authorization to rewrite code.


The substantial-near ratchet was reviewed after these corrections: 18 current default
families, within the unchanged budget of 20. The checked baseline contained 15 IDs
(the operating guide's previous count of 16 was stale). Six now-visible IDs were inspected:

| Current ID | Review |
|---|---|
| `3e7649541676178b` | The previously accepted detect/markdown `UnionFind` implementations; a representative-ID change from `e633f3912604730d`, still a separate cross-crate utility decision. |
| `60f0dd6d98436972` | The previously accepted `int_bin` / `float_bin` pair, replacing `aa2b95cf822a1cd2`; numeric policies remain distinct. |
| `49724f843a830a5a` | Existing `Project` harnesses in analysis-changes/region tests; whole-impl overlap, with distinct capture and query workflows. |
| `9f4c7edd3f5ece8d` | Existing cross-layer binding/export/name-count traversal family, sharing two source lines across three members; retain as observed debt, not a clean helper proposal. |
| `09685d6df25416a9` | Six existing source-region CLI test scenarios; zero shared source lines across all members, so no supported common extraction. |
| `71a57945b885ee02` | Existing capability report/type versus flag-map family, with one shared source line; not a supported common helper. |

`fa4513e797e66fbd` moves to the reviewed binding/export/name-count representative `9f4c7edd3f5ece8d`. No member of the
six newly listed families was introduced by this exploration correction. The accepted
set was replaced with the reviewed current IDs without increasing its budget.


A bounded release recheck caught two additional witness-navigation defects: `connected`
was understood by matching but rejected by filter validation, and filtered views could
reveal slices absent from the dashboard's representative counts. Parsing/matching now
share one alias table (including canonical evidence names); advertised drilldown counts
reuse the target selection logic and explain slice recovery. No evidence kind is silently
combined with another kind to make a navigation count appear consistent.


## Source inspection and reusable caller review (2026-09-05)

The next nose-on-nose pass exercised source-backed review and member facets. A capture
of `crates/nose-cli/src` admitted 141 families from 178 files with complete coverage.
Production exploration still exposed the 21 shared lines in import-evidence helpers
(`94ff34eef4cb8ff1`). Its two directory member groups opened with exactly their advertised
counts. Explicit source inspection verified captured buffers and selected regions;
a caller-owned deferred review was written and reloaded with one applicable observation.
Local artifacts live under ignored `target/review-dogfood/`; these debug runs do not
establish a performance result.

Behavioral regression cases cover unique moves, simultaneous ambiguous moves, added
copies, content/scope changes, incomplete search, unrelated captures, conflicting decisions,
non-overwriting writes, stale sources, explicit historical directories, source-line diffs
and symlinks escaping the selected base. Ordinary family assessment separates extraction
support from witness strength. Member filtering retains complete-family identity/metrics,
and source scope/fold recovery explanations remain observable. No review record affects
baseline acceptance or gates.

The reviewed substantial-near set decreases from 18 to 17 within the unchanged budget
of 20. `b9a6d490a71811d2` replaces `49724f843a830a5a`: the same pre-existing Project
harnesses in analysis-changes and region tests; adding a test-module declaration moved
coordinates without changing either harness. `95335d85da8e217a` replaces the previous
capability table/type representative `71a57945b885ee02`: capability construction and flag
registration share one common syntax line, which the assessment correctly labels as
insufficient extraction support. The unchanged `int_bin` / `float_bin` pair represented
by `60f0dd6d98436972` falls below the threshold; this is corpus-sensitive ranking drift,
not removal of those deliberately distinct numeric policies. Shared CLI argument replay
was extracted for divergence and member navigation instead of accepting a new copied
implementation. No new avoidable duplication is accepted.


## Evidence without edit instructions (2026-09-05)

External CLI exploration of Craken exposed a cross-language comparison hint followed by
an imperative extraction proposal. Human, Markdown and JSON now share bounded source
observations; origin and helper hints direct inspection without deciding reuse or intent.
`full` requests the selected family's existing graded witness and exposes pair identities,
source coordinates, missing members and truncation. Zero literal overlap retains the
independent detector witness. Source text in this view is explicitly live/unverified;
verified historical text remains the saved-analysis source workflow.

Regression cases cover cross-language output consistency and executable detail navigation,
zero-overlap exact relations, review identity, insertion coordinates, sample limits,
unreadable sources, truncated regions and unavailable ranges. The Craken recheck covers
CLI parsers (`ebe366f1cd160802`), differing menu placement conditions (`342ad39c250b`),
zero-overlap exact markup (`9ae540e0ee6c`), and storage exception wrappers (`63d1edcee080`).
The comparison reports differences without declaring them bugs or intentional policies.

The substantial-near gate remains 17 families within budget 20. Capability registration
adds one flag, moving the already-reviewed capability construction/table representative
from `95335d85da8e217a` to `31f859c73ff8ce77` (one common syntax line). This is the same
accepted pair, with no new avoidable duplication. Ranking inputs and detector semantics
are unchanged; source display placeholders now say varying region rather than parameter.


The ranking diagnostic used the checked v7 labels through the existing strict live v10
adapter (the frozen historical adapters were not edited), with fixed dev/heldout pairs:
alacritty/tokei, requests/flask, chi/gin, gson/jsoup, rack/sidekiq, axios/ky, lua/cmark,
and swift-log/swift-metrics. All 488 previously recovered worthy labels remained recovered.
This is a 16-repository diagnostic, not a full-corpus qualification: the full attempt hit
Alamofire's candidate-work limit even at 256 million pairs. The fixed panel used the default
candidate limit. Its 500-resample bootstrap had overlapping intervals: native P@10 was
50.00% (40/80) dev and 71.25% (57/80) heldout; the historical anti-unification reranker
reported 59.68% (37/62) and 67.69% (44/65). The rerank denominators differ because fewer
newly selected rows have labels, so these are not paired superiority estimates. There is
no supported ranking improvement to adopt. Craken's 183 production-family IDs and order
also remained identical. Local diagnostic artifacts are in `/tmp/nose-evidence-dogfood/`
and `/tmp/nose-evidence-ranking.json`; the harness records its own and both adapters' hashes.


## Independent Cortex exploration follow-up (2026-09-05)

Two agents explored Cortex independently from tasks alone. Their sessions exposed silent
numeric-filter failures, lost detection options in navigation, an unhelpful candidate-budget
stop, advanced-first help, missing selected-member source bodies and raw `None` coordinates.
Numeric filters now reject unsupported operators and non-finite/malformed operands before
analysis. Dashboard, group and list commands share option replay, including mode, exclusions
and cache settings. Group JSON supplies executable next commands. Help starts with the basic
filter/group/open workflow. Explicit member filters with `full` show bounded live source with
line numbers, while unavailable structural coordinates have a human explanation.

The release CLI recheck on Cortex `0baac123` retained the excluded dashboard's 2,013 scanned
files and 724 families. Every dashboard next command executed; the worker directory group
opened its slice under the same exclusion. Explicit syntax/semantic mode retained its two
channels through the next command (570 families over 2,325 scanned files). The selected
PayPal checkout member of `fba385b36925278c` displayed source lines 78–89, retaining the
complete family review key and distinguishing live source from snapshot verification.

The default whole-repository analysis still exceeds 16 million candidate pairs. It now
reports an incomplete analysis with no findings, followed by a cheap source inventory and
commands to inspect smaller roots. The advertised worker-root command succeeded with 311
families over 562 scanned files. Directory counts do not diagnose the cause of the candidate
load, and this narrower result does not establish whole-repository coverage. Detection modes
and roots are never changed automatically. Local transcripts are in `/tmp/nose-cortex-fixed/`.

Regression checks distinguish unchanged analysis payloads from invocation-specific `next`
commands; dedicated CLI tests execute navigation, including cache paths with spaces. The
substantial-near ratchet reports 18 reviewed families within the unchanged budget of 20.
`1dd8bdaee1ea4c10` replaces `b9a6d490a71811d2`: importing the shared comparison helper moves
the existing Project harness coordinates. The unchanged integer/float operation pair
`60f0dd6d98436972` reappears above the threshold (value 41.965, ten shared syntax lines)
after corpus frequency changes in tests; the two numeric policies remain deliberately
separate. No new avoidable production duplication is accepted. Detector and ranking
algorithms are unchanged; edit and preservation judgments remain with the caller.


## Cortex population, evidence and scale follow-up (2026-09-05)

A second independent exploration exposed four remaining obstacles: the whole-root
candidate budget, missing analysis population on navigation screens, token witnesses
being confused with invariant whole lines, and source regions being mistaken for
extraction boundaries. Live human and JSON views now carry the effective population
and detection settings. Relation explanations separate token and line evidence; source
boundaries report known containers or explicitly unknown containment. Extraction safety
remains unassessed. Persisted token streams retain raw declaration containers, fixing a
cold/warm discrepancy in source metadata; syntax features and incremental pair indexes
receive new cache schemas.

Candidate accounting now counts the unique union across structural channels, omits only
equal same-file line spans already ineligible for reportable relations, and avoids
per-unit hash-set allocation. Incremental indexing follows the same pair eligibility.
The default 16-million limit is unchanged. Recovery supplies an explicit larger-budget
command which preserves roots and modes; nose does not silently narrow the population
or raise the resource limit.

On Cortex `0baac123`, the emitted 32-million retry completed the whole 2,325-file
population with 782 families in 8.61 seconds on the local release build. Group and list
next commands preserved this population. Cold and warm cache runs produced identical
JSON (9.16 and 6.46 seconds respectively). These are local usability timings, not a
controlled performance comparison. The asset-excluded population retained its 2,013
files, 724 families and confidence counts. The cross-declaration `cb6c7ceabc` example
exposes unclassified containment, and zero-whole-line copy-paste rows explain their
matching-token evidence. Transcripts are in `/tmp/nose-context-final/`.

The substantial-near gate tightens from 18 to 17 within budget 20. Three capability
flags move the accepted capability construction/table pair from `31f859c73ff8ce77`
to `fe157d643fac27b6`; it still shares one common syntax line. The unchanged
`int_bin`/`float_bin` family `60f0dd6d98436972` leaves the reported set as the scanned
code/test corpus changes: the previous release binary also omits it on this same
updated corpus. No new avoidable production duplication is accepted. Workspace
tests (2,346), strict clippy and the final Cortex navigation/cache checks pass.

The bounded seven-repository semantic smoke compared `40abeb25` to `64a7ef1f`.
Recursive review of every old/new JSON document found only the three additive fields
(`analysis`, relation explanation, location boundary); all pre-existing fields, family
identities, ordering and surface counts were identical. The exact byte/hash deltas are
recorded in the expected-drift ledger. Ruby scaling passed (exponent 0.70), and the blind
attacker retained 54 exact groups with zero false merges or canonicalization violations.

The runtime gate did **not** pass: its single permitted focused rerun found no confirmed
regression but retained an inconclusive order split in fastlane `normalize+extract`.
The adjusted stage movement was +6.25 ms (+3.28%); the two execution-order strata were
+11.0 and +1.5 ms. The focused aggregate was within threshold (+0.75%). This is unresolved
runtime qualification, not proof of a slowdown or a passing performance result. No
threshold or retry policy was changed. Reports and raw measurements remain in
`/tmp/nose-context-smoke/`; recursive output-review artifacts are alongside them.


## Automatic candidate batching (2026-09-05)

Requiring a first-time user to increase an internal candidate limit made whole-root
exploration unnecessarily fail. Normal queries now have no implicit candidate-count
ceiling. Large populations automatically stream candidate batches, retain all accepted
ordinary edges and compact the existing connected-seed selection without changing its
global/per-file quotas, ties or order. Candidate and rejected-score temporary storage
is bounded by the batch plus retained seeds; source features and accepted output still
consume memory proportional to their size. Explicit work ceilings remain available for
automation and fail before results. Cached and watch queries use the same large-analysis
path while keeping reusable source/unit features instead of a large persistent pair index.

On Cortex `0baac123`, plain `nose query ../cortex` completed 2,325 files and 782 families
without any candidate option or retry. Comparing every family against the previous
release with its required 32-million override preserved all existing fields and ordering.
Cold and warm caches agreed, and the watch initial snapshot matched the clean dashboard.
Local elapsed times were 10.12 seconds for the default dashboard, 8.48 for all families,
9.07 for cold cache and 6.50 for warm cache; these are usability observations rather than
controlled performance claims. Artifacts are in `/tmp/nose-auto-cortex/`. Tests compare
multiple batch boundaries, non-hub edges, overlapping buckets, nested seeds, overflow
ties and per-file reservations.

The substantial-near ratchet reports 18 families within budget 20. The unchanged numeric
policy pair `60f0dd6d98436972` (`int_bin`/`float_bin`) returns at value 40.645 as the
code/test corpus changes; the previous binary reports the same family and value on this
updated corpus. No new avoidable production duplication is accepted.

The bounded semantic regression smoke (`9e2f174b` to `fd9b2ee7`) passed after its
permitted focused rerun for fastlane and prettier. All seven repositories preserved
every finding and pre-existing JSON field except `analysis.max_candidate_pairs`, which
intentionally changes from 16,000,000 to null; exact hashes are in the expected-drift
ledger. Runtime was within the unchanged thresholds, and Ruby scaling passed with
exponent 0.64. Reports are in `/tmp/nose-auto-smoke/`.

## Analysis-local scoring and signature reuse (2026-09-06)

The substantial-near ratchet remains 18 families within budget 20. Adding derived
hashing to near-protocol metadata moves the existing external-exact/near registry
representative from `2bca2e8582b7d7a7` to `117ea7496a47614a`: formatting moves the
near registry implementation down six lines. Both implementation content digests,
member names, and all family metrics are identical to the pre-change source.
The previous and current binaries produce byte-identical self-query output on the
updated source. No new family or increased budget is accepted. Source snapshots,
full output, and performance qualification limits are recorded in the [runtime follow-up](runtime-triage.md#scoring-and-feature-extraction-follow-up-2026-09-06).

## Cortex evidence and exploration usability (2026-09-06)

The usability follow-up fixes six observed obstacles: witness occurrence locations,
selected-family review recording within incomplete captures, filter-preserving
navigation and saved-selection resume, group display limits, repeated source output,
and bounded root-directory entry points. These expose evidence and caller choices;
they do not decide whether code should be refactored or preserved.

Witness export now observes expressions within the requested unit instead of using
the creation span of a file-wide hash-consed value. Equal values at disjoint sites
have no unique reported occurrence; ordinary fingerprint construction is unchanged.
Cortex's `file-drop.test.ts` literal spot now points to the actual `projectId` at line
28 instead of an unrelated `id` at line 49. A regression fixture fails before this
fix and passes after it.

On unchanged Cortex `0baac123`, `group=dir top=15` shows 15 of 32 groups. Generated
list/detail/member/return commands preserve the original filters and open one copy.
The existing whole-root capture still reports 43 missing member references and
requires rechecking cross-capture evidence. Its complete export family can record
an explicit current `defer` decision without recapturing a narrower population;
a selected incomplete family still fails. Current intent and transferable evidence
remain separate contracts. Comparing verified sources with the same command reduces
human output from 770 to 278 lines while preserving the JSON source bodies.

All 2,362 workspace tests, strict clippy, docs and file-length checks pass. The
substantial-near ratchet retains the same 18 family IDs within budget 20. Recursive
old/new comparison on the seven pinned smoke repositories and Cortex found that
only the bounded top-level `open-family` actions were added to the semantic list;
every pre-existing JSON field, family identity, ordering and surface is unchanged.
The exact seven-repository byte/hash deltas are declared against `33ecb863`.
Raw outputs, executable navigation transcripts and the review boundary checks are
in `target/usability-fixes-2026-09-06/`. The bounded semantic regression smoke passes against product commit `156e164d`
after its one permitted focused rerun for asciidoctor, fastlane and junit5. It reports
seven exactly declared navigation-output changes and zero unexpected drifts; all
runtime signals finish within the unchanged thresholds. Ruby scaling passes with
exponent 0.69. This qualifies this usability change against `33ecb863`, not the earlier
optimization against its older baseline. Type-4 retains 54 exact groups, zero false
merges and zero canonicalization violations; only its product-tree binding changes.

## Ten-cycle independent usability campaign: round 1 (2026-09-06)

Two new evaluators with no conversation history explored Cortex and craken-agents
using CLI guidance only. Cortex's three tasks succeeded in nine calls; craken-agents
completed discovery and current review recording in fifteen calls but exposed failed
saved-source lookup when the capture was made from outside the analyzed repository.
Both noticed that a path-filtered family can display an outside representative.

The first improvement repairs source lookup without rewriting saved observation or
review identities. An external capture uses the common directory of its recorded
roots for explicit source remapping; new captures retain logical root spelling.
Historical directories, single-file roots, multiple roots, unavailable counts and
existing source-containment checks are covered. Human source lookup states actual
verified/unavailable counts. Member navigation distinguishes the complete family
from the filtered list with named return actions.

Both original evaluators replayed their tasks without receiving implementation
explanations. Existing and new craken-agents captures verified all four requested
member reads for both selected candidates; current defer records remained applicable.
Cortex's member, family and filtered-list returns all reached the named destination.
The replay used eleven Cortex calls and fifteen craken-agents calls; extra return and
old/new-capture checks mean these totals are not a task-cost improvement claim.
Repeated 4–5-second Cortex navigation, outside representative rows, capture/display
term incompatibility and live-to-saved selection friction remain open observations.

All 2,364 workspace tests, strict clippy, docs, file-length and the unchanged
18-family substantial-near gate pass. This is round 1 of the requested 10, not a
completed campaign. Fresh evaluators start each round; within-round replay uses the
same evaluators and is not counted as another fresh-user experiment. The protocol,
raw commands, outputs, accepted/deferred decisions and progress ledger are in
`target/ux-campaign-20260906/`. Campaign-wide runtime/oracle qualification follows
the final product changes.

## Independent usability campaign: round 2 (2026-09-06)

Fresh independent evaluators explored craken-agents and pinned Requests using
CLI guidance only. Both completed their tasks, but the first manually restored
`top=8` after member grouping; the second recovered from capture/selection and
live/saved-ID incompatibilities. The accepted change preserves explicit display
limits through member groups, copies and parent/return actions. A composed CLI
journey fails before the fix and passes afterward. Explicit expansion can still
replace the limit.

Landing guidance now describes `prod` as non-test classification with product
intent unassessed; directory exclusions remain bounded navigation hints. Save help
states the separate no-terms invocation. Comparison starts with unchanged evidence,
without suggesting a caller review already exists. Classification, identities,
ranking, correspondence and review applicability are unchanged.

The same evaluators replayed tasks without an implementation explanation.
Craken completed eleven calls without manual recovery and returned to the same
eight families in the same order. Only positional versus explicit-root spelling
differs in generated next commands. Requests completed ten task calls, verified
four source reads and reopened its defer record; the evaluator explicitly credits
some avoided errors to prior experience. Neither call-count reduction establishes
a causal product improvement. Path-matching member visibility and live-to-saved
selection handoff remain open. Raw pre/post records and decisions are under
`target/ux-campaign-20260906/round02/`.

All 2,364 workspace tests, strict clippy, docs and file-length checks pass. The
substantial-near gate retains eighteen families within budget twenty. This is
round 2 of 10; final campaign-wide qualification remains pending.

## Independent usability campaign: round 3 (2026-09-06)

Fresh evaluators completed Alacritty and Prettier tasks in fifteen calls each.
Alacritty exposed the difference between representative-directory and any-member
path selection. Prettier required a failed saved `id=` lookup followed by manual
file/line matching to reopen a selected GraphQL family.

New captures retain existing live family handles as navigation references to
captured observation addresses. Saved queries accept an unambiguous recorded `id=`
prefix and expose the related observations' existing change/source/review actions.
Ambiguous prefixes, full-handle collisions and invalid references fail explicitly.
Old captures remain readable and explain unavailable handle lookup. Handles do not
change observation IDs, correspondence or evidence; review records still bind their
complete original capture. Help also distinguishes `dir=` from `path~`.

In the learned replay, Prettier reopened `bb38e42ef2` directly, verified six source
reads and recorded/reopened an applicable defer decision. Its fourteen task calls
had zero failures. Alacritty completed its fifteen-call exploration and returned to
the original seven-family selection; a new attempt to use `at=` as an enclosing
source viewer failed and was recovered. Surrounding-source access remains a real
gap, alongside path-selection visibility and related-family navigation. No aggregate
speed or first-use success-rate improvement is inferred from these replays.

All 2,366 workspace tests pass; final handle tests additionally exercise prefix and
full-handle collisions, invalid references, legacy identity, source lookup and review
transfer while retaining the original capture. Strict clippy, docs and file-length
checks pass. The real Requests capture/review from round 2 remains applicable on the
new reader. Evidence lives under `target/ux-campaign-20260906/round03/`.

The substantial-near review contains nineteen families within the unchanged budget
of twenty. `fd725ce4d0186778` replaces `1dd8bdaee1ea4c10`: two module declaration lines
move the unchanged Project harness. New `bbbcb53d5f161643` spans the saved Selection
implementation and live parse_query; its five shared source lines are only braces
and statement closers, with six varying regions. The two distinct query grammars
have no shared logic to extract from this reported span. No parser abstraction is
introduced to suppress this syntax-only match. The campaign baseline and current
binaries produce byte-identical self-query JSON on the updated source (SHA-256
`63f3b357550fa0a377b97d75183f351d0427c6974a6a5ffe96d442ec2d659365`).
This is round 3 of 10; final campaign-wide qualification remains pending.

## Independent usability campaign: round 4 (2026-09-06)

Fresh Alacritty and fastlane evaluators completed fifteen and thirteen task calls
without command failures. Both needed source outside the reported member span.
Fastlane's surrounding function signature distinguished `action` from `named`,
which was material to the caller's decision to defer. Alacritty required separate
trait and caller inspection; local context alone cannot establish those contracts.
The fresh fastlane evaluator also reopened the round-3 live family handle from a
new capture without prior instruction, providing an independent follow-up to the
previous learned replay.

Member detail now offers a named surrounding-code action, using the existing
`full` source view with `member-context=N`. It reads bounded live source, clips
to valid enclosing-unit and file bounds, marks the original reported member
lines, and reports truncation. Source/member coordinates, region and review keys,
family evidence, and source verification contracts are unchanged. Invalid or
unavailable member ranges remain unavailable. Context does not infer caller
contracts or turn surrounding lines into clone evidence. Existing query filters,
limits and navigation destinations are preserved.

The composed member/context/resume test fails before implementation and passes
afterward. All 2,368 workspace tests, strict clippy, formatting, docs and the
1,053-file Rust length check pass. Bounds tests cover zero/large padding, missing
source, missing member lines and oversized content. The substantial-near gate
reports eighteen families within the unchanged budget of twenty, with no new
family. Unchanged numeric-policy pair `60f0dd6d98436972` leaves the reported set
when the scanned corpus changes; this is not a deduplication. Both numeric
implementations are byte-identical to the campaign baseline. Baseline/current
binaries produce identical self-query JSON on the updated source (SHA-256
`fdbd16c707d0fb8a3e351ab5cd0d7dacbb4ef7926e3ca478100d1b4af4b8da5c`).
The exact admission cause is not established by this comparison.

Both evaluators completed their learned replays without command failures:
Alacritty used fifteen task calls (eleven CLI, four external source reads), while
fastlane used thirteen CLI calls and no external source read. Both found the
context action from current CLI guidance, distinguished surrounding source from
clone evidence, and retained the original family/list navigation. Fastlane
verified its saved sources and reopened an applicable defer decision. External
trait/caller investigation remains necessary for Alacritty. The context-action
label was then clarified to say "up to" twenty lines within enclosing/file bounds,
addressing fastlane's observation that the displayed function ends sooner.

These are learned replays, not new-user or aggregate speed measurements. Raw
evidence is under `target/ux-campaign-20260906/round04/`. Campaign-wide runtime
qualification remains pending.

## Independent usability campaign: round 5 (2026-09-06)

Two fresh evaluators independently selected at most eight families related to
Cortex's collaboration area and craken-agents' agent area, inspected inside/outside
occurrences, and returned to the same family order. Both completed fifteen calls
without errors. They understood any-member path selection from current help and
used bounded context. Both still had to infer that `top=8 group=dir` aggregates
ten/sixteen matching families rather than just the eight displayed list rows.
Cortex also exposed a confusing distinction between an unmapped structural spot
and available whole-member source, and between a family grade and selected copy.

The correction changes human presentation only. List group links state the input
family count and group display limit; group views explain their aggregation scope.
Family return/group destinations receive explicit labels. Structural comparison
identifies its family pair independently of member selection, and missing spot
locations/excerpts are labeled as anchor data, separate from member source
availability. Existing commands, groups, JSON evidence and detection are unchanged.
No query operation, scope classifier or identity is added.

All 2,368 workspace tests, strict clippy, docs and file-length checks pass. Six
original group/family/member commands replayed in JSON are byte-identical across
previous/current binaries. The substantial-near gate retains the same eighteen
families within budget twenty, and self-query JSON is byte-identical (SHA-256
`fdbd16c707d0fb8a3e351ab5cd0d7dacbb4ef7926e3ca478100d1b4af4b8da5c`).
The raw commands, decisions and replays are in
`target/ux-campaign-20260906/round05/`.

Both learned replays completed fifteen calls with no failures and restored the
original eight-family order. Both understood the all-matching-family group scope
and named family return actions. Cortex additionally distinguished unavailable
structural anchor data from its three available source bodies, and understood
why the family grade still refers to the same pair while another member is open.
Repeated evidence output, e2e scope coverage and deeper witness explanations remain
observations. These replays do not establish a first-use success-rate or speed gain.
This completes round 5 of 10; final campaign qualification remains pending.

## Independent usability campaign: round 6 (2026-09-06)

Fresh fastlane and Prettier evaluators completed fifteen calls each without
failures, reopened a chosen live family from a new capture, and verified four
source reads each. Both could describe their limited code review but could not
reconcile displayed and captured populations. The dashboard now accounts for
default unfolded/folded families and other surfaces, plus the independent
all-surface unfolded/folded totals. Counts use the existing complete fold sets,
including nested folds, after baseline/ignore processing and before display.
Capture wording explicitly includes folded overlaps. No new analysis or
classification runs during capture, and capture identity and bytes are unchanged.

Fastlane reports 692 default unfolded + 67 folded + 825 other-surface families =
1,584, and 1,517 all-surface unfolded + 67 folded. Prettier reports 338 + 15 + 377 =
730, or 715 all-surface unfolded + 15 folded. On both targets every pre-existing
dashboard field is equal, all-view JSON is byte-identical, and a newly written
capture is byte-identical to the pre-test capture. These counts are not a universal
capture alias: captures precede baseline/ignores and coalesce duplicate observation
addresses. Markdown remains a separate population.

Both learned replays again completed fifteen calls with no failures, explained
the count relationship, reopened the selected family and verified all four source
reads. They distinguish reviewed candidates from stored analyses and retain
caller judgement. Context clipping at enclosing methods, long resume commands,
duplicate-looking family summaries and saved-view naming remain observations.
No causal speed or fresh-user success-rate claim is made from these replays.

All 2,369 workspace tests, strict clippy, docs and file-length checks pass. A real
source fixture fails before accounting exists and passes afterward, covering a
folded default family, generated surface, all/list row limits, capture and empty
input. The substantial-near gate reports nineteen families within the unchanged
budget twenty. Previously reviewed numeric-policy pair `60f0dd6d98436972` returns
at value 41.58 with ten shared syntax lines; the integer/float implementations
and both region-content keys are unchanged from the campaign baseline. Their
distinct numeric policies remain separate. Previous/current binaries give
byte-identical self-query JSON on the updated source (SHA-256
`d04206725a0d6526a6049b35d9e6694ee452ff4138e4795db9b7650ad3ba6e50`).
Raw evidence is under `target/ux-campaign-20260906/round06/`. This completes round
6 of 10; final campaign-wide qualification remains pending.

## Independent usability campaign: round 7 (2026-09-06)

Fresh evaluators on fastlane and craken-agents each completed 15 calls without an
execution error, but explicit surrounding-source inspection failed to expose adjacent
contract comments. In fastlane it added no source lines at all. This separates command
success from evidence acquisition: the enclosing function was a mistaken display
boundary even when the limitation was documented.

Member context now crosses enclosing-unit boundaries while retaining file edges,
120 displayed lines, 64 KiB per region, and the existing file-read limit. The original
member coordinates, region and review identity, boundary metadata, and marked member
lines are unchanged. This adds no new navigation term or judgement. The regression
fixture fails before the change because the contract comment at line 1 is omitted,
then passes with the comment explicitly outside the detected member.

All 2,369 workspace tests, 23 exploration tests, strict clippy, docs and the
1,054-file length check pass. Seven original real-repository member commands were
replayed with both binaries: three ordinary views differ only by the context-action
label; four context views differ only in their source window fields. Fastlane windows
expand from 13–34 to 1–54 and 40–61 to 20–81; craken windows expand from 145–159 to
128–178 and 90–103 to 72–109. Non-body fields and in-member source remain identical.
The substantial-near gate retains the same 19 families within budget 20. Previous and
current binaries produce byte-identical self-query output on the updated tree,
SHA-256 `5ada2cad300f0e076acfc445e164503aef4bb71b18944032613318e7aec6d0a1`.

Both learned replays completed 15 calls with no execution failures and returned to
the same filtered list and dashboard. Fastlane acquired both adjacent API contract
comments through the CLI; craken inspected the FTS-deletion helper outside the selected
function and used it to distinguish production and test responsibilities. Both still
needed external source reads for distant or cross-file contracts. Larger context
requests exposed a remaining issue: the fixed allowance for preceding lines can
truncate a window even when the full request would fit the display budget. Repeated
family/analysis explanations also remained low-value during source inspection.
No speed or first-use success improvement is claimed from these learned replays.
Reports and raw transcripts are in `target/ux-campaign-20260906/round07/`.
This completes round 7 of 10; final campaign qualification remains pending.

## Independent usability campaign: round 8 (2026-09-06)

Fresh craken-agents and Cortex evaluators confirmed that source context, pair diffs
and filter-preserving return commands supported contract review. Both retained distant
or cross-file source reads and reported repeated family explanations during individual
source inspection. A used 15 calls with one external guessed-path search failure; B
used 16 after the task author corrected a nonexistent filename to
`e2e/helpers/mock-workspace.ts`. The initial filename and its recovery are task-author
error, not a product defect. All nose calls succeeded.

A separate reproducible context defect from round 7 remained: requesting 80 lines around
the test member asked for lines 12–109, but the fixed preceding-line allowance showed
only 52–109. All 98 requested lines fit the 120-line budget. Context now assigns the
budget to the member first, then shares the remainder between both sides, reusing
unused allowance at file edges. Oversized members receive all 120 displayed lines before
surrounding context. File/byte limits, original coordinates/evidence, and explicit
truncation remain unchanged; no option or larger output budget was introduced.

The regression failed at start 352 versus 312 for a fitting request near a file end.
Tests cover fitting windows at both file edges and an oversized member. Source-limit
and budget tests share a real file fixture and remain separate responsibilities.
All 2,370 workspace tests, strict clippy, docs and the 1,054-file length gate pass.
Eight prior real member commands were replayed: seven ordinary/20-line-context
outputs are byte-identical, while the 80-line request now shows all 98 lines without
truncation. All non-body fields and in-member source remain equal. The substantial-near
gate retains the same 19 families within budget 20; previous/current self-query bytes
are identical with SHA-256
`5ada2cad300f0e076acfc445e164503aef4bb71b18944032613318e7aec6d0a1`.

Both learned replays completed 15 calls with zero errors and restored the filtered
and whole-root views. They used the existing 20-line context and external source reads;
neither independently exercised the enlarged request that demonstrates this fix.
That behavior is verified by the regression and exact real-command replay above, not
by a claimed task-cost improvement. Both retained caller-owned provisional decisions.
Cortex additionally exposed a concrete navigation gap: a member-directory group opens
a location list whose human output has no command to open the listed source, despite
that command being present in JSON. This and repeated family-wide explanations remain
for the next cycle. Raw reports are under `target/ux-campaign-20260906/round08/`.
This completes round 8 of 10; final campaign qualification remains pending.

## Independent usability campaign: round 9 (2026-09-06)

Fresh Cortex and Prettier evaluators each completed 15 calls without errors, but both
had to reconstruct a source-opening command after directory grouping. Cortex manually
added full/context terms; Prettier reused earlier family output for a member ID, even
after a full directory view printed three bodies. Both also found selected-member
inspection repeated a structural comparison of other family members.

Human member lists now print their existing JSON Open commands, including full lists
of multiple source bodies. A single already-open body does not repeat its own Open
link. Human family structural comparison remains in the full-family view rather than
member inspection. JSON family evidence, identity, metrics, original source boundaries
and caller-owned assessment are unchanged. No option or navigation state was added.

Both regression checks fail before the change. The link test executes emitted human
commands from compact and full directory lists and opens exactly one source; the
selected-source test also verifies full-family structural evidence remains available.
All 2,371 workspace tests, 24 exploration tests, strict clippy, docs and the 1,054-file
length gate pass. Six original real commands produce byte-identical JSON. Cortex full
family output is unchanged; its compact directory view adds one Open command. Prettier
multi-member full output changes from 315 to 301 lines with three Open commands, while
its selected short member changes from 68 to 51 lines (6,574 to 3,537 bytes) by omitting
the other pair's structural comparison. These are exact output measurements, not
first-use or performance claims. The same 19 substantial default families remain within
budget 20; before/current self-query output is byte-identical with SHA-256
`5ada2cad300f0e076acfc445e164503aef4bb71b18944032613318e7aec6d0a1`.

Both learned replays completed 15 calls with zero errors. Cortex followed directory
Open → Inspect surrounding code for production and E2E copies without constructing
syntax; Prettier opened its short third member directly from the directory row. Both
restored their original 10/14-family selections. The selected-member view omitted the
other pair's structural comparison, while full-family evidence remained accessible.
Long bodies and distant/cross-file contracts still required external source reads;
remaining general headers, scope evidence and unavailable family anchors were recorded.
No causal first-use or speed improvement is claimed from learned replays. Raw evidence
is under `target/ux-campaign-20260906/round09/`. This completes round 9 of 10;
final campaign qualification remains pending.

## Independent usability campaign: round 10 (2026-09-06)

Fresh Requests and Alacritty evaluators each completed 16 calls: live candidate
inspection, saved-analysis reopening, explicit source verification, caller defer
recording and review reopening. Requests recovered a source request missing change=ID;
Alacritty recovered unsupported group=review with the advertised review filter. Both
verified four source reads and distinguished one reviewed observation from 61/155
unreviewed observations. Alacritty's separate recapture used unchanged source; this
is not evidence of review transfer after source edits.

Both independently found successful recording followed by another Record your decision
prompt. Successful write responses now retain the saved-file confirmation and resume
commands while omitting that redundant guidance. Ordinary detail views still offer
recording, and no target selection, review applicability, grouping dimension or decision
policy changed. Unsupported grouping already supplies valid values and the existing
filter completes the review selection; this cycle does not add a feature for that guess.

The two actual write commands were replayed with both binaries into separate new audit
files, preserving original captures and reviews. Review bytes are identical. Human output
differs only by the removed guidance line after normalizing the audit output filename;
reopening still reports applicable defer and retains ordinary recording guidance. The
review SHA-256 values are `80bf2b2b0b9350d9be5fe3d1c35364fcd38e55db38b1f00ece649c0322eaae10`
and `4c66210ab98eee6cb9654ffe1b52d409128c07cf8ce24dc737abae9d77377797`.
All 2,371 workspace tests, strict clippy, docs and the 1,054-file length gate pass.
The same 19 substantial default families remain within budget 20; before/current
self-query bytes remain identical with SHA-256
`5ada2cad300f0e076acfc445e164503aef4bb71b18944032613318e7aec6d0a1`.

Both learned replays completed 15 calls, confirmed four verified source reads,
reopened applicable defer on the exact reviewed observation, and independently confirmed
61/155 unreviewed observations. Both observed the write confirmation without a repeated
write prompt. Each deliberately rechecked its earlier unsupported invocation (missing
change=ID / group=review), received the same explicit error and recovered; these are
not new first-use failures or fixed behaviors. Longer resume/next output remains, as
does ordinary recording guidance when an existing review is reopened. No first-use or
speed improvement is inferred. Raw transcripts and reports are under
`target/ux-campaign-20260906/round10/`. All ten improvement/replay cycles are now complete;
campaign-wide qualification follows separately.

## Ten-cycle campaign closeout (2026-09-06)

The record audit confirms ten completed cycles, twenty distinct fresh evaluators,
and twenty learned replays, with pre/post reports, original command streams,
accepted/deferred decisions and implementation commits for every cycle. The final
product commit is `2e776940`; its Type-4 receipt is committed in `d68cebee`.
The Cortex and craken-agents worktrees remain clean. Raw records and the cycle
table are retained locally under `target/ux-campaign-20260906/`; this history is
the tracked closeout. Learned replays do not establish fresh-user success rates.

All 2,371 workspace tests, strict clippy, docs, file-length and duplication gates
pass, as does `scripts/check-ci-local.sh --fast`. The Type-4 check records 54 exact
groups with zero false merges and zero canonicalization violations in its tested
corpus. The final semantic smoke compares baseline `836f93ec` with `2e776940`:
all seven pinned repositories retain identical semantic query output, with zero
declared or unexpected drift. Ruby scaling passes at exponent 0.67 (limit 1.35).

Runtime qualification **fails as inconclusive**, not as a confirmed material
regression. After the single permitted focused rerun, Alacritty's `parse+lower`
stage has an adjusted paired movement of +4.25 ms (+4.37%). Execution-order
strata disagree (+5.70 versus +2.80 ms), and the sign test does not support a
regression (p=0.65625). No focused signal is a confirmed material regression;
the remaining inconclusive signal nevertheless fails the unchanged gate policy.
Passing aggregate timings do not override this result. No second focused loop,
threshold relaxation or speculative runtime patch was used.

The requested ten usability/improvement cycles and their verification runs are
finished. This is not an all-gates-green or release-readiness claim: performance
qualification remains unresolved. The exact measurements are in
`target/ux-campaign-20260906/smoke/check-status.json`; use that result rather than
interpreting the generated summary's generic focused-rerun sentence as a confirmed
slowdown. Longer resume commands, distant contract inspection and the cost of
repeated live exploration remain future work, not additional completed outcomes.


## Exact scoring optimization test-fixture cleanup (2026-09-07)

The release check found a new twelve-line fixture overlap between
`row_relation_preserves_order_scores_exclusions_and_membership` and
`alignment_classes_ignore_only_the_existing_unread_suffix` (family
`5a511862f08767e7`). Both independently lowered the same arithmetic source and
extracted owned features. `test_support::scoring_units` now owns that setup and
also serves the sparse scoring test. Each test retains its own mutations and
assertions; the helper is compiled only for tests. The new family disappears.

The existing numeric-policy family `60f0dd6d98436972` is no longer reported on
this changed source tree. Neither `int_bin` nor `float_bin` changed, and their
separate numeric policies remain intentional. This is source-corpus sensitivity,
not a claim that their overlap was removed. Both the preceding frozen binary
and the scoring candidate produce byte-identical self-query JSON after cleanup.
The accepted list now contains eighteen default families; the budget stays twenty
and no new family is accepted. The original failing CI and the before/after
queries are retained under `target/release-scoring-20260907/`.

## Uniform-relation release check (2026-09-07)

The self-query reports nineteen substantial default families, including the
previously reviewed numeric-dispatch family `60f0dd6d98436972` again. Its two
members remain `int_bin` and `float_bin` in `nose-normalize/src/interp/ops.rs`;
the entire source file has the same Git blob `098abbd842c9ea0888114e9300bba3e639180885`
at the preceding `852a6399` proof and the `e2d5559e` product. The current finding
has value 41.14, score 0.748 and ten shared source lines.

The retained judgment is to keep the dispatchers separate: integer wrapping,
flooring and bitwise rules differ from IEEE floating-point arithmetic and NaN
comparisons. Shared comparison arms do not justify merging those numeric
policies. This restores the reviewed family ID without increasing the budget
of twenty or suppressing the finding in nose. The original failed check and
full source comparison are retained in `target/release-uniform-groups-20260907/`.

## Context-preparation release check (2026-09-07)

The current self-query retains nineteen families within the unchanged budget of
twenty. Editing parameter-domain inference changes the broad `OperatorSemantics`
implementation representative from `f1d4dd2de41aca2e` to `5ef15dff43bd6611`.
This is the previously reviewed implementation/callback-literal relation. The
17-line callback matcher in `operators/callback_effects.rs` is unchanged; its
Number/BigInt and effect-closure constraints remain independent from the broader
operator value-domain and fixed-point inference policy. The full inspection
reports four shared common-syntax lines, zero substantive shared-line weight,
64 structural holes and caller review required. No shared extraction is justified
by this observation. Replace the navigation ID, preserve the keep-separate
judgment, and keep both the reviewed family count and budget unchanged. The
original failed gate and the full inspection are retained with release evidence.


## Incident-site coverage release check (2026-09-08)

The changed source corpus reports eighteen substantial default families within
budget twenty. The previously reviewed numeric-policy family `60f0dd6d98436972`
is no longer reported above the gate. Neither `int_bin` nor `float_bin` changed:
`nose-normalize/src/interp/ops.rs` has the same blob at products `ac68a583` and
`9c0eb825`. The preceding frozen binary and the incident-site candidate produce
byte-identical complete self-query JSON on this current tree (88 all-surface
families). This is source-corpus sensitivity, not removal of numeric duplication
or a detector regression. Preserve the separate integer and floating-point policies,
remove the stale baseline ID and retain the budget of twenty. The original failed
gate, complete self-queries and source comparison are retained under
`target/release-incidence-qualification-20260908/`.

## Component-root release check (2026-09-08)

The self-query still reports eighteen substantial default families within budget
twenty. Adding the detector's current-root union operation changes the reviewed
detect/Markdown `UnionFind` representative from `3e7649541676178b` to
`cad1fc2eb22587f4`. Its members remain those same two implementations; the entire
Markdown source file is unchanged. The old short-feature binary and the new
component binary produce byte-identical complete self-query JSON on this tree,
including all 88 all-surface families (SHA-256 `68f39de72bbb34d05b3dac9b657f5f1b55010f2fc4531246077ae5074b874d25`).

Retain the existing cross-crate utility debt: detector rank/representative behavior
and its new current-root contract remain separate from Markdown's private
implementation. This change does not introduce a second copy or justify a new
shared dependency solely to remove a finding. Replace the reviewed navigation ID
without changing the budget. The original failure, both complete self-queries and
the source/member review are retained in `target/release-components-qualification-20260908/`.

## Saved-analysis source inspection check (2026-10-01)

PR #993's optimized product-contract job reports nineteen substantial default
families within the unchanged budget of twenty. The only new baseline delta is
`60f0dd6d98436972`, the previously reviewed `int_bin` / `float_bin` numeric-policy
pair. Its current value is 41.14, score 0.748, with ten shared source lines,
matching the uniform-relation review above. The source file is byte-identical
to `origin/main` (SHA-256
`53404525b09a0efaee9a1496bfeba3f122337e8fcdb442a23313da8c49d111de`).

Retain the established keep-separate judgment: integer wrapping, floor and
bitwise rules remain distinct from floating-point IEEE and NaN behavior.
Restore this reviewed family ID; the CLI source-boundary changes and new
verification tests add no other substantial family. Keep the budget at twenty
and the detection threshold and surface unchanged. The failure is reproduced
by the [optimized product-contract job](https://github.com/corca-ai/nose/actions/runs/36846718908/job/110318497551).

## Ten-round corpus usability continuation (2026-10-02)

The substantial default near set remains nineteen families within the unchanged
budget of twenty. Adding the usability regression module moves the reviewed
Project harness representative from `fd725ce4d0186778` to `86707946837ff4b0`.
The saved-analysis and region-test Project bodies are byte-identical to their
initial-campaign versions: body SHA-256 values are
`5083b50fd1e42ca7440d5048494dde88d638bcbf214ddd672560a570ee18ecb7` and
`7b67ac707598268a1a8f2c8fbd8066bccef6186038953bcf8a585f13a285c6e0`.
Only the module declaration moves the first body by two lines; the entire
region-test source file is unchanged. Preserve the existing harness judgment,
replace its navigation ID, and retain the detection threshold and budget.
The failed gate and body comparison are retained under
`target/corpus-ut-ten-rounds/duplication-progress.log` and
`duplication-delta-proof.json`.

The final optimized check reports eighteen substantial default families. The
previously reviewed numeric-policy family `60f0dd6d98436972` falls below the gate
on the final source corpus. The integer/float source file is unchanged from
`4ff31fa3`, with SHA-256
`53404525b09a0efaee9a1496bfeba3f122337e8fcdb442a23313da8c49d111de`.
The frozen initial binary and final release binary report identical family
objects for all 700 families on this tree. This is source-corpus sensitivity,
not removal of the numeric duplication or a detector regression. Keep the
integer and floating-point policies separate, remove the stale baseline ID,
and retain the budget of twenty. The failed optimized check, both full queries
and the comparison proof are retained in `target/corpus-ut-ten-rounds/` as
`final-duplication.log`, `duplication-final-{frozen,current}.json` and
`duplication-final-delta-proof.json`.

## Further corpus usability cycles — 2026-10-02

The two-line declaration of the continuation regression module relocates the
accepted Project harness family from `86707946837ff4b0` to `d0d8d7d0a3d81698`.
Both selected implementation bodies remain byte-identical to `f860e57d`, with
the same body digests recorded above. Replace this navigation identity only;
retain value threshold forty and budget twenty.
The frozen initial binary and final optimized binary are compared on the same
current source tree; the proof and queries are retained under
`target/corpus-ut-next-ten-rounds/duplication-{frozen,current}.json` and
`duplication-delta-proof.json`. No new duplication is accepted.

The parser module extraction makes the already reviewed integer/float policy
family `60f0dd6d98436972` cross the substantial threshold again. Its source file
retains SHA-256 `53404525b09a0efaee9a1496bfeba3f122337e8fcdb442a23313da8c49d111de`
and is byte-identical to the initial HEAD. Restore that earlier accepted policy
judgment, bringing the current set to nineteen within the unchanged twenty-family
budget. This is corpus sensitivity, not new numeric-policy code or its removal.

## Semantic and watch patch qualification (2026-11-13)

The v0.21.1 candidate reports eighteen substantial default near families within
the unchanged budget of twenty and value threshold forty. Both the frozen
`c37b88cf` release binary and the patch binary report exactly the same eighteen
family IDs on this source tree. No new duplicate implementation is accepted.

Adding the whole-source-copy capability flag relocates the reviewed Report /
query-capability-table relation from `fe157d643fac27b6` to `ee3f1774e269c933`.
The report construction and capability inventory serve distinct contracts; the
additional boolean flag does not justify merging their owners.

Source-literal guards relocate the reviewed OperatorSemantics / callback-literal
relation from `5ef15dff43bd6611` to `4dc98859316918eb`. The selected seventeen-line
callback literal matcher is byte-identical to main. Its Number/BigInt and effect
policy remains separate from general operator-domain inference, preserving the
earlier keep-separate decision.

The reviewed integer/float family `60f0dd6d98436972` falls below the substantial
threshold with this corpus for both binaries. Its source file remains byte-identical
to main, SHA-256 `53404525b09a0efaee9a1496bfeba3f122337e8fcdb442a23313da8c49d111de`.
Remove that stale ID without changing its established numeric-policy decision.
The three full queries are retained locally in `/tmp/nose-patch-self-{old-tree,base-engine,analysis}.json`.

## Inline suppression policy and 0.22.0 qualification (2026-11-16)

The #1014 candidate reports nineteen substantial default near families within
value threshold forty and the unchanged budget of twenty. The frozen `e63e6203`
release binary and the 0.22.0 binary report byte-identical family objects when
analyzing this same source tree. The default detector has not introduced these
deltas; they follow the changed source corpus.

Three previously reviewed relations change navigation identity:

| Previous ID | Current ID | Review |
| --- | --- | --- |
| `d0d8d7d0a3d81698` | `b67f35c00a438b60` | Adding the test-module declaration moves the analysis Project harness by two lines; both Project bodies retain their earlier content digests. |
| `22b278f1f3e6c0e7` | `2243ff172880aa06` | Passing the analysis policy through `preload_files` shifts its paired unit-preload phase; the latter body and the shared base-site traversal are unchanged. Preserve the separate file-materialization and unit-projection responsibilities. |
| `ee3f1774e269c933` | `62b365e33e18d2f0` | The capability table gains the new boolean flag. Report construction and capability inventory retain their separate contracts. |

The reviewed integer/float policy pair `60f0dd6d98436972` returns above the
threshold at value 41.965 for both binaries. Its source remains byte-identical
to main, SHA-256
`53404525b09a0efaee9a1496bfeba3f122337e8fcdb442a23313da8c49d111de`.
Restore its existing keep-separate judgment without raising the budget or
accepting new duplicate implementations. The three complete comparison queries
are retained locally as `/tmp/nose-1014-self-{old-tree,base-engine,head-engine}.json`.

## Complete capture cache (2026-11-27)

The current source has eighteen substantial default near families at value
threshold forty, within the unchanged budget of twenty. Frozen parent
`91c040da` and final capture candidate `e7663f42` produce byte-identical full near-query
JSON on this same source tree. These are source-corpus navigation changes,
not new detector behavior or new accepted implementations.

Adding the capture-cache test-module declaration relocates the reviewed Project
harness family from `b67f35c00a438b60` to `d5b71caad2f11878`. The Project
implementation bodies remain byte-identical to the parent; the extracted body
SHA-256 is `0955cde3b877d4c79e3826dab2f23d179900e23c7a9df2d777a62f8fc2b63989`.
The analysis and region test harnesses keep their existing separate contracts.

The reviewed integer/float policy pair `60f0dd6d98436972` falls below the
threshold for both binaries. Its file retains SHA-256
`53404525b09a0efaee9a1496bfeba3f122337e8fcdb442a23313da8c49d111de`.
Remove that stale navigation ID without changing the numeric-policy judgment
or raising the budget. Full queries are retained under
`target/perf-design/capture-dogfood-{parent,final}.json`.

## Content-bound duplication review identities (2026-11-27)

The gate previously reused live file/span IDs as approval keys. Unrelated line
insertions changed those IDs, while same-span body edits could retain them.
The v0.2 baseline binds existing region content signatures to the reported file,
symbol, enclosing owner and relative shared computation, scope and witness.
Live IDs remain historical navigation hints. Identical occurrences retain their
multiplicity; missing provenance or ambiguous relations cannot be auto-approved.

All eighteen currently reviewed relations migrate from the same frozen full
query. No new relation is accepted, and mode `near`, minimum value forty,
default surface and budget twenty stay unchanged. New, missing and over-budget
relations still fail. The checker regression tests cover line/byte movement,
same-span content edits, owner/witness/scope changes, reordered and added copies,
incomplete provenance, ambiguity, baseline tampering and legacy compatibility.

## Detector corrections and the reviewed baseline (2026-12-24)

The bug-fix pass on 2026-12 changes what the detector reads: loops, assignments
to outer variables, scopes, literals and calls that used to be dropped or merged
now take part in the comparison. The four combinations of binary and source
separate detector change from new code (`near`, minimum value forty, default
surface):

| binary | old source (`26f681b8`) | new source |
|---|---|---|
| old (`26f681b8`) | 18 | 23 |
| new | 31 | 35 |

Thirteen of the seventeen additional relations are therefore older code that the
corrected detector now relates. Examples are the binary-expression lowering of
Java and JavaScript, the operator lowering shared by C, Java and Ruby, and
parallel test cases in `nose-semantics`. The rest comes with the new source, for
example the assignment lowering of C and Java. The per-language frontends stay
separate for the reasons recorded above.

The largest relation joins whole `impl Builder` blocks that each contain the same
stack walk over the value graph. The shared part is real, but its value is that of
the whole blocks. It is a ranking weakness of container-sized units that the old
binary shows too, not a reviewed extraction candidate.

The budget moves from twenty to thirty-five to match the reviewed set. New,
missing and over-budget relations still fail.

## Names by class and the reviewed baseline (2026-12-24)

`near` now compares the names of called functions, members and types by class, as
it always did for literals. The four combinations of binary and source, with the
settings of the previous section:

| binary | source before the change | new source |
|---|---|---|
| before the change | 31 | 35 |
| new | 42 | 48 |

The new code adds no relation of its own under the old binary's thirty-five. Of the
fourteen relations that are new in the baseline, ten join test helpers or fixtures,
for example the evidence builders for one library API each and the string prefix
fixtures. Four are production code:

- the `lower` entry points of five frontends, separate for the reasons recorded above;
- the `Builder` blocks with a walk over the value graph, now with one more member;
- a part shared by `collections/elements.rs` and `control/returns.rs`, from the same walk;
- the statement walks of seven normalization passes, which rebuild a tree and differ in what
  they do at each node.

The value-graph walk is a real copy and stays the first extraction candidate. The
budget moves from thirty-five to forty-eight to match the reviewed set. New,
missing and over-budget relations still fail.

## When a value is read and stored (2026-12-25)

Exact claims now also compare when a value is read, stored or changed. In the repository's own code
this ends thirteen relations of the reviewed set and shows eight others. All eight join code that
was there before:

- the value-graph walks, in three relations instead of three others, with other representatives;
- the statement walks of the normalization passes, without `recursion.rs`;
- the two pack registries and the two field-state modules, which were reviewed as part of
  neighboring relations;
- a walk shared by `verify_census.rs` and `value_dag.rs`, and one pair of test helpers.

None is a new copy, and the value-graph walk stays the first extraction candidate. The budget moves
from forty-eight down to forty-three to match the reviewed set. New, missing and over-budget
relations still fail.

## Calls, waits and unpacking in exact claims (2026-12-25)

nose now models calls on any value, `await`, `yield`, `?` and the parts that a loop takes its
elements apart into. In the repository's own code this first ended three relations of the reviewed
set and showed seven others. Three of the seven were removed: the small dispatch functions of the
exact fragments share the statements of a short block, the readers of a sequence tag share one
function, and value-graph builders come from one constructor. The other four join code that was
there before:

- the two `lower_expr_rest` tables of Java and JavaScript, with another shared part;
- the two registries of Java factories, the comparison patterns of `selection.rs` and
  `reductions.rs`, and the call evaluation of the interpreter.

None is a new copy. The budget moves from forty-three to forty-four to match the reviewed set. New,
missing and over-budget relations still fail.

## Names by their meaning in exact claims (2026-12-26)

nose now looks up what an outer name stands for before it claims `exact`. In the repository's own
code one reviewed relation gets another content fingerprint: the two registries of Java factories
now first ask whether a node can be a library call at all. Its members and its shared part stay the
same. A new copy of a tree walk in the exact check was removed. The budget stays at forty-four. New,
missing and over-budget relations still fail.

## Tests as tables and fixtures (2026-12-26)

The exact-fragment tests became source fixtures, the provenance tests of library evidence share one
check, and macros declare the builders of evidence records. This ends five reviewed relations of test
code. Two relations of product code ended or changed as well: the evaluation of calls in the
interpreter, and the collectors of bound names, which now also include the one of alpha-renaming.
Five others show up in their place:

- the builders of Java records with an arity, two dependency tests of evidence resolution, and two
  groups of small frontend tests, all of them older code that was hidden behind larger relations;
- the four lines that read the name of a variable in the exact check, an idiom with nothing to
  extract.

The collectors of bound names are the first candidate for one shared walk. The budget moves from
forty-four down to forty-three to match the reviewed set. New, missing and over-budget relations
still fail.

## Effects by their place in exact claims (2026-12-26)

The search for values inside another value now looks only where they can be, so its loop differs from
the other walks over the value graph. That ends one reviewed relation of product code. The four
lines that read the name of a variable in the exact check keep their members and get another content
fingerprint. The budget moves from forty-three down to forty-two to match the reviewed set. New,
missing and over-budget relations still fail.

## Failures, names and order in exact claims (2026-12-27)

What can fail and when, and which name a variable has, are now part of the values that nose compares.
So the values of its own code changed as well: fifteen reviewed relations ended or have another
content fingerprint, and twenty-three show up. By their members:

- one for one, the same places with another shared part, such as `lower_assignment` of C and Java,
  the loaders of change witnesses, and the null check in the exact facts;
- larger relations that fell apart into smaller ones, such as the walks that collect bound names and
  the statement lowering of C, Java, JavaScript, Go and Rust;
- two of new code: `failures` and the search for what a function asks for null walk the same trees
  as other code in `call_order`. One list of the nodes of a unit would end both.

No other relation has a place in code that is new. The budget moves from forty-two up to fifty to
match the reviewed set, which is more than before. New, missing and over-budget relations still fail.

## Shared walks and lowerings (2026-12-27)

Many passes had a tree walk of their own, since the IL offered none. `Il::below` and the methods next
to it now answer what is inside a node, with or without the functions there, and `values_below` does
the same for the value graph. The C, Java and Ruby frontends use the lowering of `a += b` that others
already shared, and all frontends share the ones of `return` and `throw`, of an expression that only
wraps another one, and of a sequence. This ends twelve reviewed relations of product code, among them
the two of new code above, and no new one shows up. The budget moves from fifty down to thirty-eight
to match the reviewed set. New, missing and over-budget relations still fail.

What is left between the frontends are tables that say how each language spells a construct. Walks
over the value graph with a stop condition of their own stay as they are.

## Outside definitions and effects of expressions (2026-12-27)

What a unit uses from outside now has a part in its values, and one place says what running an
expression can do. Two reviewed relations about collection factories ended. The pair of pack
registries is now shown as the two types instead of a type and one method. One relation of old code
shows up: `lower_unary` of C, Java and Ruby, each a table of how the language spells its operators.
The budget moves from thirty-eight to thirty-seven to match the reviewed set. New, missing and
over-budget relations still fail.
