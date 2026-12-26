//! Exact multiset intersections shared across a row of structural comparisons.
use super::multisets::{Multisets, Sketch};
use super::{ScoreInputs, StructuralDetector, UnitFeat};
use crate::exact_policy::{exact_claim_eligible_parts, exact_value_rich, Unread};
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use std::cell::{Cell, RefCell};

#[derive(Clone, Copy)]
pub(super) struct Overlap<'a> {
    pub value: f64,
    pub equal_value: bool,
    pub shape: f64,
    pub shared_anchor: u32,
    pub alignment: Alignment<'a>,
}

pub trait PreparedScores: Sync {
    /// Scores in the order of `right`, exactly equal to the original detector.
    fn row(&self, left: usize, right: &[usize]) -> Vec<f64>;

    /// Like [`Self::row`], but a score below its floor may come out lower than it is. `floors` has
    /// one for each input in `right`.
    fn row_above(&self, left: usize, right: &[usize], _floors: &[f64]) -> Vec<f64> {
        self.row(left, right)
    }
}

/// Stands for a score below its floor.
const DROPPED: f64 = f64::NEG_INFINITY;

pub(super) struct ExactScores {
    /// Equal for equal values, and [`NO_VALUE`] for a unit that is never exact.
    values: Vec<u32>,
    unread: Vec<Option<Unread>>,
}

const NO_VALUE: u32 = u32::MAX;

impl ExactScores {
    pub(super) fn new(units: &[&UnitFeat]) -> Self {
        let mut known = FxHashMap::default();
        let values = units.iter().map(|unit| {
            if !crate::exact_policy::exact_claim_eligible(unit) {
                return NO_VALUE;
            }
            let next = known.len() as u32;
            *known.entry(unit.value.as_slice()).or_insert(next)
        });
        let values = values.collect::<Vec<_>>();
        let unread = units.iter().zip(&values);
        let unread = unread.map(|(unit, &value)| (value != NO_VALUE).then(|| Unread::of(unit)));
        Self {
            unread: unread.collect(),
            values,
        }
    }
}

impl PreparedScores for ExactScores {
    fn row(&self, left: usize, right: &[usize]) -> Vec<f64> {
        let mut scores = vec![0.0; right.len()];
        let value = self.values[left];
        if let Some(unread) = self.unread[left] {
            for (score, &right) in scores.iter_mut().zip(right) {
                if self.values[right] == value
                    && self.unread[right].is_some_and(|it| unread.agrees(it))
                {
                    *score = 1.0;
                }
            }
        }
        scores
    }
}

pub(super) struct StructuralScores<'a> {
    detector: &'a StructuralDetector,
    inputs: Vec<ScoreInputs<'a>>,
    values: Multisets,
    shapes: Multisets,
    linear: Vec<usize>,
    linear_count: usize,
    /// What is asked first about each input. There are millions of pairs, and `inputs` is far too
    /// large for that.
    sizes: Vec<Size>,
    anchors: Option<Anchors<'a>>,
}

#[derive(Clone, Copy)]
struct Size {
    values: Sketch,
    shapes: Sketch,
    /// Whether the value fingerprint is long enough to be trusted alone.
    is_rich: bool,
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

/// The alignments of one row by the class of the other sequence: units with the same sequence share
/// one. Each row has a number of its own, so nothing has to be cleared for the next one.
#[derive(Default)]
struct Alignments {
    row: u64,
    known: Vec<Cell<(u64, f64)>>,
}

#[derive(Clone, Copy)]
pub(super) struct Alignment<'a> {
    row: u64,
    known: &'a Cell<(u64, f64)>,
}

impl Alignments {
    fn next_row(classes: usize) -> Self {
        let mut row = ROWS.with(|spare| spare.borrow_mut().pop().unwrap_or_default());
        row.row += 1;
        if row.known.len() < classes {
            row.known.resize(classes, Cell::new((0, 0.0)));
        }
        row
    }

    fn of(&self, class: usize) -> Alignment<'_> {
        let known = &self.known[class];
        Alignment {
            row: self.row,
            known,
        }
    }

    fn give_back(self) {
        ROWS.with(|spare| spare.borrow_mut().push(self));
    }
}

thread_local! {
    static ROWS: RefCell<Vec<Alignments>> = const { RefCell::new(Vec::new()) };
}

impl Alignment<'_> {
    pub(super) fn get_or_init(self, align: impl FnOnce() -> f64) -> f64 {
        let (row, known) = self.known.get();
        if row == self.row {
            return known;
        }
        let score = align();
        self.known.set((self.row, score));
        score
    }
}

impl<'a> StructuralScores<'a> {
    pub(super) fn new(detector: &'a StructuralDetector, units: &[&'a UnitFeat]) -> Self {
        let inputs = units.iter().map(|&u| ScoreInputs::from(u));
        let inputs = inputs.collect::<Vec<_>>();
        let linear_classes = || {
            let mut ids = FxHashMap::default();
            let classes = inputs.iter().map(|i| {
                let next = ids.len();
                *ids.entry(i.linear).or_insert(next)
            });
            (classes.collect(), ids.len())
        };
        let anchors = || {
            let all = || Anchors::new(inputs.iter().map(|i| i.anchors.0));
            detector.candidate_mode.then(all)
        };
        let ((values, shapes), ((linear, linear_count), anchors)) = rayon::join(
            || {
                rayon::join(
                    || Multisets::new(inputs.iter().map(|i| i.value)),
                    || Multisets::new(inputs.iter().map(|i| i.shapes)),
                )
            },
            || rayon::join(linear_classes, anchors),
        );
        let sizes = (0..inputs.len()).into_par_iter().map(|input| Size {
            values: values.sketch(input),
            shapes: shapes.sketch(input),
            is_rich: exact_value_rich(inputs[input].value.len()),
        });
        let sizes = sizes.collect();
        Self {
            detector,
            inputs,
            values,
            shapes,
            linear,
            linear_count,
            sizes,
            anchors,
        }
    }
}

