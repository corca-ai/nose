//! Where each k-gram occurred so far.
use nose_il::Lang;
use rustc_hash::FxHashMap;

/// How many places of one k-gram a later place is compared with. With only the first, a copy is
/// missed when an unrelated place happens to start like it.
const MAX_PLACES: usize = 8;

/// `(stream, position)`.
type Place = (usize, usize);

/// Keying on language makes the contiguous channel **same-language by construction** — literal
/// copy-paste (Type-1/2) doesn't cross languages, so a cross-language "duplicated run" here is a
/// false merge (unrelated code sharing a normalized-IL token run). Cross-language equivalence is
/// Type-4 and is recovered by the value-graph channel instead. Per-language keying also stops an
/// unrelated collision in one language from masking a real same-language match in another.
type Key = (u64, Lang);

#[derive(Default)]
pub(super) struct Occurrences {
    first: FxHashMap<Key, Place>,
    /// Most k-grams occur once, so the later places have a map of their own.
    more: FxHashMap<Key, Vec<Place>>,
}

impl Occurrences {
    pub(super) fn of(&self, key: Key) -> impl Iterator<Item = Place> + '_ {
        let first = self.first.get(&key).copied();
        let more = first.and_then(|_| self.more.get(&key));
        first.into_iter().chain(more.into_iter().flatten().copied())
    }

    pub(super) fn add(&mut self, key: Key, place: Place) {
        let mut known = true;
        self.first.entry(key).or_insert_with(|| {
            known = false;
            place
        });
        if known {
            let more = self.more.entry(key).or_default();
            if more.len() + 1 < MAX_PLACES {
                more.push(place);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::contiguous::{detect, tests::mk};
    use std::ops::Range;

    /// Places of each family, as `(file, first line, last line)`.
    fn families(files: &[(&str, Vec<u64>)]) -> Vec<Vec<(String, u32, u32)>> {
        let streams = files.iter().map(|(path, tags)| mk(path, tags.clone()));
        let groups = detect(&streams.collect::<Vec<_>>(), 20, 5, false).0;
        let places = groups.iter().map(|group| {
            let places = group.members.iter();
            let mut places = places
                .map(|at| (at.file.clone(), at.start_line, at.end_line))
                .collect::<Vec<_>>();
            places.sort();
            places
        });
        places.collect()
    }

    fn joined(parts: &[Range<u64>]) -> Vec<u64> {
        parts.iter().cloned().flatten().collect()
    }

    #[test]
    fn an_unrelated_place_that_starts_alike_does_not_mask_a_copy() {
        let found = families(&[
            ("a.py", joined(&[0..12, 500..530])),
            ("b.py", joined(&[0..12, 100..112])),
            ("c.py", joined(&[0..12, 100..112])),
        ]);
        let whole = |file: &str| (file.to_string(), 1, 24);
        assert_eq!(found, [[whole("b.py"), whole("c.py")]]);
    }

    #[test]
    fn a_copy_that_goes_on_is_reported_in_full() {
        let found = families(&[
            ("a.py", joined(&[0..30, 500..530])),
            ("b.py", (0..60).collect()),
            ("c.py", (0..60).collect()),
        ]);
        let place = |file: &str, end| (file.to_string(), 1, end);
        assert!(found.contains(&vec![place("b.py", 60), place("c.py", 60)]));
        let short = ["a.py", "b.py", "c.py"].map(|file| place(file, 30));
        assert!(found.contains(&short.to_vec()));
    }

    #[test]
    fn repeated_code_does_not_overlap_its_own_copy() {
        let found = families(&[("a.py", joined(&[0..24, 0..24, 0..24, 900..910]))]);
        let place = |start, end| ("a.py".to_string(), start, end);
        assert_eq!(found, [[place(1, 24), place(25, 48), place(49, 72)]]);
    }
}
