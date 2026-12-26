# Portable cache artifacts

The 0.20 Instant Monorepo cache uses one layered content-addressed store (CAS) contract for every
analysis stage. #873 defined the portable trust boundary, #874 activated dependency-aware source
and IL reuse, #875 added delete-capable global state, and #876 commits that state transactionally
inside a bounded store.

## Layer contract

Every address is a SHA-256 digest over a domain separator, the stage id, that stage's schema, and
length-framed semantic inputs. A stage cannot read another stage's entry, and a schema change lands
at a different address. The digest of nose's own sources, its vendored grammars and its lock file
is one of these inputs, taken when nose is built (`crates/nose-cli/build/engine.rs`). A change of
the analysis therefore needs no new schema, and a schema only describes the form of the data. The
state of a workspace is kept once for each engine. Pruning reads the state of all of them. The six
stable stage identities are:

| Stage | 0.20 development state | Identity / consumer |
| --- | --- | --- |
| source snapshot | actively read and written | exact working-file content SHA-256 plus frontend extension profile |
| raw lowered IL | actively read and written | source snapshot and frontend profile; current path/`FileId` rebound |
| export/dependency summary | actively written and checksummed | deterministic export graph and SCC closure |
| resolved IL | actively read and written | raw IL plus the region's dependency context |
| units and syntax streams | actively read and written | resolved IL, unit-affecting options, and whether the path is a test or bulk-dependency path |
| transactional state | actively read and written | stable detection indexes, manifests, line IDF, family-line analyses, and diagnostics |

Raw and resolved IL use independently bounded Zstandard-framed MessagePack regions inside the
shared envelope; the decoder rejects a region above 512 MiB before decompression. Keeping regions
independent avoids inflating every file in a parallel warm load. Units and global acceleration
state use envelope-level Zstandard compression because they dominate the remaining store size.
Discovery still walks the selected roots so additions and deletions are visible, and every working file is read and hashed before reuse; a raw hit skips parsing and lowering. Dependency summaries scan raw
IL, compute consumer-visible literal surfaces, collapse cycles deterministically, and resolve
imports against current module/package facts. Only resolved misses run corpus mutation; hits are
rebound afterward. Global detection state uses CAS-derived per-unit identities, updates changed
bucket memberships, stores one pair plus its bucket contribution count, and rebuilds components
whose accepted edges changed or disappeared. Detection-state schema 8 invalidated older
pair indexes that included equal-span same-file pairs. Unit/stream schema 9 stores whole-source admission and raw
syntactic containers so syntax-only boundary metadata agrees across clean, cold, warm
and moved-source queries; an older stream is rebuilt from cached IL. Schema 10 stores unproven operations without
their file index or offset; restoring an entry binds them to the unit's current path, so
two copies of one cached file never look proven equal. Incremental bucket updates stream pairs into contribution counts. Syntax runs use the same delete-capable rule over
shared k-grams. A small source manifest lets an unchanged run reuse line-IDF and family
diff/weight state without rereading the full line index. Query filtering, formatting, and final
presentation remain per invocation.

Large candidate populations automatically use the same batched product detector for clean,
cached and watch queries. Their source/unit cache is retained, while a quadratic persistent
pair index is bypassed. Smaller populations continue to reuse incremental detection state.
This execution choice does not change analysis scope or the connected-seed policy.

Git index flags (`assume-unchanged`, `skip-worktree`), clean/smudge filters, and
concurrent edits cannot substitute a Git blob for the bytes actually analyzed.
Raw IL schema 9 and source-analysis identity v7 include the extension profile, the text
of every same-directory header that C type-alias lowering reads (or its absence), and
the retained primitive-key evidence used by the offline oracle,
so TS/TSX dialect changes and C/header classification cannot reuse incompatible
artifacts. Checkout-local directory names remain outside this identity.
The analysis identity invalidates older lowering and warm generations, including
string-content and Python statement-effect omissions and previously skipped Rust ANSI fixtures. Corrected source admission must rebuild
those stages even when the working bytes are unchanged; original source-buffer
digests and public review identities are separate from this cache identity.

