//! A quotient of the candidate relation, refined by exact scoring inputs.
//! Members share every bucket, so every outside endpoint sees the entire row
//! or none of it. Location-dependent exclusions are applied after that relation.
use super::super::connected_pricing::{path_classes, SeedSelection, SharedFloors};
use super::DetectionStages;
use crate::{DetectOptions, Detector, UnitFeat};
use rayon::prelude::*;
use rustc_hash::FxHashMap;

mod neighbors;
use neighbors::{Neighborhoods, Scratch};

#[cfg(test)]
mod tests;

struct Row {
    class: usize,
    members: Vec<usize>,
    buckets: Vec<usize>,
    /// Source spans that several units have, in order, with how many of them are here.
    shared_spans: Vec<(usize, usize)>,
    connected: bool,
    paths: Vec<usize>,
    by_path: FxHashMap<usize, Vec<usize>>,
}

/// What each pair of rows asks for. A [`Row`] is too large to load for that.
struct Outline {
    members: u32,
    first: u32,
    /// The only file with members, or [`SEVERAL`].
    path: u32,
    shares_spans: bool,
    connected: bool,
}

const SEVERAL: u32 = u32::MAX;

impl Outline {
    fn of(row: &Row) -> Self {
        Self {
            members: row.members.len() as u32,
            first: row.members[0] as u32,
            path: match row.paths[..] {
                [path] => path as u32,
                _ => SEVERAL,
            },
            shares_spans: !row.shared_spans.is_empty(),
            connected: row.connected,
        }
    }
}

struct PairSources<'a> {
    units: &'a [UnitFeat],
    paths: &'a [usize],
    spans: &'a [usize],
}

impl Row {
    /// For each of `neighbors` a score that a pair must reach to be accepted or to become a seed.
    /// The seeds that this row adds only raise it.
    fn floors(
        &self,
        neighbors: &[usize],
        rows: &[Row],
        outlines: &[Outline],
        seeds: &SeedSelection<'_, super::super::ScoredCandidate>,
        opts: &DetectOptions,
        out: &mut Vec<f64>,
    ) {
        let connects = opts.connected_witnesses && self.connected;
        let floors = seeds.floors(&self.paths);
        out.clear();
        out.extend(neighbors.iter().map(|&right| {
            let outline = &outlines[right];
            if !(connects && outline.connected) {
                return opts.threshold;
            }
            let first = (self.members[0], outline.first as usize);
            let floor = match outline.path {
                SEVERAL => floors.with(first, &rows[right].paths),
                path => floors.with(first, &[path as usize]),
            };
            floor.min(opts.threshold)
        }));
    }

    /// The number of pairs of units in the pairs of this row, which is `id`, with `neighbors`.
    fn candidates(
        &self,
        id: usize,
        neighbors: &[usize],
        rows: &[Row],
        outlines: &[Outline],
    ) -> usize {
        let counts = neighbors
            .iter()
            .filter(|&&right| id <= right)
            .map(|&right| {
                let outline = &outlines[right];
                match id == right || outline.shares_spans && outlines[id].shares_spans {
                    true => self.pair_count(&rows[right], id == right),
                    false => self.members.len() * outline.members as usize,
                }
            });
        counts.sum()
    }

    fn collect_seeds(
        &self,
        other: &Row,
        score: f64,
        threshold: f64,
        sources: &PairSources<'_>,
        seeds: &mut SeedSelection<'_, super::super::ScoredCandidate>,
    ) {
        for &left in &self.members {
            let members = if score >= threshold {
                other
                    .by_path
                    .get(&sources.paths[left])
                    .map_or(&[][..], Vec::as_slice)
            } else {
                &other.members
            };
            let start = members.partition_point(|&right| right <= left);
            for &right in &members[start..] {
                if sources.spans[left] == sources.spans[right] {
                    continue;
                }
                let ordinary_score =
                    (!crate::locations::is_nested(&sources.units[left], &sources.units[right]))
                        .then_some(score);
                if ordinary_score.is_none_or(|s| s < threshold) {
                    let candidate = super::super::ScoredCandidate {
                        left,
                        right,
                        ordinary_score,
                    };
                    seeds.push(candidate, (left, right), candidate);
                }
            }
        }
    }

