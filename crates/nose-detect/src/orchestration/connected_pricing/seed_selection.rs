//! Streaming form of the product's existing global and per-file top-k policies.
use super::ScoredCandidate;
use rustc_hash::FxHashMap;
use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

pub(in crate::orchestration) const MIN_PRODUCT_SEED_NODES: usize = 18;
const GENERAL: usize = 2_048;
const NESTED: usize = 512;
const NESTED_PER_FILE: usize = 64;
const SCORED_PER_FILE: usize = 8;

pub(in crate::orchestration) fn path_classes(paths: &[&str]) -> Vec<usize> {
    let mut ids = FxHashMap::default();
    paths
        .iter()
        .map(|path| {
            let next = ids.len();
            *ids.entry(path).or_insert(next)
        })
        .collect()
}

#[derive(Clone, Copy)]
struct Ranked<T> {
    score: f64,
    ordinal: (usize, usize),
    payload: T,
}
impl<T> PartialEq for Ranked<T> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}
impl<T> Eq for Ranked<T> {}
impl<T> PartialOrd for Ranked<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl<T> Ord for Ranked<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        // The largest entry is the worst retained one, ready for replacement.
        other
            .score
            .total_cmp(&self.score)
            .then_with(|| self.ordinal.cmp(&other.ordinal))
    }
}

struct Top<T> {
    cap: usize,
    entries: BinaryHeap<Ranked<T>>,
}
impl<T> Top<T> {
    fn new(cap: usize) -> Self {
        Self {
            cap,
            entries: BinaryHeap::new(),
        }
    }
    fn may_retain(&self, score: f64, ordinal: (usize, usize)) -> bool {
        self.entries.len() < self.cap
            || self.entries.peek().is_some_and(|worst| {
                score.total_cmp(&worst.score).is_gt()
                    || (score.total_cmp(&worst.score).is_eq() && ordinal < worst.ordinal)
            })
    }
    /// No score below is retained.
    fn floor(&self) -> f64 {
        match self.entries.peek() {
            Some(worst) if self.entries.len() >= self.cap => worst.score,
            _ if self.cap == 0 => f64::INFINITY,
            _ => f64::NEG_INFINITY,
        }
    }
    fn push(&mut self, entry: Ranked<T>) {
        if self.entries.len() < self.cap {
            self.entries.push(entry);
        } else if self.entries.peek().is_some_and(|worst| entry < *worst) {
            *self.entries.peek_mut().unwrap() = entry;
        }
    }
}

/// Scores that the final selection does not go below, whichever part of the pairs shows it: when a
/// part has enough pairs of at least some score, a pair with a lower one is not among the best.
pub(in crate::orchestration) struct SharedFloors {
    /// The bits of scores. These are not negative, so their bits have the same order.
    general: AtomicU64,
    /// By file, for pairs with another file.
    cross: Vec<AtomicU64>,
}

impl SharedFloors {
    pub(in crate::orchestration) fn new(paths: &[usize]) -> Self {
        let count = paths.iter().max().map_or(0, |id| id + 1);
        Self {
            general: AtomicU64::new(0),
            cross: (0..count).map(|_| AtomicU64::new(0)).collect(),
        }
    }

    fn get(floor: &AtomicU64) -> f64 {
        f64::from_bits(floor.load(Relaxed))
    }

    fn raise(floor: &AtomicU64, score: f64) {
        if score > Self::get(floor) {
            floor.fetch_max(score.to_bits(), Relaxed);
        }
    }
}

/// What [`SeedSelection::may_select`] asks of the pairs of one row with others.
pub(in crate::orchestration) struct Floors<'s, 'a, T> {
    seeds: &'s SeedSelection<'a, T>,
    left: &'s [usize],
    /// For a pair in any two files.
    any: f64,
}

impl<T: Copy> Floors<'_, '_, T> {
    /// `may_select` is false for every score below this one.
    pub(in crate::orchestration) fn with(&self, ordinal: (usize, usize), right: &[usize]) -> f64 {
        let seeds = self.seeds;
        right.iter().fold(self.any, |floor, &path| {
            let floor = floor.min(SharedFloors::get(&seeds.shared.cross[path]));
            let is_shared = match self.left {
                &[left] => left == path,
                left => left.binary_search(&path).is_ok(),
            };
            if !is_shared {
                return floor;
            }
            if seeds.nested.may_retain(0.0, ordinal)
                || seeds.nested_by_file[path].may_retain(0.0, ordinal)
            {
                return f64::NEG_INFINITY;
            }
            floor.min(seeds.same[path].floor())
        })
    }
}