Markdown preprocessing and complete dashboard results also use checksummed CAS
state records. Document entries bind source bytes; report entries bind ordered
paths and document digests. Report identity v2 invalidates results computed before
script-aware admission and exact-copy spanning edges. Changed documents alone need new normalization and
fingerprints; unchanged reports skip candidate generation and ranking.

Watch revisions commit and release their shared lease between revisions. Their
byte checkpoint triggers the existing nonblocking automatic pruner at a safe
boundary when accumulated writes exhaust the remaining budget. Explicit `cache
prune` and `cache clear` wait for an active revision, rather than the whole watch
session. The next revision reacquires its lease before reading or writing artifacts.

## Dependency-aware invalidation

Each region's resolved address combines its path-independent raw semantic digest with a dependency
context digest. That context contains its own export coordinates, resolved imported-binding and
namespace-member surfaces, Rust module/re-export outcomes, Java/Go package facts, unresolved
language catalogs, and the Swift global shadow/overload/conformance sentinel when applicable.
Export surfaces hash copied literal structure and evidence but omit source coordinates and local
evidence ids. Therefore changing private provider implementation does not invalidate importers;
changing an exported literal does, including the #275 provider/importer case.

The export graph incorporates imports used by exported values. Strongly connected components are
collapsed before hashing, then the component DAG is resolved dependency-first. This gives cycles
and re-exports a deterministic fixed point without depending on traversal order. Cache identities
never include sorted corpus indexes, so adding or deleting an earlier path does not invalidate
unrelated artifacts merely because `FileId`s moved.

Unknown static dependencies include the language's export catalog in their key. This can invalidate
more than necessary when an unrelated export changes, but it cannot reuse a stale unresolved fact;
the path is listed under `over_invalidated`. Discovery membership, semantic-pack influence, and
corpus-global line-statistics digests also drive the downstream incremental global stages.

The workspace diagnostic record exists only to explain changes and deleted paths. It is not a
cache-key or reuse input: deleting or corrupting it loses reason history, never correctness.
Under `NOSE_CACHE_STATS=1`, stderr includes one `nose.invalidation/v1` JSON closure alongside the
backward-compatible `[cache]` units line. Cold start is summarized globally instead of listing
every file; history-bearing runs list the exact changed/deleted closure. Resolved `passthrough`
counts identify regions whose raw IL is already the correct resolved form, so no duplicate payload
is stored.

Detection, line-index, family-line, source-manifest, and diagnostic records are immutable
MessagePack state objects. A generation manifest names one complete slot set and a checksummed
`CURRENT` pointer is replaced last. An interrupted writer therefore leaves the previous generation
visible; an unreferenced object or manifest is reclaimable. Concurrent processes share a run lease,
serialize commits per workspace, reload the latest generation under that lock, and merge disjoint
slot updates. `prune` and `clear` acquire the exclusive store lease only after active queries finish.
Exact unit/source identities still guard reuse, so missing, evicted, corrupt, or incompatible state
always falls back to clean recomputation.

## Envelope and failure behavior

CAS v2 entries live below `cas-v2/<stage>/<digest-prefix>/`; generation state lives below
`state-v2/<workspace>/`. A fixed binary header binds:

- the `NOSECAS2` magic and envelope schema;
- stage id and stage-local schema;
- the complete 256-bit requested address;
- exact payload length; and
- an independent SHA-256 checksum of the payload.

Payloads are Zstandard-compressed only when that reduces their size. Stored and decoded lengths are
bounded before allocation/decompression. Writers finish a private temporary file before atomic
publication. Immutable CAS files and directory entries are not individually synced: losing or
corrupting one in a machine crash is a verified cache miss, while serially syncing thousands of
objects makes first-generation construction scale with filesystem flush latency. Mutable
generation manifests and `CURRENT` retain the stronger file-and-directory sync boundary. Readers
validate every header field, exact file length, decoded length, and checksum before deserialization.
A missing, truncated, corrupt, wrong-stage, wrong-schema, or misplaced entry is a cache miss and
recomputes; no failure path returns unchecked bytes. Concurrent writers of one address converge on
complete envelopes, while a racing reader can at worst miss and recompute.

