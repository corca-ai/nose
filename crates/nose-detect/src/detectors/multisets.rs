//! Weighted Jaccard of one feature multiset with many others.
//!
//! A few features are in most multisets and most features are in a few. So the common ones are
//! bits, which two multisets compare a word at a time, and for a rare one the list of the
//! multisets that have it is short.
use rustc_hash::FxHashMap;
use std::cell::RefCell;

const COMMON: u32 = 512;
type Bits = [u64; COMMON as usize / 64];

/// Sums over bytes can take fewer instructions, but only while the compiler sees through them; this
/// one compiles well wherever it is inlined.
#[inline]
fn count_shared(a: &Bits, b: &Bits) -> u32 {
    a.iter().zip(b).map(|(a, b)| (a & b).count_ones()).sum()
}

/// Roughly the instructions for a number that is noted and cleared again, for a feature that is
/// looked up, for [`count_shared`], for the rest of a score, and for a score in a table of them.
const NOTE: usize = 6;
const LOOKUP: usize = 3;
const COUNT: usize = 30;
const SCORE: usize = 35;
const TABLED: usize = 8;

/// The size of a multiset, and a bit for each of its features. Several features have the same bit,
/// but the most common ones have one of their own.
#[derive(Clone, Copy)]
pub(super) struct Sketch {
    features: u64,
    pub len: u32,
}

impl Sketch {
    /// Not below [`Row::jaccard`] of the two multisets, for a fraction of its cost.
    #[inline]
    pub(super) fn highest(self, other: Self) -> f64 {
        let only = |a: Self, b: Self| (a.features & !b.features).count_ones();
        let shared = (self.len - only(self, other)).min(other.len - only(other, self));
        ratio(shared, self.len + other.len)
    }
}

/// The share of `shared` in what two multisets of `total` features hold together.
#[inline]
fn ratio(shared: u32, total: u32) -> f64 {
    let union = total - shared;
    if union == 0 {
        1.0
    } else {
        f64::from(shared) / f64::from(union)
    }
}

pub(super) struct Multisets {
    /// The distinct multiset of each input.
    pub classes: Vec<usize>,
    lens: Vec<u32>,
    /// By class: which of the common features it has.
    common: Vec<Bits>,
    /// By class: the other features. Features are numbered from zero over all inputs, the most
    /// common first.
    rare: Lists<u32>,
    /// By class: the features that occur more than once, and how often after the first time.
    repeats: Lists<(u32, u32)>,
    /// By feature: the classes that have it, or for the first few those that lack it.
    members: Lists<u32>,
    /// How many of the first features more than half of the classes have.
    usual: u32,
    /// By feature: the classes that repeat it, and how often after the first time.
    repeated: Lists<(u32, u32)>,
}

/// Lists by number, all in one allocation.
struct Lists<T> {
    starts: Vec<usize>,
    items: Vec<T>,
}

impl<T: Copy + Default> Lists<T> {
    fn new() -> Self {
        Self {
            starts: vec![0],
            items: Vec::new(),
        }
    }

    fn end_list(&mut self) {
        self.starts.push(self.items.len());
    }

    fn of(&self, number: usize) -> &[T] {
        &self.items[self.starts[number]..self.starts[number + 1]]
    }

    fn mean_len(&self) -> usize {
        self.items.len().div_ceil((self.starts.len() - 1).max(1))
    }

    /// Lists of `items`, each of which goes to the list whose number stands before it.
    fn sorted_into(lists: usize, items: impl Iterator<Item = (u32, T)> + Clone) -> Self {
        let mut starts = vec![0; lists + 1];
        for (list, _) in items.clone() {
            starts[list as usize + 1] += 1;
        }
        for list in 0..lists {
            starts[list + 1] += starts[list];
        }
        let mut next = starts.clone();
        let mut sorted = vec![T::default(); starts[lists]];
        for (list, item) in items {
            sorted[next[list as usize]] = item;
            next[list as usize] += 1;
        }
        Self {
            starts,
            items: sorted,
        }
    }
}

