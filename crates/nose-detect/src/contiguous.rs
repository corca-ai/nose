//! Contiguous copy-paste channel — the Type-1/2 floor.
//!
//! The structural detector works at *unit* granularity (function/class/loop/if/
//! try). That misses the bulk of what a token-based copy-paste detector (jscpd,
//! CCFinder) catches: duplicated runs that start and end mid-unit, or span unit
//! boundaries — repeated test tables, assertion blocks, switch arms, boilerplate.
//!
//! This channel finds them directly. Each file's raw IL is flattened to a pre-order
//! token stream (`node_tag`, which content-hashes symbols, so it is
//! interner-independent). A single left-to-right Rabin-Karp pass over all streams finds
//! maximal duplicated runs above the caller's token/line floors, maps them back to
//! source spans via per-token provenance, then clusters them into families.

use crate::cluster::UnionFind;
use crate::{LineSpan, Loc, LocInit};
use nose_il::{Il, Interner, NodeId, NodeKind, UnitKind};
use nose_normalize::shape_tag_valued;
use rustc_hash::FxHashMap;

mod boundaries;
mod incremental;
mod line_ranges;
mod run_floors;
mod whole_source;
pub(crate) use incremental::{detect_incremental, IncrementalContiguousState};
use line_ranges::LineRangeIndex;
pub(crate) use whole_source::detect_whole_sources;

/// One file's normalized-IL token stream, in source (pre-order) order.
///
/// Public + serializable because the CLI's `--cache-dir` stores it per file alongside
/// the unit features: like [`crate::UnitFeat`], a stream's tokens are content-derived
/// (interner-independent), so it can be cached by source-content hash and the contiguous
/// channel run from the cache — otherwise `--cache-dir` would silently drop copy-paste
/// clones (only the value-graph channel would run).
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Stream {
    root_is_module: bool,
    #[serde(default)]
    complete_source: bool,
    source: Option<std::sync::Arc<nose_il::SourceDocument>>,
    path: String,
    lang: nose_il::Lang,
    #[serde(default)]
    test_spans: Vec<(u32, u32)>,
    containers: Vec<boundaries::Container>,
    tags: Vec<u64>,
    start: Vec<u32>,
    end: Vec<u32>,
    /// Per-token: does this node perform a computation (a call, operator, branch,
    /// loop, assignment…)? A duplicated run with *no* operations is a flat list of
    /// names / fields / literals — a prop list, a destructuring pattern, an import or
    /// enum list, a type-member list — not extractable logic. Such runs are skipped, so
    /// e.g. a hook call site `useX({ a, b, c })` no longer "clones" the hook's own
    /// parameter destructure `const { a, b, c } = input` (both are `Seq` of `Var`).
    op: Vec<bool>,
}

impl Stream {
    /// Original source shared with units restored from this stream’s cache entry.
    pub fn source_document(&self) -> Option<std::sync::Arc<nose_il::SourceDocument>> {
        self.source.clone()
    }

    /// Point a cached stream at the path it was loaded for — identical content at a
    /// different path shares one cache entry, so only `path` (used for the reported
    /// location) differs between them. Mirrors `UnitFeat::path` retargeting.
    pub fn set_path(&mut self, path: String) {
        self.path = path;
    }
}

/// Does this node kind perform a computation (vs. just name/structure a value)?
fn is_operation(kind: NodeKind) -> bool {
    use NodeKind::*;
    matches!(
        kind,
        Assign | Return | If | Loop | Break | Continue | Throw | Try | Call | BinOp | UnOp | HoF
    )
}