The managed store defaults to 5 GiB and can be changed with `--cache-max-bytes` or
`[query].cache-max-bytes`. Runs that wrote data remove old schema directories, temporary files,
superseded generations, and orphaned state before evicting the oldest remaining artifacts to the
budget. `nose cache status|prune|clear --dir <dir>` exposes the same lifecycle explicitly and never
removes unrelated files below the chosen directory. Eviction can reduce reuse but cannot alter a
query result.

The payload checksum is deliberately separate from the semantic address. The address proves that
the requested stage inputs match; the checksum proves that storage returned the exact bytes that
were published for those inputs. Silent reuse therefore never rests on the previous u64
`valued_tree_hash` key.

## Portable IL identity

The raw and resolved codecs retain the full IL arena and reporting contract:

- nodes, ordered edges, root, spans, units, unit facets, suppression ranges, and language;
- complete evidence ids, anchors, kinds, statuses, dependencies, provenance, and every nested span;
- original unit/canonical-identifier symbol strings; and
- a stable script/style/markup subidentity for embedded containers.

Checkout-local paths and process-local `FileId` values are neutralized before serialization and
rebound on load. Interner symbols are serialized through a lexicographically sorted string table,
then interned into the destination corpus. Thus parallel interning order, process restart, and an
absolute checkout move do not change semantic identity. Embedded subidentity depends on analyzed
language, region root kind, and container kind rather than byte offsets or content, so moving or
editing a region does not silently turn it into another logical sub-file.

The resolved semantic digest hashes every report-affecting coordinate and all evidence content.
Changing only an evidence status, dependency, kind, anchor, or provenance changes the digest.
Paths and `FileId`s do not. The stage/schema domain still distinguishes the same portable bytes as
raw IL versus resolved IL.

## Executable gates

Focused tests prove:

- evidence-only changes miss, while repeating the changed artifact hits;
- identical source in a different absolute checkout reuses one payload and reports the new path;
- different interner insertion orders and `FileId`s produce one semantic digest;
- raw and resolved portable round trips produce byte-identical detector JSON;
- script, style, and markup regions have stable distinct subidentities; and
- corruption and truncation fail closed.
- interruption before/after manifest publication keeps the previous complete generation visible;
- concurrent processes produce byte-identical output and leave a readable merged store;
- oversized envelopes, bit flips, and truncation warn and recompute; and
- read-only hits, read-only misses, explicit eviction, and tiny automatic budgets preserve output.

The #275 provider/importer integration test remains the cross-file safety gate. Focused gates also
cover unchanged export surfaces, shifted `FileId`s with an active import edge, Swift global
barriers, unresolved-dependency over-invalidation, Git-blob/content identity selection, mutation
order/thread-count independence, same-unit witness deletion, and exact no-op/independent-leaf
direct restoration. A direct leaf is admitted only when it has no incoming or outgoing resolution
dependency, no fail-safe over-invalidation, stable export/resolution summaries, no Swift-global
barrier, and no influential external semantic-pack path. Any failed proof or artifact read falls
back to the ordinary full pipeline. The
benchmark's clean/empty/history equality remains the product-output authority. See
[continuous integration](continuous-integration.md) for current user-facing cache behavior.

## Checked #873 performance evidence

The checked [`issue-873-portable-cas-sympy-paired-2026-07-20.v1.json`](../bench/cache/issue-873-portable-cas-sympy-paired-2026-07-20.v1.json)
contains 30 alternating AB/BA replays against the checksum-verified published v0.19.0
`aarch64-apple-darwin` binary. Both roles independently passed exact clean/empty/history output
equivalence across all 180 raw rows.

| Phase | Official p50 / p95 | #873 p50 / p95 | p50 delta |
| --- | ---: | ---: | ---: |
| Clean | 1097.20 / 1247.37 ms | 1119.15 / 1251.12 ms | +2.0% |
| Empty store | 1180.43 / 1346.40 ms | 1235.86 / 1422.30 ms | +4.7% |
| Warm store | 734.30 / 857.68 ms | 774.74 / 900.45 ms | +5.5% |

