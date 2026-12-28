//! Stage 2 — verification / ranking + commonness evidence.
//!
//! The top discriminator from the survey is IDF-weighted cosine: IDF down-weights the ubiquitous
//! grams that topically-related (sibling) sections share, which is **similarity-measurement
//! correctness**, not a worthiness judgment. We also expose **commonness** (how ubiquitous the
//! shared content is) as an orthogonal evidence field the user can filter on — we never silently
//! suppress real duplicates (boilerplate copies are true duplicates, surfaced with high
//! commonness). See epic #435 design-principle alignment.

use crate::fingerprint::Fingerprint;
use rustc_hash::FxHashMap;
use std::cell::RefCell;

pub(crate) struct PairStats {
    pub(crate) cosine: f64,
    pub(crate) containment: f64,
    pub(crate) shared: usize,
}

/// Corpus document-frequency model over the char-gram shingle space.
pub struct CorpusModel {
    n: usize,
    /// Grams, numbered from zero.
    ids: FxHashMap<u64, u32>,
    /// By gram number.
    idf: Vec<f64>,
    df: Vec<u32>,
    units: Vec<UnitGrams>,
}

struct UnitGrams {
    /// Gram numbers in the order of the shingles.
    grams: Vec<u32>,
    norm: f64,
}

impl CorpusModel {
    /// Fit DF/IDF over all unit fingerprints (shingles are per-unit de-duplicated sets, so this
    /// is document-frequency). IDF uses the standard smoothed form.
    pub fn fit(fps: &[Fingerprint]) -> CorpusModel {
        let n = fps.len();
        let mut ids: FxHashMap<u64, u32> = FxHashMap::default();
        let mut df: Vec<u32> = Vec::new();
        let grams = fps
            .iter()
            .map(|fp| {
                let number = |&gram: &u64| {
                    let id = *ids.entry(gram).or_insert_with(|| {
                        df.push(0);
                        df.len() as u32 - 1
                    });
                    df[id as usize] += 1;
                    id
                };
                fp.shingles.iter().map(number).collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        let nf = n as f64;
        let idf: Vec<f64> = df
            .iter()
            .map(|&d| {
                let d = f64::from(d);
                ((nf - d + 0.5) / (d + 0.5) + 1.0).ln()
            })
            .collect();
        let units = grams
            .into_iter()
            .map(|grams| {
                let squares = grams.iter().map(|&gram| idf[gram as usize].powi(2));
                let norm = squares.sum::<f64>().sqrt();
                UnitGrams { grams, norm }
            })
            .collect();
        CorpusModel {
            n,
            ids,
            idf,
            df,
            units,
        }
    }

    fn idf(&self, g: u64) -> f64 {
        match self.ids.get(&g) {
            Some(&id) => self.idf[id as usize],
            None => ((self.n as f64) + 1.0).ln(),
        }
    }

    /// IDF-weighted cosine over the two shingle sets (binary tf). The survey's top relation
    /// discriminator and best topical-false-positive resistance.
    pub fn tfidf_cosine(&self, a: &Fingerprint, b: &Fingerprint) -> f64 {
        if a.shingles.is_empty() || b.shingles.is_empty() {
            return 0.0;
        }
        let (na, nb) = (self.norm(&a.shingles), self.norm(&b.shingles));
        if na == 0.0 || nb == 0.0 {
            return 0.0;
        }
        self.dot_slow(a, b) / (na * nb)
    }

    /// IDF-weighted cosine for two units of this model.
    pub fn tfidf_cosine_at(&self, i: usize, j: usize) -> f64 {
        self.row(i).stats(j).cosine
    }

    /// Prepare one unit of this model for comparison with many others. Large documentation
    /// repositories have many pairs for each unit, and a table is faster than merging two
    /// sorted lists for each pair.
    pub(crate) fn row(&self, left: usize) -> Row<'_> {
        let mut weights = SPARE.with(|spare| spare.borrow_mut().pop().unwrap_or_default());
        if weights.len() < self.idf.len() {
            weights.resize(self.idf.len(), 0.0);
        }
        for &gram in &self.units[left].grams {
            weights[gram as usize] = self.idf[gram as usize];
        }
        Row {
            model: self,
            left,
            weights,
        }
    }

    fn norm(&self, s: &[u64]) -> f64 {
        s.iter().map(|&g| self.idf(g).powi(2)).sum::<f64>().sqrt()
    }

    fn dot_slow(&self, a: &Fingerprint, b: &Fingerprint) -> f64 {
        let mut dot = 0.0;
        let (mut i, mut j) = (0, 0);
        while i < a.shingles.len() && j < b.shingles.len() {
            match a.shingles[i].cmp(&b.shingles[j]) {
                std::cmp::Ordering::Less => i += 1,
                std::cmp::Ordering::Greater => j += 1,
                std::cmp::Ordering::Equal => {
                    dot += self.idf(a.shingles[i]).powi(2);
                    i += 1;
                    j += 1;
                }
            }
        }
        dot
    }

    /// Commonness of the content shared by `a` and `b`: mean document-frequency fraction of the
    /// shared grams, in 0..=1. High ⇒ the overlap is ubiquitous boilerplate (license/CoC/badges);
    /// low ⇒ distinctive shared content. Orthogonal evidence, NOT a suppression decision.
    pub fn commonness(&self, a: &Fingerprint, b: &Fingerprint) -> f64 {
        if self.n == 0 {
            return 0.0;
        }
        let (mut i, mut j) = (0, 0);
        let (mut sum, mut cnt) = (0.0_f64, 0usize);
        while i < a.shingles.len() && j < b.shingles.len() {
            match a.shingles[i].cmp(&b.shingles[j]) {
                std::cmp::Ordering::Less => i += 1,
                std::cmp::Ordering::Greater => j += 1,
                std::cmp::Ordering::Equal => {
                    let id = self.ids.get(&a.shingles[i]);
                    let d = f64::from(id.map_or(1, |&id| self.df[id as usize]));
                    sum += d / self.n as f64;
                    cnt += 1;
                    i += 1;
                    j += 1;
                }
            }
        }
        if cnt == 0 {
            0.0
        } else {
            sum / cnt as f64
        }
    }
}

thread_local! {
    /// Tables of zeros. A row writes only the grams of its unit and clears those again.
    static SPARE: RefCell<Vec<Vec<f64>>> = const { RefCell::new(Vec::new()) };
}

/// One unit of a [`CorpusModel`], prepared for comparison with others.
pub(crate) struct Row<'a> {
    model: &'a CorpusModel,
    left: usize,
    /// The weight of each gram of the unit, and zero for the others.
    weights: Vec<f64>,
}

