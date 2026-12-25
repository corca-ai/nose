//! Exact multiset intersections shared across a row of structural comparisons.
use super::{multisets::Multisets, ScoreInputs, StructuralDetector, UnitFeat};
use crate::exact_policy::{exact_claim_eligible_parts, exact_value_rich, Unread};
use rustc_hash::FxHashMap;
use std::cell::{OnceCell, RefCell};

#[derive(Clone, Copy)]
pub(super) struct Overlap<'a> {
    pub value: f64,
    pub equal_value: bool,
    pub shape: f64,
    pub shared_anchor: u32,
    pub alignment: &'a OnceCell<f64>,
}

pub trait PreparedScores: Sync {
    /// Scores in the order of `right`, exactly equal to the original detector.
    fn row(&self, left: usize, right: &[usize]) -> Vec<f64>;
}

pub(super) struct ExactScores(Vec<Option<(usize, Unread)>>);

impl ExactScores {
    pub(super) fn new(units: &[&UnitFeat]) -> Self {
        let mut values = FxHashMap::default();
        Self(
            units
                .iter()
                .map(|unit| {
                    if !crate::exact_policy::exact_claim_eligible(unit) {
                        return None;
                    }
                    let next = values.len();
                    let value = *values.entry(unit.value.as_slice()).or_insert(next);
                    Some((value, Unread::of(unit)))
                })
                .collect(),
        )
    }
}

impl PreparedScores for ExactScores {
    fn row(&self, left: usize, right: &[usize]) -> Vec<f64> {
        right
            .iter()
            .map(|&right| match (self.0[left], self.0[right]) {
                (Some(a), Some(b)) if a.0 == b.0 && a.1.agrees(b.1) => 1.0,
                _ => 0.0,
            })
            .collect()
    }
}

pub(super) struct StructuralScores<'a> {
    detector: &'a StructuralDetector,
    inputs: Vec<ScoreInputs<'a>>,
    values: Multisets,
    shapes: Multisets,
    linear: Vec<usize>,
    linear_count: usize,
    /// For each input, whether its value fingerprint is long enough to be trusted alone. A row
    /// asks for millions of inputs, and `inputs` is far too large for that.
    rich: Vec<bool>,
    anchors: Option<Anchors<'a>>,
}

struct Anchors<'a> {
    inputs: Vec<&'a [nose_normalize::Anchor]>,
    postings: FxHashMap<(u64, usize), Vec<(usize, u32)>>,
}

impl<'a> Anchors<'a> {
    fn new(inputs: impl Iterator<Item = &'a [nose_normalize::Anchor]>) -> Self {
        let inputs = inputs.collect::<Vec<_>>();
        let mut postings: FxHashMap<_, Vec<_>> = FxHashMap::default();
        for (id, anchors) in inputs.iter().enumerate() {
            for run in anchors.chunk_by(|a, b| a.hash == b.hash) {
                for (occurrence, anchor) in run.iter().enumerate() {
                    postings
                        .entry((anchor.hash, occurrence))
                        .or_default()
                        .push((id, anchor.weight));
                }
            }
        }
        Self { inputs, postings }
    }

    /// The heaviest anchor that `left` shares with each input. Most inputs share none.
    fn row(&self, left: usize) -> SharedAnchors {
        let floor = nose_normalize::anchor_min_weight();
        let mut row = SPARE.with(|spare| spare.borrow_mut().pop().unwrap_or_default());
        if row.shared.len() < self.inputs.len() {
            row.shared.resize(self.inputs.len(), 0);
        }
        for run in self.inputs[left].chunk_by(|a, b| a.hash == b.hash) {
            for (occurrence, anchor) in run.iter().enumerate() {
                if anchor.weight < floor {
                    continue;
                }
                for &(id, weight) in &self.postings[&(anchor.hash, occurrence)] {
                    if weight >= floor {
                        if row.shared[id] == 0 {
                            row.touched.push(id);
                        }
                        row.shared[id] = row.shared[id].max(anchor.weight.min(weight));
                    }
                }
            }
        }
        row
    }
}

thread_local! {
    /// Tables of zeros, as in `multisets`.
    static SPARE: RefCell<Vec<SharedAnchors>> = const { RefCell::new(Vec::new()) };
}

#[derive(Default)]
struct SharedAnchors {
    shared: Vec<u32>,
    touched: Vec<usize>,
}

impl SharedAnchors {
    /// Clear the table for the next row.
    fn give_back(mut self) {
        for id in self.touched.drain(..) {
            self.shared[id] = 0;
        }
        SPARE.with(|spare| spare.borrow_mut().push(self));
    }
}

