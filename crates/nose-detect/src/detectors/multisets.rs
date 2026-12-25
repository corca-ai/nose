//! Weighted Jaccard of one feature multiset with many others.
use rustc_hash::FxHashMap;
use std::cell::RefCell;

pub(super) struct Multisets {
    /// The distinct multiset of each input.
    pub classes: Vec<usize>,
    lens: Vec<usize>,
    /// Bounds of each distinct multiset in `runs`.
    starts: Vec<usize>,
    /// Features, numbered from zero over all inputs, and how often each occurs.
    runs: Vec<(u32, u32)>,
    postings: Vec<Postings>,
}

#[derive(Default)]
struct Postings {
    // Common features start at one everywhere and record only missing classes.
    complement: bool,
    members: Vec<usize>,
    repeated: Vec<(usize, usize)>,
}

impl Multisets {
    /// Inputs are sorted, with duplicates kept as multiplicity.
    pub(super) fn new<'a>(inputs: impl Iterator<Item = &'a [u64]>) -> Self {
        let mut ids = FxHashMap::default();
        let mut features = FxHashMap::default();
        let (mut lens, mut starts, mut runs) = (Vec::new(), vec![0], Vec::new());
        let mut postings: Vec<Postings> = Vec::new();
        let classes = inputs
            .map(|input| {
                let next = lens.len();
                let id = *ids.entry(input).or_insert(next);
                if id == next {
                    lens.push(input.len());
                    for run in input.chunk_by(|a, b| a == b) {
                        let feature = *features.entry(run[0]).or_insert_with(|| {
                            postings.push(Postings::default());
                            postings.len() - 1
                        });
                        runs.push((feature as u32, run.len() as u32));
                        postings[feature].members.push(id);
                        if run.len() > 1 {
                            postings[feature].repeated.push((id, run.len() - 1));
                        }
                    }
                    starts.push(runs.len());
                }
                id
            })
            .collect();
        for posting in &mut postings {
            if posting.members.len() > lens.len() / 2 {
                let mut present = posting.members.iter().copied().peekable();
                posting.members = (0..lens.len())
                    .filter(|id| {
                        if present.peek() == Some(id) {
                            present.next();
                            false
                        } else {
                            true
                        }
                    })
                    .collect();
                posting.complement = true;
            }
        }
        Self {
            classes,
            lens,
            starts,
            runs,
            postings,
        }
    }

    fn runs(&self, class: usize) -> &[(u32, u32)] {
        &self.runs[self.starts[class]..self.starts[class + 1]]
    }

    /// Lookups that [`Counts::jaccard`] makes for one input.
    pub(super) fn lookups(&self, input: usize) -> usize {
        self.runs(self.classes[input]).len()
    }

    pub(super) fn estimated_row_work(&self, left: usize) -> usize {
        let runs = self.runs(self.classes[left]);
        runs.iter().fold(
            runs.len().saturating_mul(2).saturating_add(self.lens.len()),
            |work, &(feature, count)| {
                let posting = &self.postings[feature as usize];
                work.saturating_add(posting.members.len())
                    .saturating_add(if count > 1 { posting.repeated.len() } else { 0 })
            },
        )
    }

    fn jaccard(&self, left: usize, right: usize, shared: usize) -> f64 {
        let union = self.lens[left] + self.lens[right] - shared;
        if union == 0 {
            1.0
        } else {
            shared as f64 / union as f64
        }
    }

    /// The score of `left` with every distinct multiset.
    pub(super) fn row(&self, left: usize) -> Vec<f64> {
        let left = self.classes[left];
        let runs = self.runs(left);
        let baseline = runs
            .iter()
            .filter(|&&(feature, _)| self.postings[feature as usize].complement)
            .count();
        let mut intersections = vec![baseline; self.lens.len()];
        for &(feature, count) in runs {
            let posting = &self.postings[feature as usize];
            if posting.complement {
                for &id in &posting.members {
                    intersections[id] -= 1;
                }
            } else {
                for &id in &posting.members {
                    intersections[id] += 1;
                }
            }
            if count > 1 {
                for &(id, extra) in &posting.repeated {
                    intersections[id] += extra.min(count as usize - 1);
                }
            }
        }
        intersections
            .into_iter()
            .enumerate()
            .map(|(right, shared)| self.jaccard(left, right, shared))
            .collect()
    }

    /// Prepare `left` for scores with a few others.
    pub(super) fn counts(&self, left: usize) -> Counts<'_> {
        let left = self.classes[left];
        let mut counts = SPARE.with(|spare| spare.borrow_mut().pop().unwrap_or_default());
        if counts.len() < self.postings.len() {
            counts.resize(self.postings.len(), 0);
        }
        for &(feature, count) in self.runs(left) {
            counts[feature as usize] = count;
        }
        Counts {
            all: self,
            left,
            counts,
        }
    }
}

thread_local! {
    /// Tables of zeros. A row writes only the features of its left input, so clearing those
    /// is much cheaper than a new table.
    static SPARE: RefCell<Vec<Vec<u32>>> = const { RefCell::new(Vec::new()) };
}

/// How often the left input has each feature.
pub(super) struct Counts<'a> {
    all: &'a Multisets,
    left: usize,
    counts: Vec<u32>,
}

impl Counts<'_> {
    /// The same value as [`crate::align::multiset_jaccard`] of the two inputs.
    pub(super) fn jaccard(&self, right: usize) -> f64 {
        let right = self.all.classes[right];
        let shared = self
            .all
            .runs(right)
            .iter()
            .map(|&(feature, count)| self.counts[feature as usize].min(count) as usize)
            .sum();
        self.all.jaccard(self.left, right, shared)
    }
}

impl Drop for Counts<'_> {
    fn drop(&mut self) {
        let mut counts = std::mem::take(&mut self.counts);
        for &(feature, _) in self.all.runs(self.left) {
            counts[feature as usize] = 0;
        }
        SPARE.with(|spare| spare.borrow_mut().push(counts));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexed_multisets_preserve_multiplicity_and_empty_identity() {
        let data = [
            vec![],
            vec![1],
            vec![1, 1, 2],
            vec![1, 2, 2, 2],
            vec![7, 8],
            vec![1, 1, 2],
        ];
        let index = Multisets::new(data.iter().map(Vec::as_slice));
        for (left, a) in data.iter().enumerate() {
            let (row, counts) = (index.row(left), index.counts(left));
            for (right, b) in data.iter().enumerate() {
                let direct = crate::align::multiset_jaccard(a, b).to_bits();
                assert_eq!(row[index.classes[right]].to_bits(), direct);
                assert_eq!(counts.jaccard(right).to_bits(), direct);
            }
        }
    }
}