    fn pair_count(&self, other: &Row, same: bool) -> usize {
        if same {
            self.members.len() * (self.members.len() - 1) / 2
                - self
                    .shared_spans
                    .iter()
                    .map(|(_, n)| n * (n - 1) / 2)
                    .sum::<usize>()
        } else {
            let (a, b) = if self.shared_spans.len() < other.shared_spans.len() {
                (&self.shared_spans, &other.shared_spans)
            } else {
                (&other.shared_spans, &self.shared_spans)
            };
            self.members.len() * other.members.len()
                - a.iter()
                    .filter_map(|(span, count)| {
                        let at = b.binary_search_by_key(span, |(span, _)| *span).ok()?;
                        Some(count * b[at].1)
                    })
                    .sum::<usize>()
        }
    }
}

fn rows(
    units: &[UnitFeat],
    buckets: &[Vec<u32>],
    spans: &[usize],
    classes: &[usize],
) -> (Vec<Row>, Neighborhoods) {
    let membership = crate::lsh::membership(units.len(), buckets);
    let mut ids = FxHashMap::default();
    let mut rows: Vec<Row> = Vec::new();
    let mut span_rows = Vec::with_capacity(units.len());
    for (index, memberships) in membership.iter().enumerate() {
        let connected = units[index].connected_tokens.len()
            >= super::super::connected_pricing::MIN_PRODUCT_SEED_NODES;
        let next = rows.len();
        let row = *ids
            .entry((classes[index], memberships, connected))
            .or_insert(next);
        if row == next {
            rows.push(Row {
                class: classes[index],
                members: Vec::new(),
                buckets: memberships.clone(),
                shared_spans: Vec::new(),
                connected,
                paths: Vec::new(),
                by_path: FxHashMap::default(),
            });
        }
        rows[row].members.push(index);
        span_rows.push((spans[index], row));
    }
    // This also puts the spans of each row in order.
    span_rows.par_sort_unstable();
    for members in span_rows.chunk_by(|a, b| a.0 == b.0) {
        if members.len() > 1 {
            for same in members.chunk_by(|a, b| a.1 == b.1) {
                rows[same[0].1].shared_spans.push((same[0].0, same.len()));
            }
        }
    }
    let mut bucket_rows = vec![Vec::new(); buckets.len()];
    for (id, row) in rows.iter().enumerate() {
        for &bucket in &row.buckets {
            bucket_rows[bucket].push(id);
        }
    }
    let ends = rows
        .iter()
        .map(|row| (row.members[0], row.members[row.members.len() - 1]));
    let bucket_rows = Neighborhoods::new(&ends.collect::<Vec<_>>(), bucket_rows);
    (rows, bucket_rows)
}

/// The accepted rows of each row, with their scores.
type Relations = Vec<Vec<(usize, f64)>>;

/// One result of `partials`, which are in the order of the rows.
fn merged(
    partials: Vec<(DetectionStages, Relations)>,
    mut seeds: SeedSelection<'_, super::super::ScoredCandidate>,
) -> (DetectionStages, Relations) {
    let mut result = DetectionStages::fresh(Vec::new(), Vec::new(), Vec::new());
    let mut relations = Vec::new();
    for (partial, accepted) in partials {
        result.candidate_count += partial.candidate_count;
        relations.extend(accepted);
        for candidate in partial.scored {
            seeds.push(candidate, (candidate.left, candidate.right), candidate);
        }
    }
    result.scored = seeds.finish();
    (result, relations)
}

