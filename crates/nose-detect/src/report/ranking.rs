use crate::{Group, Loc, Report};
use nose_semantics::value_law_provenance;
use rayon::prelude::*;
use rustc_hash::FxHashSet;

use super::site_index::SiteIndex;
use super::{
    cover::{may_leave_default, Cover},
    model::{AcceptedCoverage, AcceptedEdge, RefactorFamily},
    paths::{
        is_generated_loc, is_test_loc, module_of, overlap_frac, range_lines, refactor_discount,
        span_lines,
    },
    score::refactor_value,
};

fn time_rank_stage<T>(stage: &str, f: impl FnOnce() -> T) -> T {
    if std::env::var_os("NOSE_TIME").is_none() {
        return f();
    }
    let t0 = std::time::Instant::now();
    let out = f();
    eprintln!(
        "  [time] rank_{stage:<7} {:>7.1}ms",
        t0.elapsed().as_secs_f64() * 1e3
    );
    out
}

/// The distinct keys of `locs` under `key`, sorted. Collect-then-`sort_unstable`+`dedup` is
/// the family-stat idiom for counting distinct files / modules / languages.
fn distinct_by<'a>(locs: &'a [Loc], key: impl Fn(&'a Loc) -> &'a str) -> Vec<&'a str> {
    let mut v: Vec<&'a str> = locs.iter().map(key).collect();
    v.sort_unstable();
    v.dedup();
    v
}

#[cfg(test)]
pub(super) fn family_of(group: &Group) -> RefactorFamily {
    family_of_with_edges(group, None)
}

fn family_of_with_edges(group: &Group, group_edges: Option<&crate::GroupEdges>) -> RefactorFamily {
    let locs = super::sites::collapsed_sites(group);
    let members = locs.len();
    let total_lines: u32 = locs.iter().map(span_lines).sum();
    let mean_lines = if members > 0 {
        total_lines / members as u32
    } else {
        0
    };
    let dup_lines = mean_lines * (members.saturating_sub(1) as u32);

    let files = distinct_by(&locs, |l| l.file.as_str());
    let modules = distinct_by(&locs, |l| module_of(&l.file));
    let langs = distinct_by(&locs, |l| l.lang.as_str());

    let mean_sem = if members > 0 {
        locs.iter().map(|l| l.sem as f64).sum::<f64>() / members as f64
    } else {
        0.0
    };
    let n_test = locs.iter().filter(|l| is_test_loc(l)).count();
    let scope = if n_test == 0 {
        "prod"
    } else if n_test == members {
        "test"
    } else {
        "mixed"
    };
    let all_class = locs.iter().all(|l| l.kind == nose_il::UnitKind::Class);
    let all_generated = locs.iter().all(is_generated_loc);

    let discount = refactor_discount(all_class, mean_sem, all_generated);
    let value = refactor_value(
        mean_lines,
        members,
        group.score,
        files.len(),
        modules.len(),
        langs.len(),
    ) * discount;
    let collapsed_edges = match group_edges {
        Some(crate::GroupEdges::Members(edges)) => {
            collapsed_accepted_edges(group, &locs, edges).into()
        }
        Some(crate::GroupEdges::Sites(edges)) => edges.clone(),
        Some(crate::GroupEdges::AllNonNested(score)) => {
            super::edges::uniform_source_edges(group, &locs, *score)
        }
        None => Default::default(),
    };
    RefactorFamily {
        value,
        members,
        files: files.len(),
        modules: modules.len(),
        languages: langs.len(),
        mean_score: group.score,
        mean_lines,
        dup_lines,
        // Filled in at the presentation layer (needs source access).
        shared_lines: 0,
        params: 0,
        shared_weight: 0.0,
        locations: locs,
        direct_edges: collapsed_edges,
        accepted_coverage: Vec::new(),
        cover: Cover::None,
        display_params: None,
        mean_sem,
        scope,
        discount,
        abstraction_witness: group.abstraction_witness.clone(),
        witness: group.witness.clone(),
        varying_spots: Vec::new(),
        semantic_laws: group
            .semantic_laws
            .iter()
            .filter_map(|&law| value_law_provenance(law))
            .collect(),
        semantic_pack_near: Vec::new(),
        semantic_pack_external_exact: Vec::new(),
    }
}