/// Flatten an `Il` to its full pre-order token stream (with per-token spans), like a
/// token-based copy-paste detector — boundary-agnostic, so runs may span functions.
/// Nodes inside an inline-`// nose-ignore` byte range (`il.suppressed`) are skipped,
/// so the contiguous channel honours suppression just like the structural one does
/// by dropping the unit.
pub(crate) fn stream(il: &Il, interner: &Interner) -> Stream {
    let mut s = Stream {
        root_is_module: false,
        complete_source: il.suppressed.is_empty(),
        source: il.source.clone(),
        path: il.meta.path.clone(),
        lang: il.meta.lang,
        test_spans: crate::units::test_context_spans(il, interner),
        containers: boundaries::collect(il, interner),
        tags: Vec::new(),
        start: Vec::new(),
        end: Vec::new(),
        op: Vec::new(),
    };
    let suppressed = &il.suppressed;
    let is_suppressed = |b: u32| suppressed.iter().any(|&(lo, hi)| b >= lo && b < hi);
    // Iterative pre-order DFS (files nest deeply enough to overflow a recursive walk).
    let mut stack: Vec<(NodeId, nose_il::Span)> = vec![(il.root, il.node(il.root).span)];
    while let Some((nid, around)) = stack.pop() {
        let nid = nose_semantics::shape_node(il, interner, nid);
        let n = il.node(nid);
        // Resolution copies an imported value into the importer. That text is only in the
        // provider, so here it stays one token of the import, at the import's lines.
        let copied = n.span.file != il.file;
        let span = if copied { around } else { n.span };
        // One name in the source, as a local variable is.
        let is_outer = nose_semantics::is_outer_place(il, interner, nid);
        if suppressed.is_empty() || !is_suppressed(span.start_byte) {
            if s.tags.is_empty() {
                s.root_is_module = n.kind == NodeKind::Module;
            }
            let kind = if is_outer { NodeKind::Var } else { n.kind };
            s.tags.push(shape_tag_valued(kind, n.payload, interner));
            s.start.push(span.start_line);
            s.end.push(span.end_line);
            s.op.push(is_operation(n.kind));
        }
        if !copied && !is_outer {
            stack.extend(il.children(nid).iter().rev().map(|&child| (child, span)));
        }
    }
    s
}

const BASE: u64 = 0x100_0000_01b3; // FNV prime, used as the rolling-hash base

/// k-gram window for the rolling hash. Consecutive equal `node_tag`s are a strong
/// signal (each tag hashes kind+payload), so a modest window keeps false seeds rare.
/// Tunable during the jscpd-superset sweep via env.
fn k() -> usize {
    crate::env_or("NOSE_CONTIG_K", 10)
}

/// Rolling k-gram hashes for one stream (`tags.len() - k + 1` entries, or empty).
fn kgrams(tags: &[u64], k: usize) -> Vec<u64> {
    if tags.len() < k {
        return Vec::new();
    }
    let mut pow = 1u64;
    for _ in 0..k - 1 {
        pow = pow.wrapping_mul(BASE);
    }
    let mut out = Vec::with_capacity(tags.len() - k + 1);
    let mut h = 0u64;
    for &t in &tags[..k] {
        h = h.wrapping_mul(BASE).wrapping_add(t);
    }
    out.push(h);
    for i in k..tags.len() {
        // drop tags[i-k], add tags[i]
        h = h
            .wrapping_sub(tags[i - k].wrapping_mul(pow))
            .wrapping_mul(BASE)
            .wrapping_add(tags[i]);
        out.push(h);
    }
    out
}

/// How far two streams match forward from `(a, b)` (they share ≥ K tokens already).
fn extend(sa: &Stream, a: usize, sb: &Stream, b: usize) -> usize {
    let mut len = 0;
    while a + len < sa.tags.len() && b + len < sb.tags.len() && sa.tags[a + len] == sb.tags[b + len]
    {
        len += 1;
    }
    len
}

const LINE_RANGE_BLOCK: usize = 64;

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub(in crate::contiguous) struct LocSeed {
    stream: usize,
    start_line: u32,
    end_line: u32,
    sem: usize,
    /// Lines the run itself occupies, which size gates measure.
    lines: u32,
    source_lines: (u32, u32),
}

impl LocSeed {
    fn to_loc(self, streams: &[Stream]) -> Loc {
        let s = &streams[self.stream];
        let mut loc = Loc::new(LocInit {
            file: s.path.clone(),
            source_span: LineSpan::new(self.start_line, self.end_line),
            lang: s.lang.name().to_string(),
            kind: UnitKind::Block,
            origin: Default::default(),
            name: None,
            sem: self.sem,
            span_tokens: self.sem,
        });
        loc.enclosing_unit =
            boundaries::enclosing(&s.containers, &s.path, self.start_line, self.end_line);
        loc.in_test_module = boundaries::in_tests(
            &s.containers,
            &s.test_spans,
            (self.start_line, self.end_line),
        );
        loc.source_region = s
            .source
            .as_ref()
            .and_then(|source| source.line_region(self.source_lines.0, self.source_lines.1));
        loc.span_lines = self.lines;
        loc
    }
}

fn intern_loc(
    locs: &mut Vec<LocSeed>,
    loc_id: &mut FxHashMap<(usize, u32, u32), usize>,
    l: LocSeed,
) -> usize {
    let key = (l.stream, l.start_line, l.end_line);
    let id = *loc_id.entry(key).or_insert(locs.len());
    match locs.get_mut(id) {
        // Several runs can cover the same lines. Keep the largest, whichever came first.
        Some(known) => *known = (*known).max(l),
        None => locs.push(l),
    }
    id
}