The clean result remains within the epic's 5% gate. The warm delta prices full checksum validation
instead of trusting file presence, while named MessagePack limits that cost: the store falls from
380,153,028 to 190,665,950 bytes (-49.8%), and warm p50 RSS falls from 1,066,008,576 to 996,851,712
bytes (-6.5%). This remains the before-#874 foundation measurement; the #874 comparison owns the
activated parse/resolve result in the
[incremental cache benchmark](incremental-cache-benchmark.md#checked-874-evidence), while #875
owns repeated global work.

## Checked #875 performance evidence

The checked [`issue-875-incremental-global-sympy-paired-2026-07-20.v1.json`](../bench/cache/issue-875-incremental-global-sympy-paired-2026-07-20.v1.json)
contains 30 alternating AB/BA replays of implementation commit `e93bdc05` against the
checksum-verified published v0.19.0 Apple Silicon binary. Both roles independently passed exact
clean/empty/history output equivalence across all 180 rows.

| Phase | Official p50 / p95 | #875 p50 / p95 | #875 delta p50 / p95 |
| --- | ---: | ---: | ---: |
| Clean | 1194.41 / 1451.44 ms | 1193.42 / 1428.13 ms | -0.08% / -1.61% |
| Empty store | 1353.92 / 1667.48 ms | 3080.78 / 3572.17 ms | +127.54% / +114.23% |
| Warm store | 887.12 / 991.24 ms | 917.04 / 970.76 ms | +3.37% / -2.07% |

Warm p95 improves while clean performance remains neutral. Warm p50 RSS falls from 1019.16 MiB to
815.59 MiB (-19.97%), and p95 RSS falls from 1033.39 MiB to 831.33 MiB (-19.55%). The explicit
cost is first-generation construction: the store grows from 380,153,026 to 448,315,564 bytes
(+17.93%), and cold latency more than doubles while the new global indexes are built. #876 owns
transactional compact storage, bounded generations, and reclaiming that cold/store overhead; the
regression is measured here rather than hidden.

## Checked #876 performance evidence

The checked [`issue-876-transactional-store-sympy-paired-2026-07-20.v1.json`](../bench/cache/issue-876-transactional-store-sympy-paired-2026-07-20.v1.json)
contains 30 alternating AB/BA replays of implementation commit `6b13adaa` against the
checksum-verified published v0.19.0 Apple Silicon binary. Both roles passed exact
clean/empty/history output equivalence across all 180 rows.

| Phase | Official p50 / p95 | #876 p50 / p95 | #876 delta p50 / p95 |
| --- | ---: | ---: | ---: |
| Clean | 1120.06 / 1480.92 ms | 1163.42 / 1388.26 ms | +3.87% / -6.26% |
| Empty store | 1320.03 / 1662.34 ms | 8864.49 / 9388.52 ms | +571.54% / +464.78% |
| Warm store | 893.96 / 1038.31 ms | 1866.58 / 1920.24 ms | +108.80% / +84.94% |

The store falls to 148,668,018 bytes, 60.89% below official and 5.46× the workload's
27,214,294 source bytes. Clean p50/p95 RSS is 1.13%/2.39% below official. Warm no-op p50/p95 RSS
falls by 33.09%/31.36%, but remains 66.91%/68.64% of official and therefore does not satisfy the
≤60% warm leaf gate. A separate one-run leaf-edit characterization reached only 74.47% of
official RSS. The checked #877 evidence below supersedes that diagnostic result. Empty-store
compression and warm restore latency remain explicit in the table; neither is waived by the disk
and clean-RSS passes.

## Checked #877 leaf evidence

The checked [`issue-877-policy-leaf-sympy-paired-2026-07-21.v1.json`](../bench/cache/issue-877-policy-leaf-sympy-paired-2026-07-21.v1.json)
contains 30 alternating AB/BA replays of one dependency-free SymPy production-leaf edit at
implementation commit `42bfbdd5`. Candidate and official binaries each pass exact clean,
empty-store, and history-store output equality.

The candidate history path reuses 1,583 regions and rebuilds one. Its p50/p95 peak RSS is
345,186,304/347,062,272 bytes, or 32.27%/31.99% of official, closing #876's ≤60% resource gate.
Clean time is 14.72%/15.70% faster and clean RSS is 1.00%/2.41% lower. The explicit tradeoff is
warm-leaf latency: 1680.05/2287.41 ms versus official 933.86/1045.05 ms. Direct restoration solves
the whole-corpus memory overlap; it does not claim to have eliminated per-region decode cost.
