//! Stage 2 acceptance: which candidate pairs become edges between units.

use crate::detect::{time_stage, Options};
use crate::fingerprint::{CandidateIndex, Fingerprint};
use crate::unit::Unit;
use crate::verify::{CorpusModel, PairBound, CONTAINMENT_RESCUE};
use crate::witness::witness;
use rayon::prelude::*;

/// Stage-2 acceptance for one candidate pair: returns the relation score if the pair clears the
/// threshold, the match-substance floor, and (for size-disparate containment matches) the
/// contiguous-witness gate — `None` otherwise. Shared by `detect` and the synthetic recall
/// benchmark so they can never drift apart.
pub(crate) fn accept_pair(
    units: &[Unit],
    fps: &[Fingerprint],
    model: &CorpusModel,
    i: usize,
    j: usize,
    opts: &Options,
) -> Option<f64> {
    let stats = model.pair_stats_at(fps, i, j);
    let cos = stats.cosine;
    let cont = stats.containment;
    // TF-IDF is the primary relation score; containment rescues small-in-large.
    let rel = if cont >= CONTAINMENT_RESCUE && cont > cos {
        cont
    } else {
        cos
    };
    if rel < opts.threshold || stats.shared < opts.min_shared_grams {
        return None;
    }
    // Genuine SMALL-IN-LARGE (a real size disparity) only: a small unit's grams are "contained"
    // in a large one even by mere common-morpheme coincidence between unrelated docs. Require a
    // real CONTIGUOUS shared block (line witness) before trusting it. Same-size high-overlap pairs
    // are left to the score above, so reworded near-dups are unaffected.
    let (la, lb) = (fps[i].shingles.len(), fps[j].shingles.len());
    let small_in_large = la.min(lb) * 2 < la.max(lb) && cont >= CONTAINMENT_RESCUE && cont > cos;
    if small_in_large {
        let has_block = witness(&units[i], &units[j])
            .is_some_and(|w| w.matched_lines >= opts.min_containment_witness);
        if !has_block {
            return None;
        }
    }
    Some(rel)
}

/// Stage 1 → Stage 2: every candidate pair that `accept_pair` accepts, in pair order.
///
/// Each unit's candidates are scored as they are found, so only accepted pairs are stored.
pub(crate) fn accepted_pairs(
    units: &[Unit],
    fps: &[Fingerprint],
    model: &CorpusModel,
    opts: &Options,
) -> Vec<(usize, usize, f64)> {
    let (index, bound) = time_stage("md_index", || {
        rayon::join(|| CandidateIndex::new(fps), || PairBound::new(fps, model))
    });
    // Frequency caps bound fuzzy search cost; they must not suppress exact
    // content. A star preserves every copy with only n-1 additional edges.
    let mut copies = vec![Vec::new(); units.len()];
    let mut first = rustc_hash::FxHashMap::default();
    for (index, unit) in units.iter().enumerate() {
        let representative = *first.entry(unit.norm.as_str()).or_insert(index);
        if representative != index {
            copies[representative].push(index);
        }
    }
    time_stage("md_accept", || {
        copies
            .par_iter()
            .enumerate()
            .map_init(
                || (vec![0; units.len()], vec![(0.0, 0); units.len()]),
                |(counts, sums), (i, copies)| {
                    let mut partners = index.partners(i, counts);
                    partners.extend(copies);
                    partners.sort_unstable();
                    partners.dedup();
                    bound.retain(fps, i, &mut partners, opts.threshold, sums);
                    partners
                        .into_iter()
                        .filter_map(|j| {
                            accept_pair(units, fps, model, i, j, opts).map(|rel| (i, j, rel))
                        })
                        .collect::<Vec<_>>()
                },
            )
            .collect::<Vec<_>>()
            .concat()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unit;

    /// The pair rule stated directly: a shared LSH band, or three shared winnowing fingerprints,
    /// where neither is held by more than `stop_df` units.
    fn candidates_by_definition(fps: &[Fingerprint]) -> Vec<(usize, usize)> {
        let stop_df = (fps.len() / 25).max(8);
        let shares_band = |a: &Fingerprint, b: &Fingerprint| {
            let bands = a.minhash.chunks(4).zip(b.minhash.chunks(4)).enumerate();
            bands.filter(|(_, (x, y))| x == y).any(|(band, (x, _))| {
                let holders = fps.iter().filter(|f| &f.minhash[band * 4..][..4] == x);
                holders.count() <= stop_df
            })
        };
        let mut df = std::collections::HashMap::new();
        for w in fps.iter().flat_map(|f| &f.winnow) {
            *df.entry(w).or_insert(0) += 1;
        }
        let shares_span = |a: &Fingerprint, b: &Fingerprint| {
            let shared = a.winnow.iter().filter(|w| df[w] <= stop_df);
            shared.filter(|w| b.winnow.contains(w)).count() >= 3
        };
        let pairs = (0..fps.len()).flat_map(|i| (i + 1..fps.len()).map(move |j| (i, j)));
        pairs
            .filter(|&(i, j)| shares_band(&fps[i], &fps[j]) || shares_span(&fps[i], &fps[j]))
            .collect()
    }

    #[test]
    fn row_search_matches_the_pair_rule_on_generated_documents() {
        let mut state = 7u64;
        let mut next = |n: usize| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            (state >> 33) as usize % n
        };
        // Skewed word frequencies give the corpus both rare and common grams.
        let mut words = |n: usize| -> String {
            (0..n)
                .map(|_| {
                    let id = next(45) * next(45) * 7919 + 26;
                    let letter =
                        |shift: u32| char::from(b'a' + (id / 26usize.pow(shift) % 26) as u8);
                    (0..5).map(letter).chain([' ']).collect::<String>()
                })
                .collect()
        };
        let boilerplate = words(30);
        // Per group: a block, a reworded copy, small-in-large copies, shared boilerplate, noise.
        let units: Vec<Unit> = (0..60)
            .flat_map(|group| {
                let block = words(24);
                [
                    format!("{block}\n{}", words(group % 30)),
                    format!("{}\n{block}\n{}", words(group), words(40)),
                    format!("{block}\n{boilerplate}"),
                    format!("{boilerplate}\n{}", words(group)),
                    words(40),
                ]
            })
            .map(|text| unit::split_units("t.md", &text).swap_remove(0))
            .collect();
        let fps: Vec<Fingerprint> = units.iter().map(Fingerprint::of).collect();
        let model = CorpusModel::fit(&fps);

        let mut expected = candidates_by_definition(&fps);
        assert_eq!(crate::candidate_pairs(&fps), expected);

        for (i, unit) in units.iter().enumerate() {
            let first = units.iter().position(|u| u.norm == unit.norm).unwrap();
            if first != i {
                expected.push((first, i));
            }
        }
        expected.sort_unstable();
        expected.dedup();
        for threshold in [0.3, 0.5, 0.7, 0.9] {
            let opts = Options {
                threshold,
                ..Options::default()
            };
            let accepted: Vec<_> = expected
                .iter()
                .filter_map(|&(i, j)| {
                    accept_pair(&units, &fps, &model, i, j, &opts).map(|rel| (i, j, rel))
                })
                .collect();
            assert!(!accepted.is_empty() && accepted.len() < expected.len());
            assert_eq!(accepted_pairs(&units, &fps, &model, &opts), accepted);
        }
    }
}