impl Row<'_> {
    pub(crate) fn stats(&self, right: usize) -> PairStats {
        let (a, b) = (&self.model.units[self.left], &self.model.units[right]);
        let (mut dot, mut shared) = (0.0, 0);
        for &gram in &b.grams {
            // The weight of a gram is positive, so zero means that the left unit lacks it.
            let weight = self.weights[gram as usize];
            dot += weight * weight;
            shared += usize::from(weight != 0.0);
        }
        let cosine = if a.norm == 0.0 || b.norm == 0.0 {
            0.0
        } else {
            dot / (a.norm * b.norm)
        };
        let smaller = a.grams.len().min(b.grams.len());
        PairStats {
            cosine,
            containment: if smaller == 0 {
                0.0
            } else {
                shared as f64 / smaller as f64
            },
            shared,
        }
    }
}

impl Drop for Row<'_> {
    fn drop(&mut self) {
        let mut weights = std::mem::take(&mut self.weights);
        for &gram in &self.model.units[self.left].grams {
            weights[gram as usize] = 0.0;
        }
        SPARE.with(|spare| spare.borrow_mut().push(weights));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unit::split_units;

    fn fps(texts: &[&str]) -> Vec<Fingerprint> {
        texts
            .iter()
            .map(|t| Fingerprint::of(&split_units("t.md", t)[0]))
            .collect()
    }

    #[test]
    fn tfidf_high_for_near_dup_low_for_unrelated() {
        let f = fps(&[
            "the quick brown fox jumps over the lazy dog in the morning light today",
            "the quick brown fox leaps over a lazy dog in the morning light today",
            "database indexes accelerate lookups across very large partitioned tables",
        ]);
        let m = CorpusModel::fit(&f);
        let near = m.tfidf_cosine(&f[0], &f[1]);
        let far = m.tfidf_cosine(&f[0], &f[2]);
        assert!((near - m.tfidf_cosine_at(0, 1)).abs() < 1e-12);
        assert!((far - m.tfidf_cosine_at(0, 2)).abs() < 1e-12);
        // The property that matters is discrimination; absolute value is noisy on a 3-doc corpus.
        assert!(near > 0.4, "near={near}");
        assert!(far < near * 0.5, "far={far} near={near}");
    }

    #[test]
    fn commonness_higher_for_ubiquitous_overlap() {
        // "installation" boilerplate repeated across many docs vs a distinctive pair.
        let boiler = "installation run the standard install command then verify the version";
        let mut texts: Vec<String> = (0..8).map(|_| boiler.to_string()).collect();
        texts.push("a highly distinctive sentence about quantum entanglement experiments".into());
        texts.push("a highly distinctive sentence about quantum entanglement experiments".into());
        let refs: Vec<&str> = texts.iter().map(|s| s.as_str()).collect();
        let f = fps(&refs);
        let m = CorpusModel::fit(&f);
        let common = m.commonness(&f[0], &f[1]); // boilerplate pair
        let distinct = m.commonness(&f[8], &f[9]); // distinctive pair
        assert!(common > distinct, "common={common} distinct={distinct}");
    }
}
