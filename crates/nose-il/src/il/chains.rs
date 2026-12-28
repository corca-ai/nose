//! The places of a list by a key that several of them can share, without a list for each key.
use rustc_hash::FxHashMap;
use std::hash::Hash;

/// Places are added in order, from zero.
#[derive(Debug)]
pub(super) struct Chains<K> {
    /// The first and the last place of each key; `next` links those between.
    ends: FxHashMap<K, (u32, u32)>,
    /// For each place the next one of the same key, or [`NONE`].
    next: Vec<u32>,
}

const NONE: u32 = u32::MAX;

impl<K> Default for Chains<K> {
    fn default() -> Self {
        Self {
            ends: FxHashMap::default(),
            next: Vec::new(),
        }
    }
}

impl<K: Eq + Hash> Chains<K> {
    pub(super) fn reserve(&mut self, more: usize) {
        self.ends.reserve(more);
        self.next.reserve(more);
    }

    /// Add the next place.
    pub(super) fn push(&mut self, key: K) {
        let at = self.next.len() as u32;
        self.next.push(NONE);
        let next = &mut self.next;
        let ends = self.ends.entry(key).and_modify(|(_, last)| {
            next[*last as usize] = at;
            *last = at;
        });
        ends.or_insert((at, at));
    }

    /// The places of `key`, in order.
    pub(super) fn of(&self, key: &K) -> impl Iterator<Item = u32> + '_ {
        let first = self.ends.get(key).map(|ends| ends.0);
        std::iter::successors(first, |&at| {
            Some(self.next[at as usize]).filter(|&next| next != NONE)
        })
    }
}