pub(super) fn score(
    units: &[UnitFeat],
    opts: &DetectOptions,
    detector: &dyn Detector,
    buckets: &[Vec<u32>],
    spans: &[usize],
    classes: &[usize],
) -> DetectionStages {
    let (mut rows, bucket_rows) = rows(units, buckets, spans, classes);
    let representatives = rows
        .iter()
        .map(|row| &units[row.members[0]])
        .collect::<Vec<_>>();
    let prepared = detector.prepare_scores(&representatives);
    let paths = units.iter().map(|u| u.path.as_str()).collect::<Vec<_>>();
    let weights = units
        .iter()
        .map(|u| u.connected_tokens.len())
        .collect::<Vec<_>>();
    let path_ids = path_classes(&paths);
    rows.par_iter_mut().for_each(|row| {
        row.paths = row.members.iter().map(|&id| path_ids[id]).collect();
        row.paths.sort_unstable();
        row.paths.dedup();
        for &unit in &row.members {
            row.by_path.entry(path_ids[unit]).or_default().push(unit);
        }
    });
    let outlines = rows.iter().map(Outline::of).collect::<Vec<_>>();
    let sources = PairSources {
        units,
        paths: &path_ids,
        spans,
    };
    let floors = SharedFloors::new(&path_ids);
    let chunk_size = rows.len().div_ceil(rayon::current_num_threads() * 4).max(1);
    let partials = rows
        .par_chunks(chunk_size)
        .enumerate()
        .map(|(chunk_id, chunk)| {
            let mut result = DetectionStages::fresh(Vec::new(), Vec::new(), Vec::new());
            let mut relations = vec![Vec::new(); chunk.len()];
            let mut scratch = Scratch::new(rows.len());
            let mut neighbors = Vec::new();
            let mut least = Vec::new();
            let mut memo = FxHashMap::default();
            let mut seeds = SeedSelection::new(&path_ids, &weights, opts.threshold, &floors);
            for (offset, row) in chunk.iter().enumerate() {
                let row_id = chunk_id * chunk_size + offset;
                bucket_rows.collect(
                    row_id,
                    row.members[0],
                    &row.buckets,
                    &mut scratch,
                    &mut neighbors,
                );
                result.candidate_count += row.candidates(row_id, &neighbors, &rows, &outlines);
                row.floors(&neighbors, &rows, &outlines, &seeds, opts, &mut least);
                let scores = match &prepared {
                    Some(prepared) => prepared.row_above(row_id, &neighbors, &least),
                    None => {
                        // Score classes are interchangeable, but source admission is per edge.
                        memo.clear();
                        let score = |&right: &usize| {
                            *memo.entry(rows[right].class).or_insert_with(|| {
                                detector.score(representatives[row_id], representatives[right])
                            })
                        };
                        neighbors.iter().map(score).collect()
                    }
                };
                for (position, &score) in scores.iter().enumerate() {
                    if score < least[position] {
                        continue;
                    }
                    let right_id = neighbors[position];
                    let right_row = &rows[right_id];
                    let connected =
                        opts.connected_witnesses && row.connected && right_row.connected;
                    if score >= opts.threshold {
                        relations[offset].push((right_id, score));
                    }
                    // The floor was right before this row chose its first seeds.
                    let may_connect = connected
                        && (score >= opts.threshold
                            || seeds.may_select(
                                score,
                                (row.members[0], right_row.members[0]),
                                &row.paths,
                                &right_row.paths,
                            ));
                    if may_connect {
                        row.collect_seeds(right_row, score, opts.threshold, &sources, &mut seeds);
                    }
                }
            }
            result.scored = seeds.finish();
            (result, relations)
        })
        .collect::<Vec<_>>();
    let seeds = SeedSelection::new(&path_ids, &weights, opts.threshold, &floors);
    let (mut result, relations) = merged(partials, seeds);
    result.accepted = super::super::accepted::AcceptedPairs::from_rows(
        units,
        &path_ids,
        &rows.into_iter().map(|row| row.members).collect::<Vec<_>>(),
        relations,
    );
    result
}