/// The numbers of the bits that are set, in order.
fn common_features(bits: &Bits) -> impl Iterator<Item = u32> + Clone {
    (0u32..).step_by(64).zip(*bits).flat_map(|(first, word)| {
        let is_left = |&word: &u64| word != 0;
        let rest = Some(word).filter(is_left);
        let rest = std::iter::successors(rest, move |word| Some(word & (word - 1)).filter(is_left));
        rest.map(move |word| first + word.trailing_zeros())
    })
}

impl Multisets {
    /// Inputs are sorted, with duplicates kept as multiplicity.
    pub(super) fn new<'a>(inputs: impl Iterator<Item = &'a [u64]>) -> Self {
        let mut ids = FxHashMap::default();
        let mut distinct = Vec::new();
        let classes = inputs.map(|input| {
            let next = distinct.len();
            let id = *ids.entry(input).or_insert(next);
            if id == next {
                distinct.push(input);
            }
            id
        });
        let classes = classes.collect();

        // Number the features as they come, with how many multisets have each.
        let mut numbers = FxHashMap::default();
        let mut uses: Vec<u32> = Vec::new();
        let mut runs: Lists<(u32, u32)> = Lists::new();
        for input in &distinct {
            for run in input.chunk_by(|a, b| a == b) {
                let next = uses.len();
                let feature = *numbers.entry(run[0]).or_insert(next);
                if feature == next {
                    uses.push(0);
                }
                uses[feature] += 1;
                runs.items.push((feature as u32, run.len() as u32 - 1));
            }
            runs.end_list();
        }
        let mut by_use = (0..uses.len()).collect::<Vec<_>>();
        by_use.sort_by_key(|&feature| std::cmp::Reverse(uses[feature]));
        let mut renumbered = vec![0; uses.len()];
        for (number, &feature) in by_use.iter().enumerate() {
            renumbered[feature] = number as u32;
        }

        let mut common = vec![Bits::default(); distinct.len()];
        let (mut rare, mut repeats) = (Lists::new(), Lists::new());
        for (class, common) in common.iter_mut().enumerate() {
            for &(feature, more) in runs.of(class) {
                let feature = renumbered[feature as usize];
                if feature < COMMON {
                    common[feature as usize / 64] |= 1 << (feature % 64);
                } else {
                    rare.items.push(feature);
                }
                if more > 0 {
                    repeats.items.push((feature, more));
                }
            }
            rare.end_list();
            repeats.end_list();
        }
        let is_usual = |&&feature: &&usize| uses[feature] as usize > distinct.len() / 2;
        let usual = by_use
            .iter()
            .take_while(is_usual)
            .count()
            .min(COMMON as usize) as u32;
        let mut usual_bits = Bits::default();
        for feature in 0..usual {
            usual_bits[feature as usize / 64] |= 1 << (feature % 64);
        }
        let by_class = 0..distinct.len();
        let members = by_class.clone().flat_map(|class| {
            // Those that nearly all have are noted by who lacks them.
            let mut noted = common[class];
            for (word, usual) in noted.iter_mut().zip(usual_bits) {
                *word ^= usual;
            }
            let features = common_features(&noted).chain(rare.of(class).iter().copied());
            features.map(move |feature| (feature, class as u32))
        });
        let members = Lists::sorted_into(uses.len(), members);
        let repeated = by_class.flat_map(|class| {
            let features = repeats.of(class).iter();
            features.map(move |&(feature, more)| (feature, (class as u32, more)))
        });
        Self {
            classes,
            lens: distinct.iter().map(|input| input.len() as u32).collect(),
            common,
            members,
            usual,
            repeated: Lists::sorted_into(uses.len(), repeated),
            rare,
            repeats,
        }
    }

    pub(super) fn sketch(&self, input: usize) -> Sketch {
        let class = self.classes[input];
        let common = self.common[class].iter().fold(0, |all, word| all | word);
        let rare = self.rare.of(class).iter();
        Sketch {
            features: rare.fold(common, |all, feature| all | 1 << (feature % 64)),
            len: self.lens[class],
        }
    }

    /// Prepare `left` for the scores with `others` other inputs.
    pub(super) fn row(&self, left: usize, others: usize) -> Row<'_> {
        let left = self.classes[left];
        // Either note at each multiset what it shares with `left`, or look up the features of
        // each other input. When all is noted, one simple loop gives the scores of all multisets.
        let noted = |features: &mut dyn Iterator<Item = u32>| -> usize {
            features
                .map(|it| self.members.of(it as usize).len() * NOTE)
                .sum()
        };
        let common = noted(&mut common_features(&self.common[left]));
        let rare = noted(&mut self.rare.of(left).iter().copied());
        let repeats = self.repeats.of(left).iter();
        let repeats = repeats.map(|&(it, _)| self.repeated.of(it as usize).len() * NOTE);
        let repeats = repeats.sum::<usize>();
        let rare_lookups = others * self.rare.mean_len() * LOOKUP;
        let repeat_lookups = others * self.repeats.mean_len() * LOOKUP;
        let one_by_one = common.min(others * COUNT)
            + rare.min(rare_lookups)
            + repeats.min(repeat_lookups)
            + others * SCORE;
        let by_class = common + rare + repeats + self.lens.len() * TABLED < one_by_one;
        let note_common = by_class || common <= others * COUNT;
        let note_rare = by_class || rare <= rare_lookups;
        let note_repeats = by_class || repeats <= repeat_lookups;

        let mut table = SPARE.with(|spare| spare.borrow_mut().pop().unwrap_or_default());
        table.fit(self);
        if note_common {
            for feature in common_features(&self.common[left]) {
                let one = if feature < self.usual { u32::MAX } else { 1 };
                for &class in self.members.of(feature as usize) {
                    let shared = &mut table.shared[class as usize];
                    *shared = shared.wrapping_add(one);
                }
            }
        }
        if note_rare {
            for &feature in self.rare.of(left) {
                for &class in self.members.of(feature as usize) {
                    {
                        let shared = &mut table.shared[class as usize];
                        *shared = shared.wrapping_add(1);
                    }
                }
            }
        } else {
            for &feature in self.rare.of(left) {
                table.present[feature as usize] = 1;
            }
        }
        for &(feature, count) in self.repeats.of(left) {
            if note_repeats {
                for &(class, more) in self.repeated.of(feature as usize) {
                    {
                        let shared = &mut table.shared[class as usize];
                        *shared = shared.wrapping_add(more.min(count));
                    }
                }
            } else {
                table.more[feature as usize] = count;
            }
        }
        let usual = common_features(&self.common[left]).take_while(|&it| it < self.usual);
        let usual = usual.count();
        let rare = if note_rare {
            0
        } else {
            self.rare.of(left).len() as u32
        };
        let more = self.repeats.of(left).iter().map(|&(_, more)| more);
        let more = if note_repeats { 0 } else { more.sum() };
        let mut row = Row {
            all: self,
            left,
            len: self.lens[left],
            common: self.common[left],
            left_to_look_up: rare + more,
            note_common,
            all_have: if note_common { usual as u32 } else { 0 },
            note_rare,
            note_repeats,
            table,
            scores: Vec::new(),
        };
        if by_class {
            let len = self.lens[left];
            let shared = row.table.shared.iter().zip(&self.lens);
            row.scores = shared
                .map(|(&shared, &right)| ratio(shared.wrapping_add(row.all_have), len + right))
                .collect();
        }
        row
    }
}