pub(crate) fn collapsed_accepted_edges(
    group: &Group,
    collapsed_sites: &[Loc],
    group_edges: &[AcceptedEdge],
) -> Vec<AcceptedEdge> {
    if collapsed_sites.len() < 2 {
        return Vec::new();
    }
    let site_of = super::sites::member_sites(group, collapsed_sites);
    let mapped = group_edges.iter().filter_map(|edge| {
        let left = site_of.get(edge.left as usize).copied().flatten()?;
        let right = site_of.get(edge.right as usize).copied().flatten()?;
        (left != right).then_some(AcceptedEdge {
            left: left.min(right),
            right: left.max(right),
            score: edge.score,
            witness_kind: edge.witness_kind,
        })
    });
    if collapsed_sites.len() == 2 {
        return mapped
            .reduce(|mut kept, next| {
                retain_best_edge(&next, &mut kept);
                kept
            })
            .into_iter()
            .collect();
    }
    let mut edges: Vec<AcceptedEdge> = mapped.collect();
    edges.par_sort_unstable_by_key(|edge| (u64::from(edge.left) << 32) | u64::from(edge.right));
    edges.dedup_by(|next, kept| {
        if next.left != kept.left || next.right != kept.right {
            return false;
        }
        retain_best_edge(next, kept);
        true
    });
    edges
}

// Preserve the total-order winner, including signed zero and NaN payloads.
fn retain_best_edge(next: &AcceptedEdge, kept: &mut AcceptedEdge) {
    let order = next.score.total_cmp(&kept.score);
    if order.is_gt() || (order.is_eq() && next.witness_kind < kept.witness_kind) {
        kept.score = next.score;
        kept.witness_kind = next.witness_kind;
    }
}

/// Rank a detection report's groups as refactoring opportunities, highest value
/// first. Trivial families (a single pair of tiny fragments) sink to the bottom.
pub fn rank_families(report: &Report) -> Vec<RefactorFamily> {
    rank(report, false)
}

/// [`rank_families`], followed by the families it dropped that may have to come back. Once the
/// shared lines are known, [`settle_covered`](super::settle_covered) decides.
pub fn rank_families_with_covered(report: &Report) -> Vec<RefactorFamily> {
    rank(report, true)
}

fn rank(report: &Report, with_covered: bool) -> Vec<RefactorFamily> {
    let mut fams: Vec<RefactorFamily> = time_rank_stage("map", || {
        report
            .groups
            .par_iter()
            .enumerate()
            .map(|(index, group)| {
                family_of_with_edges(group, report.accepted_group_edges.get(index))
            })
            // A raw group can collapse to one reported site when all of its matches are
            // overlapping windows in the same file. That is not a clone family, and it must
            // not subsume a real multi-site family before the CLI's min-member gate drops it.
            .filter(|f| f.members >= 2)
            .collect()
    });
    // Dedup overlapping families by total span, LARGEST FIRST, so the most complete
    // family of a region is the one kept and the sub-blocks inside it are dropped. (A
    // value/extractability order would keep whichever scored highest — often a sub-block
    // — leaving its enclosing family *also* in the list: the same OAuth test-server or
    // design-verifier function reported as several overlapping entries. The caller
    // re-sorts the survivors by the chosen key, so this order only governs dedup.)
    // Sort LARGEST span first (then value), with a min-location final tie-break so this is a TOTAL
    // order: families that tie on span AND value still sort deterministically by source position,
    // not by upstream group-iteration order. Without it, two equal-span/value families could be
    // deduped in either direction depending on map-iteration order, making the kept set (and so the
    // dup-gate count) sensitive to incidental ordering. (The gate is otherwise fully deterministic:
    // FxHash and IEEE `+−×÷`/`sqrt` are platform-independent, so CI and local agree exactly.)
    time_rank_stage("sort", || {
        fams.sort_by(|a, b| {
            total_span(b)
                .cmp(&total_span(a))
                // A connected family hides no other kind, so it must come after one at its sites.
                .then_with(|| is_connected(a).cmp(&is_connected(b)))
                .then_with(|| is_same_unit(a).cmp(&is_same_unit(b)))
                .then(b.value.total_cmp(&a.value))
                .then_with(|| family_min_loc(a).cmp(&family_min_loc(b)))
                .then_with(|| site_ranges(a).cmp(&site_ranges(b)))
                .then_with(|| site_kinds(a).cmp(&site_kinds(b)))
                // `<a><b>` can have the lines of the `<b>` inside.
                .then(b.mean_sem.total_cmp(&a.mean_sem))
        })
    });
    // Keep a family unless an already-kept (larger) one covers it. The index compares only
    // families with sites in the same files, and finds the lines there without a scan.
    let mut kept: Vec<RefactorFamily> = Vec::with_capacity(fams.len());
    let mut covered = Vec::new();
    let mut sites = SiteIndex::default();
    time_rank_stage("dedup", || {
        for mut f in fams {
            let subsumer = sites.first_cover(&f.locations, |ki| may_cover(&kept[ki], &f));
            if let Some(ki) = subsumer {
                let may_return = with_covered
                    && f.recommended_surface() == "default"
                    && may_leave_default(&kept[ki]);
                if may_return {
                    kept[ki].cover = Cover::Outer(ki);
                    let mut inner = f.clone();
                    inner.cover = Cover::Inner(ki);
                    covered.push(inner);
                }
                if !f.direct_edges.is_empty() {
                    f.accepted_coverage.push(AcceptedCoverage {
                        sites: std::mem::take(&mut f.locations),
                        edges: std::mem::take(&mut f.direct_edges),
                    });
                }
                merge_accepted_coverage(
                    &mut kept[ki].accepted_coverage,
                    std::mem::take(&mut f.accepted_coverage),
                );
            } else {
                sites.push(&f.locations);
                kept.push(f);
            }
        }
    });
    kept.append(&mut covered);
    kept
}

