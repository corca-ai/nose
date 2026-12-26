//! Inverted index that is read one unit at a time.
//!
//! A row reader adds evidence into a reused dense array, so its memory is linear in the number
//! of units. Materializing every co-occurring pair is quadratic on documentation-heavy corpora.

pub(crate) struct Postings<W> {
    /// Units that hold each key, ascending, with the evidence one shared key adds to a pair.
    lists: Vec<(Vec<u32>, W)>,
    /// Per unit: indices into `lists`.
    of_unit: Vec<Vec<u32>>,
}

impl<W: Copy> Postings<W> {
    pub(crate) fn new(units: usize) -> Self {
        Postings {
            lists: Vec::new(),
            of_unit: vec![Vec::new(); units],
        }
    }

    /// Add one key's `members` (ascending unit indices).
    pub(crate) fn add(&mut self, members: Vec<u32>, weight: W) {
        let id = self.lists.len() as u32;
        for &m in &members {
            self.of_unit[m as usize].push(id);
        }
        self.lists.push((members, weight));
    }

    /// Visit `(j, weight)` for every key unit `i` shares with a later unit `j`.
    pub(crate) fn for_each_later(&self, i: usize, mut visit: impl FnMut(usize, W)) {
        for &id in &self.of_unit[i] {
            let (members, weight) = &self.lists[id as usize];
            for &j in members.iter().rev().take_while(|&&j| j as usize > i) {
                visit(j as usize, *weight);
            }
        }
    }
}
