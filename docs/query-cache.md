# Faster repeated queries with a cache

By default, `nose query` analyzes from scratch and writes nothing. Add
`--cache-dir` when you expect to run the same query repeatedly:

```sh
nose query . --cache-dir .nose-cache
```

The first run fills the cache. Later runs reuse unchanged analysis and
recalculate what changed. Caching changes how work is reused, not which
duplication nose reports. Test-context extraction changes invalidate raw-IL and derived-unit
cache versions, so old entries cannot silently retain outdated production/test scope.
Conventional type-test path updates invalidate derived-unit keys because test-path
evidence also controls large-test-file admission; raw IL remains reusable.

Inline suppression policy participates in raw-IL identity and warm snapshot
selection. Switching `--include-inline-suppressed` on or off in the same cache
directory preserves clean-query results, including unchanged marked sources and
watch leaf updates. Earlier source/snapshot cache versions are rebuilt safely.

## When to use it

Use a persistent cache for:

- repeated local scans while refactoring;
- CI jobs that restore the same cache directory between runs; or
- faster startup for a long-running [watch session](query-watch.md).

For an occasional scan, plain `nose query .` is simpler. The cache is opt-in;
nose never creates a persistent cache directory unless you provide one.

Choose a project-local directory such as `.nose-cache` and add it to the
repository's ignore file. You can also keep the directory outside the working
tree:

```sh
nose query . --cache-dir ../nose-cache/my-project
```

## Verify reuse

For explicit reuse and invalidation diagnostics, set `NOSE_CACHE_STATS=1`:

```sh
NOSE_CACHE_STATS=1 nose query . --cache-dir .nose-cache --format json > findings.json
```

Diagnostics go to stderr, preserving deterministic query JSON on stdout. They
report analysis-stage hits/misses and invalidation reasons; `nose cache status`
reports managed storage, not whether a particular query reused its contents.
Use the same roots, settings and source when comparing cached and uncached results.

### Unchanged queries

When nothing that affects the analysis changed, a query with `--cache-dir`
restores the complete ranked result instead of repeating candidate detection,
scoring, ranking and line weighting. It still walks the roots and reads every
source, because membership and exact contents are the identity of the result.

The stored layer precedes everything that only selects or presents findings.
`id=`, `group=`, `sort=`, `top=`, every `--format`, `--baseline`, `--fail-on`,
the ignore file and its expiry dates, `generated-paths`, and Markdown analysis
run on each invocation and share one entry. Changing them reuses the result and
applies the new value.

An entry is bound to the working directory, root spelling and order, source
contents and membership (including skipped sources), excludes, inline
suppression policy, modes and thresholds, size, member, value and sort settings,
candidate limit, semantic packs and lock, `NOSE_*` variables, and the executable
bytes. It is published only when a second inventory, taken after the analysis,
still matches the sources that the analysis consumed.

These queries always use the ordinary path:

- corpora that contain C, because C lowering can read quoted headers outside the
  inventory;
- queries with external semantic-pack evidence, contracts or laws; and
- `base=` queries, which read Git revisions.

`NOSE_CACHE_STATS=1` reports `[query-cache] hit=true` when a complete result was
restored. The per-layer invalidation, detection and line diagnostics are then
absent because those layers did not run. A very large pair relation is stored as
a summary. If folding needs its individual pairs, nose repeats the analysis for
that query.

### Repeated complete captures

`nose query . --save-analysis capture.json --cache-dir .nose-cache` also caches
the complete saved analysis. An unchanged rerun reads the current source contents
and membership, then reuses the validated capture bytes. This works for large
corpora whose ordinary detection path cannot persist the full pair-score graph.
Use a new output filename on every invocation; captures never overwrite files.

Capture identities bind the working directory, root spelling, included paths,
languages, content and skip diagnostics, resolved analysis settings, candidate
budget, semantic packs and lock, scoring environment, and executable bytes.
`NOSE_TIME` and `NOSE_CACHE_STATS` do not invalidate results. Changes to source content
or membership run the existing analysis pipeline and publish a new capture only
when its consumed source identity still matches the current inventory. External
semantic evidence producers keep the ordinary analysis path because their inputs
can extend beyond the discovered source corpus.

This accelerates repeated identical captures. First captures and captures after
code changes still perform analysis; this is not a changed-file-only detector.
Corpora containing C retain the ordinary path as well: C lowering can read local
quoted headers outside the admitted inventory, so that inventory alone cannot
certify a complete result. Capture artifacts share the checksums, atomic
publication, size budget and administration commands of the existing cache.

## Storage and recovery

The cache uses checksummed, versioned artifacts and commits updates as complete
generations. If a query is interrupted, two queries overlap, an entry is
damaged, or an old format is encountered, nose ignores incomplete or invalid
data and recalculates it. Source, configuration, and relevant semantic-pack
changes invalidate the affected work.

Unreadable included sources fail analysis even when an older cached result exists.
Damaged entries are replaced with a complete checksummed record on every platform,
without deleting the visible entry before its replacement is ready. Incremental
score keys include the effective scoring configuration; enabling timing or cache
diagnostics does not invalidate pair scores.

The default storage limit is 5 GiB. Override it for one run:

```sh
nose query . --cache-dir .nose-cache --cache-max-bytes 2GiB
```

Or set `query.cache-max-bytes` in [`nose.toml`](configuration.md). The
configuration sets the limit only; `--cache-dir` still chooses and enables the
cache.

## Inspect and clean up

```sh
nose cache status --dir .nose-cache
nose cache prune --dir .nose-cache
nose cache clear --dir .nose-cache
```

`status` reports managed storage. `prune` removes old and excess entries.
`clear` removes nose-managed cache data while preserving unrelated files in the
same directory.

## Combine it with watch mode

```sh
nose query . --cache-dir .nose-cache --watch --format jsonl
```

The persistent cache speeds startup and can be reused after a restart. If
`--cache-dir` is omitted, watch mode uses a private temporary cache and removes
it when the session ends.

See the [usage reference](usage.md#other-commands) for cache administration and
the [continuous integration guide](continuous-integration.md#fast-re-runs---cache-dir)
for CI examples.