pub(in crate::orchestration) struct SeedSelection<'a, T> {
    paths: &'a [usize],
    weights: &'a [usize],
    threshold: f64,
    shared: &'a SharedFloors,
    general: Top<T>,
    nested: Top<T>,
    same: Vec<Top<T>>,
    cross: Vec<Top<T>>,
    nested_by_file: Vec<Top<T>>,
}

impl<'a, T: Copy> SeedSelection<'a, T> {
    pub(in crate::orchestration) fn new(
        paths: &'a [usize],
        weights: &'a [usize],
        threshold: f64,
        shared: &'a SharedFloors,
    ) -> Self {
        let count = shared.cross.len();
        let per_file = |cap| (0..count).map(|_| Top::new(cap)).collect();
        Self {
            paths,
            weights,
            threshold,
            shared,
            general: Top::new(GENERAL),
            nested: Top::new(NESTED),
            same: per_file(SCORED_PER_FILE),
            cross: per_file(SCORED_PER_FILE),
            nested_by_file: per_file(NESTED_PER_FILE),
        }
    }

    pub(in crate::orchestration) fn floors<'s>(&'s self, left: &'s [usize]) -> Floors<'s, 'a, T> {
        let shared = self.shared;
        let cross = left.iter().map(|&path| &shared.cross[path]);
        Floors {
            seeds: self,
            left,
            any: cross.fold(SharedFloors::get(&shared.general), |floor, cross| {
                floor.min(SharedFloors::get(cross))
            }),
        }
    }

    /// Conservative bound for a row pair with one score and sorted file classes.
    /// Its ordinal is a lower bound for every source pair in the row product.
    /// A nested location can occur only in a file shared by both rows.
    pub(in crate::orchestration) fn may_select(
        &self,
        score: f64,
        ordinal: (usize, usize),
        left: &[usize],
        right: &[usize],
    ) -> bool {
        if self.general.may_retain(score, ordinal) {
            return true;
        }
        for &path in left {
            if right.binary_search(&path).is_ok()
                && (self.same[path].may_retain(score, ordinal)
                    || self.nested.may_retain(0.0, ordinal)
                    || self.nested_by_file[path].may_retain(0.0, ordinal))
            {
                return true;
            }
            if (right.len() > 1 || right[0] != path) && self.cross[path].may_retain(score, ordinal)
            {
                return true;
            }
        }
        right.iter().any(|&path| {
            (left.len() > 1 || left[0] != path) && self.cross[path].may_retain(score, ordinal)
        })
    }

    pub(in crate::orchestration) fn push(
        &mut self,
        candidate: ScoredCandidate,
        ordinal: (usize, usize),
        payload: T,
    ) {
        if self.weights[candidate.left].min(self.weights[candidate.right]) < MIN_PRODUCT_SEED_NODES
        {
            return;
        }
        let left = self.paths[candidate.left];
        let right = self.paths[candidate.right];
        if let Some(score) = candidate
            .ordinary_score
            .filter(|&score| score < self.threshold)
        {
            let entry = Ranked {
                score,
                ordinal,
                payload,
            };
            self.general.push(entry);
            SharedFloors::raise(&self.shared.general, self.general.floor());
            if left == right {
                self.same[left].push(entry);
            } else {
                for path in [left, right] {
                    self.cross[path].push(entry);
                    SharedFloors::raise(&self.shared.cross[path], self.cross[path].floor());
                }
            }
        } else if candidate.ordinary_score.is_none() {
            let entry = Ranked {
                score: 0.0,
                ordinal,
                payload,
            };
            self.nested.push(entry);
            self.nested_by_file[left].push(entry);
        }
    }

    pub(in crate::orchestration) fn finish(self) -> Vec<T> {
        let mut selected = self.general.entries.into_vec();
        selected.extend(self.nested.entries);
        for top in self
            .same
            .into_iter()
            .chain(self.cross)
            .chain(self.nested_by_file)
        {
            selected.extend(top.entries);
        }
        selected.sort_unstable_by_key(|entry| entry.ordinal);
        selected.dedup_by_key(|entry| entry.ordinal);
        selected.into_iter().map(|entry| entry.payload).collect()
    }
}

#[cfg(test)]
mod tests;
