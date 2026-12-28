# Markdown duplication

`nose query` reports **same-language near-duplicate prose** across Markdown documents:
sections copied or nearly copied across files, including drifting copy-paste,
repeated boilerplate, and possible single-source-of-truth candidates. There is
no separate Markdown command.

Prose is analyzed separately from code. Markdown findings still appear in the
same dashboard so one query covers the repository.

The scope is **same-language only**. nose does not claim that translations or
paraphrases have the same meaning.

## Usage

```
nose query <path>                     # dashboard: a "markdown near-duplicates" section
nose query <path> --format json       # dashboard JSON includes a top-level "markdown" array
```

`nose query` discovers `.md`/`.markdown` under the query root or roots (respecting `.gitignore` and the same
`exclude` globs as code) and reports ranked near-duplicate **families** alongside the code clones.
The dashboard JSON uses the normal [query JSON](query-json.md) envelope and reports Markdown
findings in an additive top-level `markdown[]` array, separate from code-clone `families[]`.
Markdown findings are a dashboard domain today: list/group/family views, non-dashboard report
formats, baselines, and `--fail-on` gates continue to operate on code-clone families.
Default vendor/build exclusions apply below each explicit analysis root: a project
whose ancestor happens to be named `target` or `vendor` is still analyzed.
Discovery and read failures are errors, rather than an empty Markdown report.
Each Markdown family carries:

- a **relation tier** (`exact` / `near-high` / `near-med` / `near-low` / `partial`) + score.
  `exact` means the same text, code, and link targets; only the spelling of the markup may
  differ (bullet and emphasis characters, heading depth, table padding, line wrapping),
- a **span witness** — the exact duplicated line range in each file (local alignment),
- **orthogonal evidence** exposed in JSON: `commonness` (how ubiquitous the shared content is —
  high ⇒ likely boilerplate), `removable` (lines saved if single-sourced: the length of the
  shortest member for each further copy), `files`, `members`.

## How to interpret a finding

nose shows repeated text and its evidence. You decide whether it is intentional,
acceptable, or worth consolidating:

- **Boilerplate copies (license / code-of-conduct / templates) are true duplicates** — reported
  with high `commonness`, never silently suppressed.
- A `near-duplicate` label means text overlap, not “same meaning” or “you should
  remove this.”
- `commonness` helps distinguish widely repeated boilerplate from a more local
  duplication candidate; it is evidence, not a hidden verdict.

## How matching works

At a high level, nose finds likely overlapping sections, ranks the confirmed
matches, then identifies the duplicated line span in each file. The
[algorithm survey and evaluation](markdown-dup-detection-algorithm-survey-2026-06-18.md) records
the matching pipeline, corpora, and measurements.
Accepted pairs are assigned to their final component once before family statistics
are computed; each family does not rescan the entire accepted-pair collection.
The fuzzy search does not compare every pair in a bucket with many members, but it
connects them with linear-sized spanning edges, and identical normalized sections are
connected independently of the buckets. Adding copies cannot remove their family,
whether they are identical or nearly so.
A short section inside a much longer one needs two shared lines in a row. One shared line is
enough only if it is a paragraph of at least eight words that makes up half of the short
section, not a list entry. Such a match joins sections that have no other match and does not
chain them: two sections that quote different lines of a third one stay apart.
A `#` line inside a fenced block is code, not a heading. Code between backtick fences
and inline code do not count towards similarity, but do count for `exact`.
Text is compared in overlapping runs of five characters, or three where a run touches a
no-space script, so a passage compares the same way whatever the language around it.
Length admission uses the same script-aware tokens
as verification, including per-character tokens for no-space scripts; short
prose still has to satisfy the normal substance floors.

## Repeated queries

`--cache-dir` caches Markdown normalization, per-document fingerprints, and the
complete corpus result. Files are read to verify exact content identity. When
paths and content are unchanged, candidate generation, scoring and ranking are
reused; after an edit, unchanged documents keep their prepared features and the
corpus model is rebuilt. Additions, deletions and path changes invalidate the
report. The ordinary cache checksum, corruption fallback and size budget apply.
Watch sessions use the same cache, including their private temporary store.
`NOSE_CACHE_STATS=1` reports Markdown report hits and document reuse on stderr.

## Related

- [clone-types](clone-types.md) — the Type-1..4 taxonomy for code; this is the prose analog,
  limited to Type-1/2/3 (no LLM ⇒ no Type-4/paraphrase).
- [languages](languages.md) — the code-clone language frontends.
