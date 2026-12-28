use crate::{
    align,
    detectors::env_or,
    exact_policy::{exact_claim_eligible, Unread},
    locations::{connected_loc_of, group_locations},
    lsh,
    model::{EnclosingUnit, EquivalenceWitness, Group},
    options::DetectOptions,
    units::{self, UnitFeat},
    ExactValueClasses,
};
use nose_semantics::ValueLaw;
use rayon::prelude::*;
use rustc_hash::FxHashMap;
mod coverage;
mod exact_classes;
use crate::orchestration::accepted::AcceptedPairs;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ConnectedRoute {
    Mapped,
    CompleteExit,
    Nested,
    SameUnit,
}

#[derive(Clone, Copy)]
pub(crate) struct ConnectedAccepted {
    pub left: usize,
    pub right: usize,
    pub score: f64,
    pub witness: crate::ConnectedWitness,
    pub route: ConnectedRoute,
}

fn equal_values(members: &[usize], units: &[UnitFeat]) -> bool {
    let first = &units[members[0]];
    members
        .iter()
        .all(|&m| exact_claim_eligible(&units[m]) && units[m].value == first.value)
}

fn witness_kind(members: &[usize], units: &[UnitFeat]) -> &'static str {
    if equal_values(members, units) && all_same_unread(members, units) {
        "exact-value-graph"
    } else if (members.len() == 2
        && shared_anchor_weight(&units[members[0]].anchors, &units[members[1]].anchors) > 0)
        || (members.len() > 2 && shared_subdag_hash(members, units).is_some())
    {
        "shared-sub-dag"
    } else {
        "structural-similarity"
    }
}

/// Every pair must agree: a member in another language agrees with two types that differ.
fn all_same_unread(members: &[usize], units: &[UnitFeat]) -> bool {
    let distinct = members
        .iter()
        .map(|&m| Unread::of(&units[m]))
        .collect::<rustc_hash::FxHashSet<_>>();
    distinct
        .iter()
        .all(|a| distinct.iter().all(|&b| a.agrees(b)))
}

fn group_witness(members: &[usize], units: &[UnitFeat]) -> EquivalenceWitness {
    match witness_kind(members, units) {
        "exact-value-graph" => EquivalenceWitness {
            evidence: crate::WitnessEvidence::ExactValueGraph {
                value_nodes: units[members[0]].value.len(),
            },
            graded: None,
            graded_pair: None,
        },
        "shared-sub-dag" => EquivalenceWitness {
            evidence: crate::WitnessEvidence::SharedSubDag,
            graded: None,
            graded_pair: None,
        },
        "structural-similarity" => {
            let first = &units[members[0]];
            let (mut vj, mut sj) = (0.0, 0.0);
            for &m in &members[1..] {
                vj += align::multiset_jaccard(&first.value, &units[m].value);
                sj += align::multiset_jaccard(&first.shapes, &units[m].shapes);
            }
            let n = (members.len().saturating_sub(1)).max(1) as f64;
            EquivalenceWitness {
                evidence: crate::WitnessEvidence::StructuralSimilarity {
                    mean_value_jaccard: round3(vj / n),
                    mean_shape_jaccard: round3(sj / n),
                },
                graded: None,
                graded_pair: None,
            }
        }
        _ => unreachable!("witness_kind returns a closed set of witness categories"),
    }
}

#[cfg(test)]
pub(crate) fn structural_candidates(
    units: &[UnitFeat],
    opts: &DetectOptions,
) -> Vec<(usize, usize)> {
    lsh::pairs(
        units.len(),
        &structural_buckets(units, opts),
        &source_span_groups(units),
    )
}

/// Equal source spans in one file cannot produce an ordinary edge (nesting)
/// or a connected descendant edge (strict containment is required). Keep all
/// cross-file and strictly nested pairs, which can still carry valid evidence.
pub(crate) fn source_span_groups(units: &[UnitFeat]) -> Vec<usize> {
    let mut groups = FxHashMap::default();
    units
        .iter()
        .map(|unit| {
            let next = groups.len();
            *groups
                .entry((unit.path.as_str(), unit.start_line, unit.end_line))
                .or_insert(next)
        })
        .collect()
}

