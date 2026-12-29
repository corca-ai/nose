# Continuous integration

nose is built to run in CI as a duplication gate. The pieces below turn the
report from [usage](usage.md) into a pass/fail check that flags new or changed duplication
and runs fast on every push.

The gate command is [`nose query`](usage.md#nose-query): it carries
`--fail-on`/`--baseline`/`--ignore-file`/`--cache-dir` workflow flags and
`--format sarif` output.

An included source or directory that cannot be read causes a non-zero error exit.
It cannot turn an incomplete scan into a passing gate, including with a warm cache.
Use explicit excludes for directories that should not participate in analysis.

For live `--format json` gates, exit 1 means completed findings and exit 2 an
analysis or tool failure. Treat a missing or invalid JSON report as failure,
never as zero findings. Require `analysis.complete = true` before interpreting
the report and gate exit; retain stderr for diagnosis. Budget exhaustion returns
no findings. An explicit higher-work retry keeps the original roots and gate,
while smaller-root inspection changes scope. Writes are not replayed by recovery
commands: rerun acceptance explicitly after choosing the work policy.

## The `--fail-on any` gate

| exit status | meaning |
|---|---|
| 0 | nose did its work, and a requested gate passed |
| 1 | a requested gate (`--fail-on`) found something |
| 2 | nose could not do its work: a wrong option or path, a missing or malformed file |

`--fail-on any` makes nose exit with 1 if any family is reported on the **default
surface** (after filters) — families held back below that surface, visible only under
`all`, never trip the gate. See [the default surface](usage.md#the-default-surface).
**A gate should pin `--mode` explicitly** rather than ride the default: the default mix
serves the report/agent surface and now includes fuzzy `near` candidates, and a pinned
mode keeps the gate's surface stable across nose upgrades. `--mode syntax` is the
closest jscpd replacement.

## Jscpd-style size budgets

For a jscpd-style copy-paste gate, run only the syntax channel and decide which family size
crosses the project's budget. The gate fires on the family selection left after the query
terms; `top=N` only truncates display, not the gate.

```sh
nose query src --mode syntax --min-size 80 'lines>25' --fail-on any
nose query src --mode syntax --min-size 80 'shared>20' --fail-on any
nose query src --mode syntax --min-size 80 'dup>80' --fail-on any
```

The knobs are intentionally explicit:

- `--min-size N` is the minimum duplicated IL-token run; in `--mode syntax` it is the
  copy-paste run floor.
- `lines>N` keeps families whose mean per-copy span is larger than `N` source lines.
- `shared>N` keeps families with more than `N` invariant lines across the copies.
- `dup>N` keeps families whose duplicated-line volume is above `N`; this is the closest
  family-level stand-in for "how much repeated code did this introduce?"

Quote comparison terms in shell examples (`'dup>80'`) because bare `>` is a redirection
operator.

`dup>N` is usually the best first CI policy because it accounts for both copy size and
copy count. For an existing codebase, ratchet from the current state instead of failing on
all historical duplication:

```sh
nose query src --mode syntax --min-size 80 \
  --baseline .nose-baseline.json --write-baseline
nose query src --mode syntax --min-size 80 'dup>80' \
  --baseline .nose-baseline.json --fail-on new
```

Use `--fail-on any` for a greenfield or low-noise gate. Use `--baseline` plus
`--fail-on new` when adopting nose on an existing codebase, so old accepted duplication stays
visible in the baseline while new or changed families fail the build.

## Broader gates

For a broader exact gate, pin both exact channels and keep only substantial findings:

```sh
nose query src --mode syntax,semantic --min-value 300 --min-members 3 --fail-on any
```

To include Type-3 near-duplicates, make that an explicit audit or ratchet opt-in:
add `near` and tune the fuzzy threshold. This is usually better as a report or ratchet
with `--min-value` than as a bare "any finding fails" gate:

```sh
nose query src --mode syntax,semantic,near:0.70 --min-value 300 --min-members 3 --fail-on any
```

For an exact semantic-only gate, use `--mode semantic`. It does not use a
similarity threshold.

With committed settings in `nose.toml`, the CI command can omit stable analysis flags such as
`--mode`, `--min-size`, and `--exclude`; query terms such as `'dup>80'` stay on the command
line:

```sh
nose query src 'dup>80' --fail-on any
```

If a wrapper needs to support multiple installed nose versions, have it query
`nose capabilities` first instead of scraping `--help`; the JSON contract is
documented in [capabilities](capabilities.md).

## Baselines — incremental adoption

An existing codebase already has dozens of clone families, so a bare `--fail-on any`
gate is unusable on day one. A **baseline** records the currently-accepted
families; subsequent runs compare the current report to that accepted state, so
the gate can flag only duplication introduced *after* adoption.

```sh
# 1. Accept today's state (writes the baseline file and exits):
nose query src --baseline .nose-baseline.json --write-baseline

# 2. From now on, show only NEW or CHANGED families:
nose query src --baseline .nose-baseline.json

# 3. Make CI fail only when NEW or CHANGED families exist:
nose query src --baseline .nose-baseline.json --fail-on new
```

With `--format json`, baseline acceptance emits a `nose.baseline-write/v1`
receipt on stdout with `file`, `families` and `meaning`; the acceptance summary
also remains on stderr. The persisted baseline is the audit artifact. Validate an
adoption policy with an unchanged passing control and a known positive in a
throwaway checkout. Do not regenerate the baseline automatically after a gate
failure, since that would accept the finding rather than evaluate it.

Real gates should repeat the same pinned roots, `--mode` and size flags in the
write-baseline and fail-on-new commands. `--write-baseline` accepts the complete
analyzed population and rejects query terms, including filters and display terms.
Apply report filters only to subsequent inspection and gates. To accept selected
findings, use [structured ignores](structured-ignores.md) with a reason and owner;
do not manually trim a complete baseline or mistake a screen filter for acceptance.

`--baseline` by itself keeps the historical behavior and reports only families not
accepted by the baseline (the default whenever `--baseline` is present). Use
`--fail-on new` when you want a CI ratchet that ignores accepted debt but exits
non-zero for new or changed clone families. Plain `--fail-on any` still means "fail if
anything is reported on the default surface after the active filters."

Commit `.nose-baseline.json`. A baseline is an accepted set of duplicated
members, not just a list of family ids. Each accepted member records its exact
member identity and a source digest next to an auditable note. Later runs hide a
current family only when every current member is already accepted with the same
digest. That means a family can reshape — for example, a three-copy accepted
family becomes an accepted two-copy family — without firing the gate, while an
edited member is reported again as `changed`. Lines that are added or removed around a
copy do not matter: nose finds accepted source again elsewhere in its file. It counts the
copies, so one more copy in the same file is reported. If a file is
gone, nose looks for its source in files that the baseline does not know, so renaming, moving
or splitting a file does not fire the gate. Moving a copy into a file that was there before does. A family is hidden too if every line
of it lies in accepted members whose source is unchanged: its duplication was
there when the baseline was written. One line that was not accepted, such as in a
further copy, is enough to report it. Run without `--baseline` to see all families.

A newer nose may still find duplicates that an older one did not, so the gate can
fail after an upgrade without a change of the code. The baseline records the
`nose_version` that wrote it, and the failure message says if it was another one.
Review what is new, then write the baseline again with the new version.

The family id is the `id=` handle (see
[structured-ignores › Family IDs](structured-ignores.md#family-ids)). The baseline does not
depend on it, its decision is digest-backed: families made of accepted, unchanged source are `unchanged`,
accepted-plus-new members are `changed`, missing accepted families are
`resolved`, and unmatched current families are `new`. Baselines are valid for
the settings they were written under. The file records them as `analysis` (paths, modes,
excludes and size limits), and the failure message names the ones that differ now. So pin
`--mode` in CI and regenerate
the baseline deliberately (re-run `--write-baseline`) when you've paid down
duplication and want the lower bar locked in — it's a ratchet.

When `--baseline` is present, the file must exist and parse as a valid baseline.
Missing or malformed baselines are hard errors; otherwise a CI ratchet could
silently compare against an empty accepted state.

To read this temporal status from JSON under `nose query`, use the `since=<baseline>`
query term: it leaves every family in place and exposes each one's `status`
(`new`/`changed`/`unchanged`) as a queryable field — so `nose query src
since=.nose-baseline.json status!=unchanged --format json` is the machine-readable
"what changed since the accepted snapshot" view. See [query-json](query-json.md).

## Structured ignores — audited suppressions

Baselines accept the current state in bulk. Structured ignores are for individual
families that were accepted and intentionally kept. Commit `nose.ignore.json`
next to the code, or point to another file with `--ignore-file` / `ignore-file`
in [configuration](configuration.md):

```sh
nose query src --ignore-file nose.ignore.json --fail-on any
```

Ignored families are removed from the active report, so they do not fail `--fail-on any`
or `--fail-on new`.

Malformed ignore files fail the run. Expired entries are reported as warnings on stderr
and are not applied. That makes stale waivers visible instead of silently hiding
duplication. See [structured-ignores](structured-ignores.md) for the file format and
selector semantics.

## SARIF for code scanning

`--format sarif` emits SARIF 2.1.0, which GitHub code-scanning ingests to render
findings as inline PR annotations:

```sh
nose query src --mode syntax --format sarif top=0 > nose.sarif   # then upload via github/codeql-action/upload-sarif
```

For GitHub Actions, upload third-party SARIF with
`github/codeql-action/upload-sarif@v4`. The job needs `security-events: write`,
`contents: read`, and, for private repositories, `actions: read`; private and internal
repositories also need GitHub Code Security enabled. Public fork pull requests usually do
not receive a token that can write code-scanning results, so PR workflows should not use
`pull_request_target` as a workaround for untrusted code.

Locations are percent-encoded URIs, relative for a relative root (`src`, `.`) and `file://`
for an absolute root outside the working directory. Run from the repository root with a
relative path so annotations resolve.

**Pass `top=0` for a complete upload.** Every output format truncates to the row limit —
`top=N` (default 30); `top=0` means *all*.
Without it a repo with more than 30 families uploads only the first 30. The SARIF run records
the full count in `runs[].properties` (`total_families` / `shown_families`) and, when families
were hidden, adds a `note` notification under `runs[].invocations[]`, so a truncated upload is
at least detectable; `top=0` avoids the cap entirely.

`--format json` is the general machine-readable form for any other tooling. The forward
versioned contract is [query-json](query-json.md) (`nose query --format json`; schema v8
for `base=<ref>`, schema v10 for the other query views).
It is truncated by the active top limit in the same way.

## Divergent edits in pull requests

The divergent-edit gate (`nose query . base=<ref>`) is an opt-in PR review gate.
It finds a change applied to one clone but not its siblings:

```sh
nose query . base="origin/${GITHUB_BASE_REF}" --mode syntax,semantic --fail-on any
nose query . base="origin/${GITHUB_BASE_REF}" --mode syntax,semantic --format sarif top=0 > nose-divergence.sarif
```

The `base=` default is already the conservative `syntax,semantic` mix, but pinning
`--mode` keeps CI diffs explicit across upgrades. `top=0` should be used for SARIF
uploads; otherwise only the active row limit is emitted, with a truncation note in
the SARIF invocation.

Only `strict` findings with `gate.fail_default=true` fail the gate. `review` and
`report-only` findings remain visible but non-blocking; structured ignores remove
accepted findings before the decision. Machine wrappers must use
`items[].gate.fail_default` instead of inferring pass/fail from labels, scores, or
SARIF severity.

Start with the [divergent edits guide](divergent-edits.md), including the measured
precision caveat. The [policy record](divergent-edits-policy.md) contains schema
fields, qualification history, and release evidence for maintainers.

### GitHub Actions rollout examples

Copy one of these PR workflows into `.github/workflows/` and pin `NOSE_VERSION` to a
reviewed release:

- [docs/examples/ci/divergent-edit-observe-only.yml](examples/ci/divergent-edit-observe-only.yml) writes JSON/SARIF, uploads SARIF when the token can do so, and adds a step summary without failing on findings.
- [docs/examples/ci/divergent-edit-enforcing.yml](examples/ci/divergent-edit-enforcing.yml) does the same, then fails only when `items[].gate.fail_default == true`.

Both examples use `on: pull_request`, `actions/checkout@v7` with `fetch-depth: 0`,
`persist-credentials: false`, a `nose capabilities` preflight, an explicit fetch and
`git rev-parse --verify --quiet "${BASE_REF}^{commit}"` base-ref check, pinned
`--mode syntax,semantic`, and complete JSON/SARIF output with `top=0`.

The enforcing workflow uploads SARIF before its final failing step so code-scanning
results are available when GitHub accepts the upload. It still treats the step summary as
the reliable PR surface: GitHub only displays inline code-scanning annotations for alerts
whose locations are in the pull request diff, while a divergent-edit SARIF result often
anchors on the skipped sibling. Fork PRs may skip SARIF upload because the token is
read-only; do not switch to `pull_request_target` for untrusted PR code.

The examples intentionally run JSON and SARIF without `--fail-on any` and make the final
decision themselves from `gate.fail_default`. That preserves upload-before-fail ordering
and avoids accidental failures from `fire_eligible`, SARIF severity, human output,
`summary.strict`, `scope`, `touches_shared`, or `tier` alone.

## Fast re-runs: `--cache-dir`

Point `--cache-dir` at a directory that the CI system restores between jobs.
Unchanged analysis is reused; changed, missing, stale, or damaged entries are
recomputed without changing query output.

```sh
nose query src --cache-dir .nose-cache --fail-on any
```

The cache defaults to a 5 GiB managed budget. Override it per run with
`--cache-max-bytes 2GiB`, or commit the byte count as `[query].cache-max-bytes` in `nose.toml`.
Use `nose cache status`, `prune`, and `clear` to manage storage. The
[query cache guide](query-cache.md) explains recovery and cleanup; the internal
[cache benchmark](incremental-cache-benchmark.md) records equivalence and
performance evidence.

---

Contributing to nose itself? The repository's own CI — the local preflight, the duplication
ratchet and the nightly soundness corpus-verify policy — lives in
[contributing](contributing.md), not here.