fn loc_seed(
    stream: usize,
    range: &LineRangeIndex,
    streams: &[Stream],
    lo: usize,
    hi: usize,
) -> LocSeed {
    let (start_line, end_line) = range.line_span(&streams[stream], lo, hi);
    LocSeed {
        stream,
        start_line,
        end_line,
        sem: hi - lo,
        lines: range.run_lines(&streams[stream], lo, hi),
        // Module spans describe the entire container, not the matched tokens.
        // Keep navigation unchanged but select source from the actual run.
        source_lines: range.line_span(
            &streams[stream],
            lo.max(usize::from(streams[stream].root_is_module)),
            hi,
        ),
    }
}

/// Find maximal duplicated runs across all streams and cluster them into groups.
/// A single forward pass keyed by k-gram hash: the first time a k-gram is seen it is
/// recorded; a later identical k-gram seeds a match against that first occurrence,
/// which is extended to its maximal length and (if large enough) emitted. After a
/// match the pass skips past it, so each duplicated region is reported once and the
/// pass stays linear even on highly repetitive code.
pub(crate) fn detect(
    streams: &[Stream],
    min_tokens: usize,
    min_lines: u32,
    trace_accepted_coverage: bool,
) -> (Vec<crate::Group>, Vec<Vec<crate::AcceptedEdge>>) {
    let (k, mint, minl) = (k(), min_tokens, min_lines);
    let grams = streams
        .iter()
        .map(|stream| kgrams(&stream.tags, k))
        .collect::<Vec<_>>();
    let indices = (0..streams.len()).collect::<Vec<_>>();
    let (locs, pairs) = detect_primitives(streams, &grams, &indices, k, mint, minl);
    groups_from_primitives(locs, pairs, streams, trace_accepted_coverage)
}

pub(in crate::contiguous) fn detect_primitives(
    streams: &[Stream],
    grams: &[Vec<u64>],
    stream_indices: &[usize],
    k: usize,
    min_tokens: usize,
    min_lines: u32,
) -> (Vec<LocSeed>, Vec<(usize, usize)>) {
    // First occurrence of each k-gram, keyed by (hash, language): `(hash, lang) ->
    // (stream, pos)`. Keying on language makes the contiguous channel **same-language
    // by construction** — literal copy-paste (Type-1/2) doesn't cross languages, so a
    // cross-language "duplicated run" here is a false merge (unrelated code sharing a
    // normalized-IL token run). Cross-language equivalence is Type-4 and is recovered
    // by the value-graph channel instead. Per-language keying also stops an unrelated
    // collision in one language from masking a real same-language match in another.
    let mut seen: FxHashMap<(u64, nose_il::Lang), (usize, usize)> = FxHashMap::default();
    let mut ranges = (0..streams.len()).map(|_| None).collect::<Vec<_>>();
    for &stream in stream_indices {
        ranges[stream] = Some(LineRangeIndex::new(&streams[stream]));
    }

    // Emitted clone instances and the pairs linking them (for union-find clustering).
    let mut locs: Vec<LocSeed> = Vec::new();
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    // Dedup identical (file,start,end) instances to one node id.
    let mut loc_id: FxHashMap<(usize, u32, u32), usize> = FxHashMap::default();

    for &si in stream_indices {
        let g = &grams[si];
        let lang = streams[si].lang;
        let floors = run_floors::RunFloors::new(&streams[si]);
        let mut i = 0;
        while i < g.len() {
            let h = g[i];
            if let Some(&(sj, j)) = seen.get(&(h, lang)) {
                // `sj` is the same language as `si` by construction (the key includes
                // `lang`). Don't match a stream against an overlapping window of itself.
                let self_overlap = sj == si && i.abs_diff(j) < k;
                if !self_overlap && floors.could_match(i, min_tokens, min_lines) {
                    let len = extend(&streams[sj], j, &streams[si], i);
                    if len >= min_tokens {
                        // Require the run to contain at least one operation — a flat
                        // name/field/literal list (prop list, destructure, import/enum list)
                        // is not extractable logic, however literally it repeats.
                        let has_op = streams[si].op[i..(i + len).min(streams[si].op.len())]
                            .iter()
                            .any(|&o| o);
                        if has_op {
                            let lb = loc_seed(
                                si,
                                ranges[si]
                                    .as_ref()
                                    .expect("selected stream has a range index"),
                                streams,
                                i,
                                i + len,
                            );
                            if lb.lines >= min_lines {
                                let la = loc_seed(
                                    sj,
                                    ranges[sj].as_ref().expect("seen stream has a range index"),
                                    streams,
                                    j,
                                    j + len,
                                );
                                let a = intern_loc(&mut locs, &mut loc_id, la);
                                let b = intern_loc(&mut locs, &mut loc_id, lb);
                                if a != b {
                                    pairs.push((a, b));
                                }
                                // Skip past the matched run in this stream.
                                i += len.max(1);
                                continue;
                            }
                        }
                    }
                }
            } else {
                seen.insert((h, lang), (si, i));
            }
            i += 1;
        }
    }

    (locs, pairs)
}