thread_local! {
    /// Tables of zeros. A row clears only what it wrote, which is much cheaper than a new table.
    static SPARE: RefCell<Vec<Table>> = const { RefCell::new(Vec::new()) };
}

#[derive(Default)]
struct Table {
    /// By class: how much the left input shares with it, as far as noted.
    shared: Vec<u32>,
    /// By feature: one for each rare feature of the left input.
    present: Vec<u8>,
    /// By feature: how often the left input has it after the first time.
    more: Vec<u32>,
}

impl Table {
    fn fit(&mut self, all: &Multisets) {
        let features = all.members.starts.len() - 1;
        if self.shared.len() < all.lens.len() {
            self.shared.resize(all.lens.len(), 0);
        }
        if self.present.len() < features {
            self.present.resize(features, 0);
            self.more.resize(features, 0);
        }
    }
}

/// What one input shares with the others.
pub(super) struct Row<'a> {
    all: &'a Multisets,
    left: usize,
    len: u32,
    common: Bits,
    /// How many features `left` has that are not in `shared` and not common.
    left_to_look_up: u32,
    /// Whether `shared` counts the common features, the rare ones and the repeats.
    note_common: bool,
    /// To add to each number in `shared`.
    all_have: u32,
    note_rare: bool,
    note_repeats: bool,
    table: Table,
    /// By class, if there are any.
    scores: Vec<f64>,
}

