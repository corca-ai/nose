//! MinHash signatures over a unit's distinct structural features, for cheap
//! near-linear candidate generation via LSH (see [`crate::lsh`]).

use rustc_hash::FxHashMap;

const MIX: u64 = 0x9E37_79B9_7F4A_7C15;

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(MIX);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// `k` independent permutation seeds.
pub(crate) fn seeds(k: usize) -> Vec<u64> {
    (0..k)
        .map(|i| splitmix64(i as u64 ^ 0xD1B5_4A32_D192_ED03))
        .collect()
}

/// MinHash signature of a *distinct* feature set: `sig[i] = min_f h_i(f)`.
pub(crate) fn sign(distinct: &[u64], seeds: &[u64]) -> Vec<u64> {
    let mut sig = Vec::with_capacity(seeds.len());
    for &seed in seeds {
        // Keep one minimum in a register and write it once. The feature-major form
        // revisited and conditionally wrote the whole signature for every feature.
        let mut minimum = u64::MAX;
        for &feature in distinct {
            minimum = minimum.min(splitmix64(feature ^ seed));
        }
        sig.push(minimum);
    }
    sig
}

/// The hashes of the features that many sets have, so that a signature only compares them.
pub(crate) struct CommonFeatures {
    rows: FxHashMap<u64, usize>,
    hashes: Vec<u64>,
}

impl CommonFeatures {
    /// A row pays off when it is used a few times.
    const USES: u32 = 4;
    /// This bounds the table to a few megabytes.
    const ROWS: usize = 4096;

    /// `sets` are sorted.
    pub(crate) fn of(sets: &[&[u64]], seeds: &[u64]) -> Self {
        let mut uses: FxHashMap<u64, u32> = FxHashMap::default();
        for set in sets {
            for same in set.chunk_by(|a, b| a == b) {
                *uses.entry(same[0]).or_default() += 1;
            }
        }
        let common = uses.into_iter().filter(|&(_, uses)| uses >= Self::USES);
        let mut common = common.collect::<Vec<_>>();
        common.sort_unstable_by_key(|&(feature, uses)| (std::cmp::Reverse(uses), feature));
        common.truncate(Self::ROWS);
        let hashes = common.iter().flat_map(|&(feature, _)| {
            let hashes = seeds.iter();
            hashes.map(move |&seed| splitmix64(feature ^ seed))
        });
        let hashes = hashes.collect();
        let rows = common.iter().enumerate();
        Self {
            rows: rows.map(|(row, &(feature, _))| (feature, row)).collect(),
            hashes,
        }
    }

    /// The same as [`sign`] of the distinct features of `set`, which is sorted.
    pub(crate) fn sign(&self, set: &[u64], seeds: &[u64]) -> Vec<u64> {
        let mut rows = Vec::with_capacity(set.len());
        let mut rare = Vec::new();
        for same in set.chunk_by(|a, b| a == b) {
            match self.rows.get(&same[0]) {
                Some(&row) => rows.push(row),
                None => rare.push(same[0]),
            }
        }
        let mut signature = sign(&rare, seeds);
        for row in rows {
            let hashes = &self.hashes[row * seeds.len()..][..seeds.len()];
            for (minimum, &hash) in signature.iter_mut().zip(hashes) {
                *minimum = (*minimum).min(hash);
            }
        }
        signature
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feature_major_sign(distinct: &[u64], seeds: &[u64]) -> Vec<u64> {
        let mut signature = vec![u64::MAX; seeds.len()];
        for &feature in distinct {
            for (index, &seed) in seeds.iter().enumerate() {
                signature[index] = signature[index].min(splitmix64(feature ^ seed));
            }
        }
        signature
    }

    #[test]
    fn signatures_with_common_features_are_the_same() {
        let sets = (0..60u64).map(|i| {
            let set = (0..i % 23).map(|j| (i * j) % 40 / 3 * (1 + i % 5));
            let mut set = set.collect::<Vec<_>>();
            set.sort_unstable();
            set
        });
        let sets = sets.collect::<Vec<_>>();
        let sets = sets.iter().map(Vec::as_slice).collect::<Vec<_>>();
        for seeds in [seeds(0), seeds(1), seeds(128)] {
            let common = CommonFeatures::of(&sets, &seeds);
            assert!(!common.rows.is_empty());
            for set in &sets {
                let mut distinct = set.to_vec();
                distinct.dedup();
                assert_eq!(common.sign(set, &seeds), sign(&distinct, &seeds));
            }
        }
    }

    #[test]
    fn seed_major_sign_preserves_feature_major_signature() {
        let feature_sets: &[&[u64]] = &[
            &[],
            &[0],
            &[1, 2, 3, u64::MAX],
            &[0x0123_4567_89ab_cdef, 0xfedc_ba98_7654_3210],
        ];
        for &features in feature_sets {
            for seed_count in [0, 1, 2, 64, 128] {
                let permutation_seeds = seeds(seed_count);
                assert_eq!(
                    sign(features, &permutation_seeds),
                    feature_major_sign(features, &permutation_seeds)
                );
            }
        }
    }
}