/// Whether a list that shows `outer` needs no entry for the smaller `inner`.
pub(super) fn covers(outer: &RefactorFamily, inner: &RefactorFamily) -> bool {
    may_cover(outer, inner) && subsumes(outer, inner)
}

/// [`covers`] apart from where the sites are.
fn may_cover(outer: &RefactorFamily, inner: &RefactorFamily) -> bool {
    !is_same_unit(outer)
        && (!is_connected(outer) || is_connected(inner))
        && (!is_same_unit(inner) || same_sites(outer, inner))
        && !hides_proof(outer, inner)
        && !holds_all_in_one(outer, inner)
}

/// Whether one site of `outer` has all sites of `inner`. Then `inner` repeats something within that
/// site, and `outer`, which says that the whole site is like another one, says nothing about it.
fn holds_all_in_one(outer: &RefactorFamily, inner: &RefactorFamily) -> bool {
    let Some((first, rest)) = inner.locations.split_first() else {
        return false;
    };
    let is_there = |site: &Loc| site.file == first.file;
    let mut lines: Vec<_> = inner
        .locations
        .iter()
        .map(|it| (it.start_line, it.end_line))
        .collect();
    lines.sort_unstable();
    // A run of tokens that starts a few lines further down is no repetition.
    let is_apart = lines.windows(2).all(|pair| pair[0].1 < pair[1].0);
    is_apart
        && inner.locations.len() > 1
        && rest.iter().all(is_there)
        && outer.locations.iter().any(|site| {
            let mut inside = inner.locations.iter();
            is_there(site) && inside.all(|it| overlap_frac(site, it) >= SUBSUME_COVER)
        })
}

fn is_connected(family: &RefactorFamily) -> bool {
    matches!(
        family.witness.as_ref().map(|witness| witness.kind()),
        Some("connected-mapped-sub-dag" | "bounded-same-unit-window")
    )
}

fn is_same_unit(family: &RefactorFamily) -> bool {
    family.witness.as_ref().map(|witness| witness.kind()) == Some("bounded-same-unit-window")
}

fn same_sites(left: &RefactorFamily, right: &RefactorFamily) -> bool {
    if left.locations.len() != right.locations.len() {
        return false;
    }
    has_sites(right, left)
}

fn merge_accepted_coverage(existing: &mut Vec<AcceptedCoverage>, incoming: Vec<AcceptedCoverage>) {
    for obligation in incoming {
        let duplicate = existing.iter().any(|current| {
            current.sites.len() == obligation.sites.len()
                && current.sites.iter().zip(&obligation.sites).all(|(a, b)| {
                    a.file == b.file && a.start_line == b.start_line && a.end_line == b.end_line
                })
                && current.edges == obligation.edges
        });
        if !duplicate {
            existing.push(obligation);
        }
    }
}