impl StructuralScores<'_> {
    /// Whether the overlap decides alone: without protocols and exact claims on the left side.
    fn is_by_overlap(&self, left: usize) -> bool {
        let input = &self.inputs[left];
        let exact = self.detector.asks_for_exact(input)
            && exact_claim_eligible_parts(input.exact_safe, input.value.len());
        self.detector.candidate_mode && !exact && input.semantic_pack_near_protocols.is_empty()
    }

    /// Few pairs of a large project come near their floor. So each step gives up the pairs whose
    /// highest possible score after it is below.
    fn by_overlap(&self, left: usize, right: &[usize], floor: impl Fn(usize) -> f64) -> Vec<f64> {
        let anchors = self.anchors.as_ref().map(|a| a.row(left));
        let shared_anchor = |right: usize| anchors.as_ref().map_or(0, |a| a.shared[right]);
        let mut scores = vec![DROPPED; right.len()];
        let size = self.sizes[left];
        let detector = self.detector;

        // The position, the input and the least overlap of the values.
        let mut near = Vec::with_capacity(right.len());
        for (at, &id) in right.iter().enumerate() {
            let other = self.sizes[id];
            let shape = size.shapes.highest(other.shapes);
            let least = detector.least_value(floor(at), size.is_rich && other.is_rich, shape);
            if size.values.highest(other.values) >= least {
                near.push((at, id, least));
            } else if shared_anchor(id) > 0 {
                near.push((at, id, DROPPED));
            }
        }
        if !near.is_empty() {
            let values = self.values.row(left, near.len());
            let near = near.into_iter().filter_map(|(at, id, least)| {
                let least = if shared_anchor(id) > 0 {
                    DROPPED
                } else {
                    least
                };
                Some((at, id, values.jaccard_above(id, least)?))
            });
            let near = near.collect::<Vec<_>>();
            let shapes = self.shapes.row(left, near.len());
            let alignments = Alignments::next_row(self.linear_count);
            for (at, id, value) in near {
                let rich = size.is_rich && self.sizes[id].is_rich;
                let anchor = shared_anchor(id);
                let least = match anchor {
                    0 => detector.least_shape(floor(at), rich, value),
                    _ => DROPPED,
                };
                let Some(shape) = shapes.jaccard_above(id, least) else {
                    continue;
                };
                let align =
                    || crate::align::ransac_ratio(self.inputs[left].linear, self.inputs[id].linear);
                scores[at] = detector.candidate_score(
                    value,
                    rich,
                    false,
                    || shape,
                    || anchor,
                    || alignments.of(self.linear[id]).get_or_init(align),
                );
            }
            alignments.give_back();
        }
        if let Some(anchors) = anchors {
            anchors.give_back();
        }
        scores
    }
}

impl PreparedScores for StructuralScores<'_> {
    fn row_above(&self, left: usize, right: &[usize], floors: &[f64]) -> Vec<f64> {
        match self.is_by_overlap(left) {
            true => self.by_overlap(left, right, |at| floors[at]),
            false => self.row(left, right),
        }
    }

    fn row(&self, left: usize, right: &[usize]) -> Vec<f64> {
        if self.is_by_overlap(left) {
            return self.by_overlap(left, right, |_| DROPPED);
        }
        let alignments = Alignments::next_row(self.linear_count);
        let anchors = self.anchors.as_ref().map(|a| a.row(left));
        let shared_anchor = |right: usize| anchors.as_ref().map_or(0, |a| a.shared[right]);
        let values = self.values.row(left, right.len());
        let shapes = self.shapes.row(left, right.len());
        let score = |right: usize| {
            let alignment = alignments.of(self.linear[right]);
            let value = values.jaccard(right);
            self.detector.score_inputs(
                &self.inputs[left],
                &self.inputs[right],
                Some(Overlap {
                    value,
                    equal_value: self.values.classes[left] == self.values.classes[right],
                    shape: shapes.jaccard(right),
                    shared_anchor: shared_anchor(right),
                    alignment,
                }),
            )
        };
        let scores = right.iter().map(|&right| score(right)).collect();
        alignments.give_back();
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
        // One detector for both is as good as the better of the two.
        let near = || StructuralDetector::candidates(0.75).with_threshold(0.8);
        let (both, near) = (near(), near().without_exact_behavior());
        let classes = both.score_classes(&units).unwrap();
        for (left, right) in
            (0..units.len()).flat_map(|left| rights.iter().map(move |&r| (left, r)))
        {
            let score = |left: usize| {
                let (left, right) = (&units[left], &units[right]);
                let best = exact.score(left, right).max(near.score(left, right));
                assert_eq!(both.score(left, right).to_bits(), best.to_bits());
                best
            };
            assert_eq!(score(left).to_bits(), score(classes[left]).to_bits());
        }
        let mut given_up = 0;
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
                            for floor in [0.1, 0.5, 0.7, 0.85] {
                                // A floor of its own for each input, as files have.
                                let floors =
                                    (0..rights.len()).map(|at| floor + (at % 5) as f64 * 0.02);
                                let floors = floors.collect::<Vec<_>>();
                                let some = prepared.row_above(left, &rights, &floors);
                                for (at, (&some, &score)) in some.iter().zip(&scores).enumerate() {
                                    let same = some.to_bits() == score.to_bits();
                                    let dropped = some == DROPPED && score < floors[at];
                                    assert!(same || dropped, "{some} for {score}");
                                    given_up += usize::from(dropped);
                                }
                            }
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
        assert!(given_up > 1000, "{given_up}");
    }
}