/// One union owns both budget counting and clean candidate generation. Bucket
/// membership deduplication preserves every pair, including non-hub edges.
pub(crate) fn structural_buckets(units: &[UnitFeat], opts: &DetectOptions) -> Vec<Vec<u32>> {
    prepared_candidates(units, opts).buckets
}

pub(crate) struct PreparedCandidates<'a> {
    pub buckets: Vec<Vec<u32>>,
    pub exact_values: Option<ExactValueClasses<'a>>,
}

pub(crate) fn prepared_candidates<'a>(
    units: &'a [UnitFeat],
    opts: &DetectOptions,
) -> PreparedCandidates<'a> {
    let mut buckets = Vec::new();
    let mut exact_values = None;
    if opts.value_candidates {
        if opts.value_lsh_candidates {
            buckets.extend(lsh::buckets(units.len(), |i| &units[i].minhash, opts.bands));
        }
        let (exact_buckets, classes) = exact_value_buckets(units);
        buckets.extend(exact_buckets);
        exact_values = Some(ExactValueClasses { units, classes });
    }
    if opts.shape_candidates {
        buckets.extend(lsh::buckets(
            units.len(),
            |i| &units[i].shape_minhash,
            opts.bands,
        ));
        // Retain the existing rare-anchor floor, frequency ceiling and pair cap.
        buckets.extend(
            anchor_candidates(units)
                .into_iter()
                .map(|(a, b)| vec![a as u32, b as u32]),
        );
    }
    buckets.par_sort_unstable();
    buckets.dedup();
    PreparedCandidates {
        buckets,
        exact_values,
    }
}

/// Build the report's `groups` from the clustered components.
///
/// Group score = mean of the accepted-pair scores within the group. Accumulate it in
/// ONE pass over `accepted` instead of rescanning every accepted pair for every group
/// (which was O(groups × accepted) — ~1e9 iterations / ~0.9s on guava's 17.6k groups ×
/// 59k pairs, the detector's real hot spot). Each accepted pair was unioned, so its two
/// endpoints share a component; index its contribution by that component's root. The
/// per-group sum still walks `accepted` in order, so the float total — and the rounded
/// score — is byte-identical to the per-group rescan.
pub(crate) fn build_groups(
    units: &[UnitFeat],
    accepted: &AcceptedPairs,
    raw_groups: &[Vec<usize>],
    enclosing: &[Option<EnclosingUnit>],
    opts: &DetectOptions,
    trace_accepted_coverage: bool,
) -> (Vec<Group>, Vec<crate::GroupEdges>) {
    let mut member_group = vec![None; units.len()];
    for (group_index, members) in raw_groups.iter().enumerate() {
        for &member in members {
            member_group[member] = Some(group_index);
        }
    }
    let by_group = accepted.group_scores(&member_group, raw_groups.len());
    // The first claim of a group takes its place and its edges; proven sets inside follow.
    let (raw_groups, proven): (Vec<_>, Vec<_>) = raw_groups
        .par_iter()
        .map(|members| {
            let mut claims = exact_classes::claims(members, units);
            let first = claims.similar.unwrap_or_else(|| claims.exact.remove(0));
            (first, claims.exact)
        })
        .unzip();
    let proven = proven.concat();
    let build = |members: &Vec<usize>, score: f64| {
        let witness = group_witness(members, units);
        let equal_values = matches!(
            &witness.evidence,
            crate::WitnessEvidence::ExactValueGraph { .. }
        );
        let mut locs = group_locations(units, members, enclosing, equal_values);
        // If every member shares a heavy sub-DAG (a partial / sub-DAG clone), annotate each
        // site with its OWN source range for that shared computation — so the report can point
        // at where the shared logic lives in each copy, not just that one exists.
        if let Some(hash) = shared_subdag_hash(members, units) {
            for (&m, loc) in members.iter().zip(locs.iter_mut()) {
                if let Some(a) = units[m].anchors.iter().find(|a| a.hash == hash) {
                    if a.line_start > 0 || a.line_end > 0 {
                        loc.shared_subdag = Some((a.line_start, a.line_end));
                        loc.shared_source_region = units[m]
                            .source_document
                            .as_ref()
                            .filter(|_| a.source_is_local)
                            .and_then(|source| source.line_region(a.line_start, a.line_end));
                    }
                }
            }
        }
        Group {
            score: round3(score),
            members: locs,
            semantic_laws: semantic_laws_for_members(members, units),
            abstraction_witness: if opts.abstraction_witnesses {
                units::abstraction_family_witness(members.iter().map(|&m| &units[m]))
            } else {
                None
            },
            witness: Some(witness),
        }
    };
    let mut groups: Vec<Group> = raw_groups
        .par_iter()
        .zip(&by_group)
        .map(|(members, &(sum, n))| build(members, if n == 0 { 0.0 } else { sum / n as f64 }))
        .collect();
    let mut accepted_group_edges = if trace_accepted_coverage {
        coverage::accepted_edges_by_group(units, &raw_groups, &groups, accepted)
    } else {
        Vec::new()
    };
    groups.par_extend(proven.par_iter().map(|members| build(members, 1.0)));
    if trace_accepted_coverage {
        let edges = proven.iter().map(|_| crate::GroupEdges::AllNonNested(1.0));
        accepted_group_edges.extend(edges);
    }
    (groups, accepted_group_edges)
}