/// Total source lines a family spans across all its sites — its "size" for dedup.
fn total_span(f: &RefactorFamily) -> u32 {
    f.locations.iter().map(range_lines).sum()
}

/// A family's lexicographically smallest site `(file, start_line, end_line)` — a stable identity
/// used only as the final dedup-sort tie-break, so equal-span/value families order deterministically
/// by source position rather than by incidental group-iteration order.
pub(super) fn family_min_loc(f: &RefactorFamily) -> Option<(&str, u32, u32)> {
    f.locations
        .iter()
        .map(|l| (l.file.as_str(), l.start_line, l.end_line))
        .min()
}

/// Every site of a family in source order: the last word when two families start alike.
fn site_ranges(f: &RefactorFamily) -> Vec<(&str, u32, u32)> {
    let mut sites = f
        .locations
        .iter()
        .map(|l| (l.file.as_str(), l.start_line, l.end_line))
        .collect::<Vec<_>>();
    sites.sort_unstable();
    sites
}

/// What stands at the sites, whole units first, and the witness. A method and its body have the
/// same lines, and which family came first upstream depends on whether a cache was used.
fn site_kinds(f: &RefactorFamily) -> (Vec<(bool, u8)>, Option<&'static str>) {
    let kinds = f.locations.iter().map(super::sites::unit_rank);
    let mut kinds = kinds.collect::<Vec<_>>();
    kinds.sort_unstable();
    (kinds, f.witness.as_ref().map(|witness| witness.kind()))
}

/// Whether `inner` proves equal what `outer` calls similar at the very same sites. Dropping it
/// would drop the claim; a proof about smaller parts of the sites stays covered.
fn hides_proof(outer: &RefactorFamily, inner: &RefactorFamily) -> bool {
    let kind = |family: &RefactorFamily| family.witness.as_ref().map(|witness| witness.kind());
    kind(inner) == Some("exact-value-graph")
        && matches!(
            kind(outer),
            Some("structural-similarity" | "shared-sub-dag")
        )
        && has_sites(outer, inner)
}

/// Whether `outer` has every site of `inner`. In generated pages both can have thousands.
fn has_sites(outer: &RefactorFamily, inner: &RefactorFamily) -> bool {
    fn place(site: &Loc) -> (&str, u32, u32) {
        (&site.file, site.start_line, site.end_line)
    }
    let places = outer.locations.iter().map(place).collect::<FxHashSet<_>>();
    let mut sites = inner.locations.iter();
    sites.all(|site| places.contains(&place(site)))
}

/// Does family `outer` subsume `inner` — i.e. every `inner` site lands on (mostly
/// inside) some `outer` site in the same file? Then `inner` reports the same regions
/// already covered. This catches two cases the field eval flagged as double-counting:
/// strict containment (a shared loop body reported alongside the enclosing functions),
/// and **window-shifted overlap** — the contiguous channel finding the same run at a
/// few different start lines, surfacing as several near-identical families. Requiring
/// the bulk (≥60%) of each inner site to fall in an outer site collapses both without
/// merging genuinely distinct code (which would need >60% line overlap to qualify).
pub(super) fn subsumes(outer: &RefactorFamily, inner: &RefactorFamily) -> bool {
    // No site-count guard: a single large outer site can cover several smaller inner
    // sites, so requiring `outer.len() >= inner.len()` wrongly kept those (double-counted)
    // inner families. Coverage alone — every inner site ≥60% inside some same-file outer
    // site — is the criterion. The caller only ever asks whether a larger-span (kept)
    // family subsumes a smaller one, so this can't collapse genuinely distinct code.
    inner.locations.iter().all(|i| {
        outer
            .locations
            .iter()
            .any(|o| o.file == i.file && overlap_frac(o, i) >= SUBSUME_COVER)
    })
}

pub(super) const SUBSUME_COVER: f64 = 0.60;

pub(super) fn overlap_frac_span(start_line: u32, end_line: u32, inner: &Loc) -> f64 {
    let start = start_line.max(inner.start_line);
    let end = end_line.min(inner.end_line);
    if end < start {
        return 0.0;
    }
    (end - start + 1) as f64 / range_lines(inner) as f64
}