impl Row<'_> {
    /// The same value as [`crate::align::multiset_jaccard`] of the two inputs.
    #[inline]
    pub(super) fn jaccard(&self, right: usize) -> f64 {
        self.jaccard_above(right, f64::NEG_INFINITY).unwrap_or(0.0)
    }

    /// [`Self::jaccard`], unless it is below `floor`.
    #[inline]
    pub(super) fn jaccard_above(&self, right: usize, floor: f64) -> Option<f64> {
        let class = self.all.classes[right];
        let score = match self.scores.get(class) {
            Some(&score) => score,
            None => self.score(class, floor)?,
        };
        (score >= floor).then_some(score)
    }

    #[inline]
    fn score(&self, right: usize, floor: f64) -> Option<f64> {
        let total = self.len + self.all.lens[right];
        let mut shared = self.table.shared[right].wrapping_add(self.all_have);
        if !self.note_common {
            shared += count_shared(&self.common, &self.all.common[right]);
        }
        // Most pairs share few of the features that take a look at each.
        let most = (shared + self.left_to_look_up).min(self.len.min(self.all.lens[right]));
        if ratio(most, total) < floor {
            return None;
        }
        if !self.note_rare {
            let rare = self.all.rare.of(right).iter();
            let present = rare.map(|&it| u32::from(self.table.present[it as usize]));
            shared += present.sum::<u32>();
        }
        if !self.note_repeats {
            let repeats = self.all.repeats.of(right).iter();
            let more = repeats.map(|&(it, count)| self.table.more[it as usize].min(count));
            shared += more.sum::<u32>();
        }
        Some(ratio(shared, total))
    }
}

impl Drop for Row<'_> {
    fn drop(&mut self) {
        let (all, mut table) = (self.all, std::mem::take(&mut self.table));
        if self.note_common {
            for feature in common_features(&all.common[self.left]) {
                for &class in all.members.of(feature as usize) {
                    table.shared[class as usize] = 0;
                }
            }
        }
        for &feature in all.rare.of(self.left) {
            if self.note_rare {
                for &class in all.members.of(feature as usize) {
                    table.shared[class as usize] = 0;
                }
            } else {
                table.present[feature as usize] = 0;
            }
        }
        for &(feature, _) in all.repeats.of(self.left) {
            if self.note_repeats {
                for &(class, _) in all.repeated.of(feature as usize) {
                    table.shared[class as usize] = 0;
                }
            } else {
                table.more[feature as usize] = 0;
            }
        }
        SPARE.with(|spare| spare.borrow_mut().push(table));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexed_multisets_preserve_multiplicity_and_empty_identity() {
        let mut data = vec![
            vec![],
            vec![1],
            vec![1, 1, 2],
            vec![1, 2, 2, 2],
            vec![7, 8],
            vec![1, 1, 2],
            (0..1400).collect(),
            (0..2800).step_by(2).map(|it| it / 4 * 4).collect(),
            (600..1900).chain([1900, 1900]).collect(),
        ];
        // Repeats of rare features as well.
        data.extend((0..40).map(|i| {
            let mut features = (0..60)
                .map(|j| (i * j * 37 + j * j) % 1700)
                .collect::<Vec<u64>>();
            features.sort_unstable();
            features
        }));
        let index = Multisets::new(data.iter().map(Vec::as_slice));
        let (mut noted, mut looked_up) = (0, 0);
        for (left, a) in data.iter().enumerate() {
            for others in [0, 3, 40, 200, 1_000_000] {
                let row = index.row(left, others);
                noted += usize::from(row.note_common && row.note_rare && row.note_repeats);
                looked_up += usize::from(!row.note_common && !row.note_rare && !row.note_repeats);
                for (right, b) in data.iter().enumerate() {
                    let direct = crate::align::multiset_jaccard(a, b).to_bits();
                    assert_eq!(row.jaccard(right).to_bits(), direct);
                }
            }
        }
        assert!(noted > 20 && looked_up > 20, "{noted} {looked_up}");
    }
}