pub(in crate::contiguous) fn groups_from_primitives(
    locs: Vec<LocSeed>,
    pairs: Vec<(usize, usize)>,
    streams: &[Stream],
    trace_accepted_coverage: bool,
) -> (Vec<crate::Group>, Vec<Vec<crate::AcceptedEdge>>) {
    if locs.is_empty() {
        return (Vec::new(), Vec::new());
    }
    // Cluster instances into families (transitively: copy C of a block joins A,B).
    let mut uf = UnionFind::new(locs.len());
    for &(a, b) in &pairs {
        uf.union(a, b);
    }
    let raw_groups = uf.groups(locs.len());
    let mut groups = Vec::with_capacity(raw_groups.len());
    for members in &raw_groups {
        // The contiguous channel can't score similarity per-pair cheaply; these are
        // exact-token-run clones, so report them at sim 1.0.
        groups.push(crate::Group {
            score: 1.0,
            members: members.iter().map(|&m| locs[m].to_loc(streams)).collect(),
            semantic_laws: Vec::new(),
            abstraction_witness: None,
            witness: Some(crate::EquivalenceWitness {
                evidence: crate::WitnessEvidence::CopyPasteRun,
                graded: None,
                graded_pair: None,
            }),
        });
    }
    if !trace_accepted_coverage {
        return (groups, Vec::new());
    }
    // Distribute direct pairs in one pass. Scanning every pair once per group is
    // O(groups * pairs) on clone-heavy repositories (RxJava has thousands of both).
    let mut member_position = vec![None; locs.len()];
    for (group_index, members) in raw_groups.iter().enumerate() {
        for (local_index, &member) in members.iter().enumerate() {
            member_position[member] = Some((group_index, local_index as u32));
        }
    }
    let mut accepted_edges = vec![Vec::new(); raw_groups.len()];
    for &(left, right) in &pairs {
        let (Some((left_group, left_local)), Some((right_group, right_local))) =
            (member_position[left], member_position[right])
        else {
            continue;
        };
        debug_assert_eq!(left_group, right_group);
        if left_group == right_group {
            accepted_edges[left_group].push(crate::AcceptedEdge {
                left: left_local,
                right: right_local,
                score: 1.0,
                witness_kind: "copy-paste-run",
            });
        }
    }
    (groups, accepted_edges)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn mk(path: &str, tags: Vec<u64>) -> Stream {
        let n = tags.len() as u32;
        Stream {
            root_is_module: false,
            complete_source: false,
            test_spans: Vec::new(),
            containers: Vec::new(),
            source: None,
            path: path.into(),
            lang: nose_il::Lang::Python,
            // These tests exercise the run-matching mechanism, not the operation gate,
            // so every token counts as an operation.
            op: vec![true; tags.len()],
            tags,
            start: (1..=n).collect(),
            end: (1..=n).collect(),
        }
    }

    #[test]
    fn finds_a_shared_sub_unit_run() {
        // A 25-token run shared by two files, wrapped in differing tokens — the kind
        // of mid-function copy-paste the unit-level detector misses.
        let shared: Vec<u64> = (100..125).collect();
        let mut a = vec![1, 2, 3];
        a.extend(&shared);
        a.extend([4, 5]);
        let mut b = vec![9, 8];
        b.extend(&shared);
        b.extend([7, 6, 5, 4]);
        let groups = detect(&[mk("a.py", a), mk("b.py", b)], 10, 3, false).0;
        assert_eq!(groups.len(), 1, "the shared run is one family");
        assert_eq!(groups[0].members.len(), 2, "one site per file");
    }

    fn c_tags(source: &str) -> Vec<u64> {
        let interner = Interner::new();
        let (file, lang) = (nose_il::FileId(0), nose_il::Lang::C);
        let il = nose_frontend::lower_source(file, "a.c", source.as_bytes(), lang, &interner);
        stream(&il.unwrap(), &interner).tags
    }

    #[test]
    fn a_number_suffix_adds_no_token() {
        let tags = |one: &str| c_tags(&format!("long f(int n) {{ return {one} << n; }}"));
        assert_eq!(tags("1UL"), tags("1"));
        assert_ne!(tags("2UL"), tags("1"));
    }

    #[test]
    fn a_field_name_in_a_literal_adds_no_token() {
        let tags = |fields: &str| {
            c_tags(&format!(
                "struct p f(int n) {{ return (struct p){{ {fields} }}; }}"
            ))
        };
        assert_eq!(tags(".x = n, .y = 2"), tags("n, 2"));
    }

    /// The IL tells a store to a global from a store to a local. The copied text does not.
    #[test]
    fn a_global_variable_is_one_token_like_a_local() {
        let body = "if (port > n) { port = n; port++; } return port;";
        let global = c_tags(&format!("int port; int f(int n) {{ {body} }}"));
        let local = c_tags(&format!("int f(int n) {{ int port; {body} }}"));
        assert_eq!(global[global.len() - 15..], local[local.len() - 15..]);
    }

    /// The name in one copy hides a variable, and in the other it is outside the function.
    #[test]
    fn a_hiding_variable_is_the_same_token_as_a_global() {
        let interner = Interner::new();
        let tags = |source: &str| {
            let (file, lang) = (nose_il::FileId(0), nose_il::Lang::JavaScript);
            let il = nose_frontend::lower_source(file, "a.js", source.as_bytes(), lang, &interner);
            stream(&il.unwrap(), &interner).tags
        };
        let body = "size = size + n; go(size, n);";
        let global = tags(&format!("function f(n) {{ {body} }}"));
        let hiding = tags(&format!(
            "function f(n) {{ let size = 1; {{ let size = n; {body} }} return size; }}"
        ));
        let copy = &global[global.len() - 10..];
        assert!(hiding.windows(copy.len()).any(|run| run == copy));
    }

    #[test]
    fn ignores_runs_below_min_tokens() {
        // An 8-token shared run is below the requested 10-token floor → not a clone.
        let shared: Vec<u64> = (200..208).collect();
        let mut a = vec![1, 2];
        a.extend(&shared);
        let mut b = vec![9, 8, 7];
        b.extend(&shared);
        assert!(detect(&[mk("a.py", a), mk("b.py", b)], 10, 3, false)
            .0
            .is_empty());
    }

    #[test]
    fn line_range_index_matches_slice_scan() {
        let mut s = mk("a.py", (0..160).collect());
        for i in 0..s.tags.len() {
            s.start[i] = (200 - i as u32).max(1);
            s.end[i] = i as u32 + 10;
        }
        let index = LineRangeIndex::new(&s);
        for (lo, hi) in [(0, 1), (3, 9), (7, 99), (64, 130), (0, 160)] {
            let expected_start = s.start[lo..hi].iter().copied().min().unwrap();
            let expected_end = s.end[lo..hi].iter().copied().max().unwrap();
            assert_eq!(index.line_span(&s, lo, hi), (expected_start, expected_end));
        }
    }

    /// A run with no operation tokens (a flat name/field/literal list — a prop list, a
    /// destructuring pattern, an import/enum list) is not extractable logic and is
    /// dropped, even when it repeats verbatim and is long enough.
    #[test]
    fn ignores_operationless_runs() {
        let shared: Vec<u64> = (100..125).collect(); // 25 tokens, well over the floor
        let stream = |path: &str| {
            let n = shared.len() as u32;
            Stream {
                root_is_module: false,
                complete_source: false,
                test_spans: Vec::new(),
                containers: Vec::new(),
                source: None,
                path: path.into(),
                lang: nose_il::Lang::Python,
                op: vec![false; shared.len()], // no operations anywhere in the run
                tags: shared.clone(),
                start: (1..=n).collect(),
                end: (1..=n).collect(),
            }
        };
        assert!(
            detect(&[stream("a.py"), stream("b.py")], 10, 3, false)
                .0
                .is_empty(),
            "an operation-free run is not a refactor candidate"
        );
        // The same run with one operation token IS reported.
        let with_op = |path: &str| {
            let mut s = stream(path);
            s.op[5] = true;
            s
        };
        assert_eq!(
            detect(&[with_op("a.py"), with_op("b.py")], 10, 3, false)
                .0
                .len(),
            1,
            "a run containing an operation is a clone"
        );
    }
}