pub(crate) fn build_connected_groups(
    units: &[UnitFeat],
    accepted: &[ConnectedAccepted],
    enclosing: &[Option<EnclosingUnit>],
    opts: &DetectOptions,
    trace_accepted_coverage: bool,
) -> (Vec<Group>, Vec<Vec<crate::AcceptedEdge>>) {
    let groups = accepted
        .iter()
        .map(|pair| {
            let left = connected_loc_of(
                &units[pair.left],
                enclosing[pair.left].clone(),
                pair.witness.left_lines,
                pair.witness.mapped_nodes,
            );
            let right = connected_loc_of(
                &units[pair.right],
                enclosing[pair.right].clone(),
                pair.witness.right_lines,
                pair.witness.mapped_nodes,
            );
            let members = [pair.left, pair.right];
            Group {
                score: round3(pair.score),
                members: vec![left, right],
                semantic_laws: semantic_laws_for_members(&members, units),
                abstraction_witness: if opts.abstraction_witnesses
                    && !matches!(pair.route, ConnectedRoute::SameUnit)
                {
                    units::abstraction_family_witness(members.iter().map(|&m| &units[m]))
                } else {
                    None
                },
                witness: Some(EquivalenceWitness {
                    evidence: if matches!(pair.route, ConnectedRoute::SameUnit) {
                        crate::WitnessEvidence::BoundedSameUnitWindow {
                            value_nodes: pair.witness.mapped_nodes as usize,
                        }
                    } else {
                        crate::WitnessEvidence::ConnectedMappedSubDag {
                            value_nodes: pair.witness.mapped_nodes as usize,
                        }
                    },
                    graded: None,
                    graded_pair: None,
                }),
            }
        })
        .collect();
    let edges = if trace_accepted_coverage {
        accepted
            .iter()
            .map(|pair| {
                vec![crate::AcceptedEdge {
                    left: 0,
                    right: 1,
                    score: round3(pair.score),
                    witness_kind: if matches!(pair.route, ConnectedRoute::SameUnit) {
                        "bounded-same-unit-window"
                    } else {
                        "connected-mapped-sub-dag"
                    },
                }]
            })
            .collect()
    } else {
        Vec::new()
    };
    (groups, edges)
}

fn semantic_laws_for_members(members: &[usize], units: &[UnitFeat]) -> Vec<ValueLaw> {
    let mut laws = members
        .iter()
        .flat_map(|&member| units[member].semantic_laws.iter().copied())
        .collect::<Vec<_>>();
    laws.sort_unstable();
    laws.dedup();
    laws
}

fn exact_value_buckets(units: &[UnitFeat]) -> (Vec<Vec<u32>>, Vec<usize>) {
    type Alike = FxHashMap<Unread, Vec<u32>>;
    let mut by_value: FxHashMap<(&[u64], u64), Alike> = FxHashMap::default();
    let mut classes = vec![0; units.len()];
    for (idx, unit) in units.iter().enumerate() {
        if exact_claim_eligible(unit) {
            let members = by_value
                .entry((unit.value.as_slice(), unit.unread.binding))
                .or_default()
                .entry(Unread::of(unit))
                .or_default();
            members.push(idx as u32);
            // Zero is the common rejected-score class. Eligible singleton classes
            // survive even when their bucket produces no candidate pairs.
            classes[idx] = members[0] as usize + 1;
        }
    }
    let mut buckets = Vec::new();
    for alike in by_value.into_values() {
        let mut types = alike.keys().map(|unread| unread.types);
        let first = types.next();
        if types.all(|next| Some(next) == first) {
            buckets.extend(alike.into_values());
        } else {
            // Units in different languages match although their types are spelled differently.
            let mut members = alike.into_values().flatten().collect::<Vec<_>>();
            members.sort_unstable();
            buckets.push(members);
        }
    }
    buckets.retain(|members| members.len() >= 2);
    (buckets, classes)
}