impl<'a> StructuralScores<'a> {
    pub(super) fn new(detector: &'a StructuralDetector, units: &[&'a UnitFeat]) -> Self {
        let inputs = units
            .iter()
            .map(|&u| ScoreInputs::from(u))
            .collect::<Vec<_>>();
        let values = Multisets::new(inputs.iter().map(|i| i.value));
        let shapes = Multisets::new(inputs.iter().map(|i| i.shapes));
        let mut linear_ids = FxHashMap::default();
        let linear = inputs
            .iter()
            .map(|i| {
                let next = linear_ids.len();
                *linear_ids.entry(i.linear).or_insert(next)
            })
            .collect();
        let linear_count = linear_ids.len();
        let rich = inputs.iter().map(|i| exact_value_rich(i.value.len()));
        let rich = rich.collect();
        let anchors = detector
            .candidate_mode
            .then(|| Anchors::new(inputs.iter().map(|i| i.anchors.0)));
        Self {
            detector,
            inputs,
            values,
            shapes,
            linear,
            linear_count,
            rich,
            anchors,
        }
    }
}

impl PreparedScores for StructuralScores<'_> {
    fn row(&self, left: usize, right: &[usize]) -> Vec<f64> {
        // A small fraction of representatives can still contain very long fingerprints.
        // Compare feature work before choosing lookups for each pair.
        let direct = right.len() < 8
            || (right.len() < self.inputs.len() / 8 && {
                let lookups = right.iter().fold(0usize, |work, &right| {
                    work.saturating_add(self.values.lookups(right))
                        .saturating_add(self.shapes.lookups(right))
                });
                let indexed = self
                    .values
                    .estimated_row_work(left)
                    .saturating_add(self.shapes.estimated_row_work(left));
                lookups < indexed
            });
        let alignment = vec![OnceCell::new(); if direct { 0 } else { self.linear_count }];
        let anchors = self.anchors.as_ref().map(|a| a.row(left));
        let shared_anchor = |right: usize| anchors.as_ref().map_or(0, |a| a.shared[right]);
        // Without protocols and exact claims on the left side, the overlap decides alone.
        let input = &self.inputs[left];
        let exact = self.detector.exact_behavior
            && exact_claim_eligible_parts(input.exact_safe, input.value.len());
        let by_overlap =
            self.detector.candidate_mode && !exact && input.semantic_pack_near_protocols.is_empty();
        let score = |right: usize, value: f64, shape: f64, alignment: &OnceCell<f64>| {
            if by_overlap {
                let align = || crate::align::ransac_ratio(input.linear, self.inputs[right].linear);
                return self.detector.candidate_score(
                    value,
                    self.rich[left] && self.rich[right],
                    false,
                    || shape,
                    || shared_anchor(right),
                    || *alignment.get_or_init(align),
                );
            }
            self.detector.score_inputs(
                &self.inputs[left],
                &self.inputs[right],
                Some(Overlap {
                    value,
                    equal_value: self.values.classes[left] == self.values.classes[right],
                    shape,
                    shared_anchor: shared_anchor(right),
                    alignment,
                }),
            )
        };
        let scores = if direct {
            let (values, shapes) = (self.values.counts(left), self.shapes.counts(left));
            let direct = right.iter().map(|&right| {
                let (value, shape) = (values.jaccard(right), shapes.jaccard(right));
                score(right, value, shape, &OnceCell::new())
            });
            direct.collect()
        } else {
            let (values, shapes) = (self.values.row(left), self.shapes.row(left));
            let indexed = right.iter().map(|&right| {
                let value = values[self.values.classes[right]];
                let shape = shapes[self.shapes.classes[right]];
                score(right, value, shape, &alignment[self.linear[right]])
            });
            indexed.collect()
        };
        if let Some(anchors) = anchors {
            anchors.give_back();
        }
        scores
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DetectOptions, Detector};
    use nose_il::{FileId, Interner, Lang};

    #[test]
    fn indexed_anchors_preserve_ordered_duplicate_matching_and_weight_floor() {
        let floor = nose_normalize::anchor_min_weight();
        let data = (0..32)
            .map(|i| {
                (0..i % 13)
                    .map(|j| nose_normalize::Anchor {
                        hash: (j / 3) as u64,
                        weight: floor.saturating_sub(2) + (i + j) % 7,
                        line_start: i,
                        line_end: i + j,
                        source_is_local: i % 2 == 0,
                    })
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        let index = Anchors::new(data.iter().map(Vec::as_slice));
        for (left, a) in data.iter().enumerate() {
            let row = index.row(left);
            for (right, b) in data.iter().enumerate() {
                assert_eq!(
                    row.shared[right],
                    crate::candidates::shared_anchor_weight(a, b)
                );
            }
            row.give_back();
        }
    }

    #[test]
    fn sparse_rows_with_long_repeated_fingerprints_keep_direct_scores() {
        let units = crate::test_support::scoring_units(128)
            .into_iter()
            .map(|mut unit| {
                unit.value = vec![7; 4096];
                unit.exact_safe = false;
                unit
            })
            .collect::<Vec<_>>();
        let detector = StructuralDetector::candidates(0.75);
        let prepared = detector
            .prepare_scores(&units.iter().collect::<Vec<_>>())
            .unwrap();
        let rights = (0..8).collect::<Vec<_>>();
        for (&right, score) in rights.iter().zip(prepared.row(0, &rights)) {
            assert_eq!(
                score.to_bits(),
                detector.score(&units[0], &units[right]).to_bits()
            );
        }
    }

    #[test]
    fn alignment_classes_ignore_only_the_existing_unread_suffix() {
        let mut units = crate::test_support::scoring_units(2);
        let (left, right) = units.split_at_mut(1);
        let (left, right) = (&mut left[0], &mut right[0]);
        left.linear = vec![7; 4096];
        right.linear = left.linear.clone();
        let limit = crate::align::alignment_input(&left.linear).len();
        right.linear[limit..].fill(11);
        let detector = StructuralDetector::strict(0.75);
        let classes = detector.score_classes(&units).unwrap();
        assert_eq!(classes[0], classes[1]);
        assert_eq!(
            crate::align::ransac_ratio(&units[0].linear, &units[1].linear),
            1.0
        );
        units[1].linear[limit - 1] = 13;
        let classes = detector.score_classes(&units).unwrap();
        assert_ne!(classes[0], classes[1]);
    }

    #[test]
    fn prepared_scores_match_direct_scores_including_rejected_pairs() {
        let interner = Interner::new();
        let il = nose_frontend::lower_source(
            FileId(0),
            "f.py",
            b"def f(x):\n    y = x * x\n    return y + 1\n",
            Lang::Python,
            &interner,
        )
        .unwrap();
        let opts = DetectOptions {
            min_lines: 1,
            min_tokens: 1,
            ..Default::default()
        };
        let units = (0..80)
            .map(|i| {
                let mut unit = crate::units_of_file(&il, &interner, &opts).remove(0);
                let features = |salt| {
                    let mut values = (0..i % 19)
                        .map(|j| ((i * salt + j * j) % 23) as u64)
                        .collect::<Vec<_>>();
                    values.sort_unstable();
                    values
                };
                unit.value = features(3);
                unit.shapes = features(5);
                unit.lits = features(7);
                unit.returns = features(11);
                unit.linear = (0..i % 23).map(|j| ((i + j) % 7) as u64).collect();
                unit.exact_safe = i % 3 == 0;
                unit
            })
            .collect::<Vec<_>>();
        let representatives = units.iter().collect::<Vec<_>>();
        let exact = crate::ExactBehaviorDetector;
        let prepared = exact.prepare_scores(&representatives).unwrap();
        let rights = (0..units.len()).collect::<Vec<_>>();
        for left in 0..units.len() {
            for (&right, score) in rights.iter().zip(prepared.row(left, &rights)) {
                assert_eq!(
                    score.to_bits(),
                    exact.score(&units[left], &units[right]).to_bits()
                );
            }
        }
        for candidate in [false, true] {
            for exact in [false, true] {
                for threshold in [0.0, 0.7, 0.95] {
                    let mut detector = if candidate {
                        StructuralDetector::candidates(0.75)
                    } else {
                        StructuralDetector::strict(0.75)
                    }
                    .with_threshold(threshold);
                    detector.exact_behavior = exact;
                    let prepared = detector.prepare_scores(&representatives).unwrap();
                    for left in 0..units.len() {
                        for rights in [(0..units.len()).rev().collect::<Vec<_>>(), vec![0, 3, 7]] {
                            let scores = prepared.row(left, &rights);
                            for (&right, score) in rights.iter().zip(scores) {
                                assert_eq!(
                                    score.to_bits(),
                                    detector.score(&units[left], &units[right]).to_bits(),
                                    "{candidate}/{exact}/{threshold}: {left}/{right}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}
