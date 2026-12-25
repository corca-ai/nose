//! Weighted Jaccard of one feature multiset with many others.
use rustc_hash::FxHashMap;
use std::cell::RefCell;

pub(super) struct Multisets {
    /// The distinct multiset of each input.
    pub classes: Vec<usize>,
    lens: Vec<u32>,
    features: Lists<u32>,
    /// The features that occur more than once, and how often after the first time.
    repeats: Lists<(u32, u32)>,
    /// By feature. Features are numbered from zero over all inputs, the most common first, so
    /// that most lookups stay in the same part of a table.
    postings: Vec<Postings>,
}

/// One list for each distinct multiset, all in one allocation.
struct Lists<T> {
    starts: Vec<usize>,
    items: Vec<T>,
}

impl<T> Lists<T> {
    fn new() -> Self {
        Self {
            starts: vec![0],
            items: Vec::new(),
        }
    }

    fn end_list(&mut self) {
        self.starts.push(self.items.len());
    }

    fn of(&self, class: usize) -> &[T] {
        &self.items[self.starts[class]..self.starts[class + 1]]
    }
}

#[derive(Default)]
struct Postings {
    // Common features start at one everywhere and record only missing classes.
    complement: bool,
    members: Vec<u32>,
    repeated: Vec<(u32, u32)>,
}

/// `both` is the size of the two multisets together.
fn jaccard(both: u32, shared: u32) -> f64 {
    let union = both - shared;
    if union == 0 {
        1.0
    } else {
        f64::from(shared) / f64::from(union)
    }
}

impl Multisets {
    /// Inputs are sorted, with duplicates kept as multiplicity.
    pub(super) fn new<'a>(inputs: impl Iterator<Item = &'a [u64]>) -> Self {
        let mut ids = FxHashMap::default();
        let mut numbers = FxHashMap::default();
        let mut lens = Vec::new();
        let (mut features, mut repeats) = (Lists::new(), Lists::new());
        let mut postings: Vec<Postings> = Vec::new();
        let classes = inputs
            .map(|input| {
                let next = lens.len();
                let id = *ids.entry(input).or_insert(next);
                if id == next {
                    lens.push(input.len() as u32);
                    for run in input.chunk_by(|a, b| a == b) {
                        let feature = *numbers.entry(run[0]).or_insert_with(|| {
                            postings.push(Postings::default());
                            postings.len() - 1
                        });
                        features.items.push(feature as u32);
                        postings[feature].members.push(id as u32);
                        if run.len() > 1 {
                            postings[feature]
                                .repeated
                                .push((id as u32, run.len() as u32 - 1));
                            repeats.items.push((feature as u32, run.len() as u32 - 1));
                        }
                    }
                    features.end_list();
                    repeats.end_list();
                }
                id
            })
            .collect();
        let mut by_use = (0..postings.len()).collect::<Vec<_>>();
        by_use.sort_by_key(|&feature| std::cmp::Reverse(postings[feature].members.len()));
        let mut renumbered = vec![0; postings.len()];
        for (number, &feature) in by_use.iter().enumerate() {
            renumbered[feature] = number as u32;
        }
        for feature in &mut features.items {
            *feature = renumbered[*feature as usize];
        }
        for (feature, _) in &mut repeats.items {
            *feature = renumbered[*feature as usize];
        }
        let take = |&feature: &usize| std::mem::take(&mut postings[feature]);
        let mut postings = by_use.iter().map(take).collect::<Vec<_>>();
        for posting in &mut postings {
            if posting.members.len() > lens.len() / 2 {
                let mut present = posting.members.iter().copied().peekable();
                posting.members = (0..lens.len() as u32)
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
            features,
            repeats,
            postings,
        }
    }

    /// Lookups that [`Counts::jaccard`] makes for one input.
    pub(super) fn lookups(&self, input: usize) -> usize {
        self.features.of(self.classes[input]).len()
    }

    pub(super) fn estimated_row_work(&self, left: usize) -> usize {
        let class = self.classes[left];
        let features = self.features.of(class);
        let fixed = features.len().saturating_mul(2) + self.lens.len();
        let members = features
            .iter()
            .map(|&feature| self.postings[feature as usize].members.len());
        let repeats = self.repeats.of(class).iter();
        let repeated = repeats.map(|&(feature, _)| self.postings[feature as usize].repeated.len());
        members.chain(repeated).fold(fixed, usize::saturating_add)
    }

    fn jaccard(&self, left: usize, right: usize, shared: u32) -> f64 {
        jaccard(self.lens[left] + self.lens[right], shared)
    }

    /// The score of `left` with every distinct multiset.
    pub(super) fn row(&self, left: usize) -> Vec<f64> {
        let left = self.classes[left];
        let features = self.features.of(left);
        let baseline = features
            .iter()
            .filter(|&&feature| self.postings[feature as usize].complement)
            .count() as u32;
        let mut intersections = vec![baseline; self.lens.len()];
        for &feature in features {
            let posting = &self.postings[feature as usize];
            if posting.complement {
                for &id in &posting.members {
                    intersections[id as usize] -= 1;
                }
            } else {
                for &id in &posting.members {
                    intersections[id as usize] += 1;
                }
            }
        }
        for &(feature, count) in self.repeats.of(left) {
            for &(id, extra) in &self.postings[feature as usize].repeated {
                intersections[id as usize] += extra.min(count);
            }
        }
        let len = self.lens[left];
        let shared = intersections.iter().zip(&self.lens);
        shared
            .map(|(&shared, &right)| jaccard(len + right, shared))
            .collect()
    }

    /// Prepare `left` for scores with a few others.
    pub(super) fn counts(&self, left: usize) -> Counts<'_> {
        let left = self.classes[left];
        let mut counts = SPARE.with(|spare| spare.borrow_mut().pop().unwrap_or_default());
        if counts.present.len() < self.postings.len() {
            counts.present.resize(self.postings.len(), 0);
            counts.more.resize(self.postings.len(), 0);
        }
        for &feature in self.features.of(left) {
            counts.present[feature as usize] = 1;
        }
        for &(feature, count) in self.repeats.of(left) {
            counts.more[feature as usize] = count;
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
    static SPARE: RefCell<Vec<Table>> = const { RefCell::new(Vec::new()) };
}

/// By feature.
#[derive(Default)]
struct Table {
    /// One for each feature of the left input. Bytes, as most lookups end here.
    present: Vec<u8>,
    /// How often the left input has the feature after the first time.
    more: Vec<u32>,
}

/// How often the left input has each feature.
pub(super) struct Counts<'a> {
    all: &'a Multisets,
    left: usize,
    counts: Table,
}

impl Counts<'_> {
    /// The same value as [`crate::align::multiset_jaccard`] of the two inputs.
    pub(super) fn jaccard(&self, right: usize) -> f64 {
        let right = self.all.classes[right];
        let features = self.all.features.of(right).iter();
        let first: u32 = features
            .map(|&feature| u32::from(self.counts.present[feature as usize]))
            .sum();
        let repeats = self.all.repeats.of(right).iter();
        let more: u32 = repeats
            .map(|&(feature, count)| self.counts.more[feature as usize].min(count))
            .sum();
        self.all.jaccard(self.left, right, first + more)
    }
}

impl Drop for Counts<'_> {
    fn drop(&mut self) {
        let mut counts = std::mem::take(&mut self.counts);
        for &feature in self.all.features.of(self.left) {
            counts.present[feature as usize] = 0;
        }
        for &(feature, _) in self.all.repeats.of(self.left) {
            counts.more[feature as usize] = 0;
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