/// An anchor present in more than this many units is boilerplate (a common idiom), not a
/// specific extractable sub-computation — skip it. Env-overridable.
pub(crate) fn anchor_max_df() -> usize {
    use std::sync::OnceLock;
    static D: OnceLock<usize> = OnceLock::new();
    *D.get_or_init(|| env_or("NOSE_ANCHOR_MAX_DF", 6.0) as usize)
}

pub(crate) const ANCHOR_PAIR_CAP: usize = 64;

/// Partial / sub-DAG clone candidates: units that share a RARE heavy anchor — an extractable
/// common sub-computation that whole-unit Jaccard misses. Index anchor → units; for anchors
/// present in `2..=anchor_max_df` units, emit their pairs (capped per bucket). Common anchors
/// (boilerplate above the df ceiling) are skipped so this stays specific.
fn anchor_candidates(units: &[UnitFeat]) -> Vec<(usize, usize)> {
    // Anchors are COLLECTED at the finer containment floor; the near channel keeps its
    // own coarser floor at every consumption point, so its behavior is unchanged.
    let floor = nose_normalize::anchor_min_weight();
    let mut buckets: FxHashMap<u64, Vec<usize>> = FxHashMap::default();
    for (idx, unit) in units.iter().enumerate() {
        for a in &unit.anchors {
            if a.weight < floor {
                continue;
            }
            buckets.entry(a.hash).or_default().push(idx);
        }
    }
    let max_df = anchor_max_df();
    let mut out = Vec::new();
    for members in buckets.values() {
        if members.len() < 2 || members.len() > max_df {
            continue;
        }
        out.extend(
            lsh::bucket_pairs(members)
                .take(ANCHOR_PAIR_CAP)
                .map(|(a, b)| ordered_pair(a, b)),
        );
    }
    out
}

/// The heaviest sub-DAG anchor present in EVERY member of a group (`None` if none is shared by
/// all) — the shared computation the report annotates each site with. For a 2-member partial clone
/// this is the shared anchor; for a larger family it is the common heavy computation.
pub(crate) fn shared_subdag_hash(members: &[usize], units: &[UnitFeat]) -> Option<u64> {
    if members.len() < 2 {
        return None;
    }
    let floor = nose_normalize::anchor_min_weight();
    units[members[0]]
        .anchors
        .iter()
        .filter(|a| {
            a.weight >= floor
                && members[1..]
                    .iter()
                    .all(|&m| units[m].anchors.iter().any(|b| b.hash == a.hash))
        })
        .max_by_key(|a| a.weight)
        .map(|a| a.hash)
}

/// The weight of the LARGEST sub-DAG the two units share (0 if none) — a shared anchor is a
/// shared extractable sub-computation, and a bigger one is a stronger partial-clone signal.
/// Both anchor lists are sorted by hash, so this is a linear merge.
pub(crate) fn shared_anchor_weight(
    a: &[nose_normalize::Anchor],
    b: &[nose_normalize::Anchor],
) -> u32 {
    shared_anchor_weight_at_floor(a, b, nose_normalize::anchor_min_weight())
}

pub(crate) fn shared_anchor_weight_at_floor(
    a: &[nose_normalize::Anchor],
    b: &[nose_normalize::Anchor],
    floor: u32,
) -> u32 {
    let (mut i, mut j, mut best) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        match a[i].hash.cmp(&b[j].hash) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                if a[i].weight >= floor && b[j].weight >= floor {
                    best = best.max(a[i].weight.min(b[j].weight));
                }
                i += 1;
                j += 1;
            }
        }
    }
    best
}

#[inline]
fn ordered_pair(i: usize, j: usize) -> (usize, usize) {
    if i < j {
        (i, j)
    } else {
        (j, i)
    }
}

pub(crate) fn round3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}
