//! Stage 1 — candidate generation.
//!
//! Incremental, cacheable, sub-quadratic candidate generation over the char-n-gram substrate:
//!   * **MinHash + LSH banding** — order-invariant resemblance candidates (robust to block
//!     reorder; the survey's reorder fault line).
//!   * **Winnowing (MOSS)** — positional local fingerprints in an inverted index; gives the
//!     small-in-large / shared-span candidates and a recall guarantee for spans ≥ w+k−1.
//!   * **Containment** — asymmetric overlap for "a small section pasted into a large document".
//!
//! Deterministic by construction: fixed hash (FNV-1a), fixed permutation seeds, sorted/dedup'd
//! sets, and candidate pairs accumulated into an ordered set.

use crate::norm;
use crate::unit::Unit;
use rustc_hash::{FxHashMap, FxHashSet};

pub const NUM_PERM: usize = 128;
const LSH_ROWS: usize = 4; // bands = NUM_PERM/ROWS = 32; S-curve threshold ~0.42 (recall-favoring)
const MERSENNE: u128 = (1 << 61) - 1;
pub const WINNOW_K: usize = 5;
pub const WINNOW_W: usize = 4;

/// Deterministic 64-bit FNV-1a over a string's bytes.
pub fn fnv1a(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn fnv1a_chars(chars: &[char]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mut buf = [0u8; 4];
    for c in chars {
        for b in c.encode_utf8(&mut buf).as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    }
    h
}

fn winnow_gram_hashes(norm: &str) -> Vec<u64> {
    let chars: Vec<char> = norm.chars().collect();
    if chars.len() < WINNOW_K {
        return if chars.is_empty() {
            Vec::new()
        } else {
            vec![fnv1a_chars(&chars)]
        };
    }
    chars.windows(WINNOW_K).map(fnv1a_chars).collect()
}

/// Deterministic LCG (no global RNG state) used to derive MinHash permutation coefficients.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0
    }
}

fn minhash_coeffs() -> Vec<(u128, u128)> {
    let mut rng = Lcg(0x00C0_FFEE);
    (0..NUM_PERM)
        .map(|_| {
            let a = (rng.next() as u128 % (MERSENNE - 1)) + 1;
            let b = rng.next() as u128 % MERSENNE;
            (a, b)
        })
        .collect()
}

thread_local! {
    static COEFFS: Vec<(u128, u128)> = minhash_coeffs();
}

/// Per-unit Stage-1 fingerprints.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Fingerprint {
    /// Sorted, de-duplicated char-gram shingle hashes (for exact Jaccard / containment).
    pub shingles: Vec<u64>,
    /// MinHash signature (length NUM_PERM); unbiased Jaccard estimator + LSH key source.
    pub minhash: Vec<u64>,
    /// Winnowing fingerprint set (sorted, de-duplicated); positional local match candidates.
    pub winnow: Vec<u64>,
}

impl Fingerprint {
    pub fn of(unit: &Unit) -> Fingerprint {
        let chars: Vec<char> = unit.norm.chars().collect();
        let mut shingles: Vec<u64> = norm::gram_slices(&chars).map(fnv1a_chars).collect();
        shingles.sort_unstable();
        shingles.dedup();
        let minhash = minhash_sig(&shingles);
        let winnow = winnow(&unit.norm);
        Fingerprint {
            shingles,
            minhash,
            winnow,
        }
    }
}

/// `x % MERSENNE` for `x` below `2^122`, without a 128-bit division: `2^61` leaves 1, so the
/// bits above 61 count as they are.
fn mod_mersenne(x: u128) -> u64 {
    let sum = (x & MERSENNE) as u64 + (x >> 61) as u64;
    let modulus = MERSENNE as u64;
    if sum >= modulus {
        sum - modulus
    } else {
        sum
    }
}

fn minhash_sig(shingles: &[u64]) -> Vec<u64> {
    if shingles.is_empty() {
        return vec![0; NUM_PERM];
    }
    COEFFS.with(|coeffs| {
        coeffs
            .iter()
            .map(|&(a, b)| {
                shingles
                    .iter()
                    .map(|&h| {
                        let h32 = (h & 0xffff_ffff) as u128;
                        mod_mersenne(a * h32 + b)
                    })
                    .min()
                    .unwrap_or(0)
            })
            .collect()
    })
}

/// Winnowing (Schleimer/Wilkerson/Aiken): rightmost minimum in each window of `WINNOW_W`
/// consecutive char-`WINNOW_K`-gram hashes.
fn winnow(norm: &str) -> Vec<u64> {
    let grams = winnow_gram_hashes(norm);
    if grams.is_empty() {
        return Vec::new();
    }
    let mut fps = Vec::new();
    if grams.len() < WINNOW_W {
        if let Some(&m) = grams.iter().min() {
            fps.push(m);
        }
        return fps;
    }
    let mut last_pos: isize = -1;
    for i in 0..=grams.len() - WINNOW_W {
        let window = &grams[i..i + WINNOW_W];
        let m = *window.iter().min().unwrap();
        // rightmost occurrence of the minimum in this window
        let j = i + window.iter().rposition(|&x| x == m).unwrap();
        if j as isize != last_pos {
            fps.push(grams[j]);
            last_pos = j as isize;
        }
    }
    fps.sort_unstable();
    fps.dedup();
    fps
}

/// Jaccard of two sorted, de-duplicated u64 sets.
pub fn jaccard(a: &[u64], b: &[u64]) -> f64 {
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    let inter = intersection_len(a, b);
    let union = a.len() + b.len() - inter;
    if union == 0 {
        0.0
    } else {
        inter as f64 / union as f64
    }
}

/// Containment of the smaller set in the larger: |a∩b| / min(|a|,|b|).
pub fn containment(a: &[u64], b: &[u64]) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    intersection_len(a, b) as f64 / a.len().min(b.len()) as f64
}

/// Number of shared char-gram shingles between two sorted, de-duplicated sets — an absolute
/// measure of how much content two units actually share (used as a match-substance floor).
pub fn shared_grams(a: &[u64], b: &[u64]) -> usize {
    intersection_len(a, b)
}

fn intersection_len(a: &[u64], b: &[u64]) -> usize {
    let (mut i, mut j, mut c) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                c += 1;
                i += 1;
                j += 1;
            }
        }
    }
    c
}

/// MinHash estimate of Jaccard: fraction of agreeing signature positions.
pub fn minhash_est(a: &[u64], b: &[u64]) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let eq = a.iter().zip(b).filter(|(x, y)| x == y).count();
    eq as f64 / a.len() as f64
}

/// Generate candidate pairs sub-quadratically: union of MinHash-LSH buckets (resemblance) and
/// the winnowing inverted index (shared-span / small-in-large). Returns ordered unique pairs.
///
/// A bucket with many members does not pair them all, but `spanning_pairs` still connects
/// them: a passage must not disappear from the report because more copies of it exist.
pub fn candidate_pairs(fps: &[Fingerprint]) -> Vec<(usize, usize)> {
    let mut pairs: FxHashSet<(usize, usize)> = FxHashSet::default();
    let bands = NUM_PERM / LSH_ROWS;

    // Stop-bucket guard: ubiquitous boilerplate bands/fingerprints otherwise flood
    // candidate generation with near-zero-similarity pairs on doc-heavy repos.
    let stop_df = (fps.len() / 25).max(8);

    // MinHash-LSH: bucket by (band index, hash of the band's rows).
    let mut buckets: FxHashMap<(usize, u64), Vec<usize>> = FxHashMap::default();
    for (idx, fp) in fps.iter().enumerate() {
        if fp.shingles.is_empty() {
            continue;
        }
        for band in 0..bands {
            let mut h: u64 = 0xcbf29ce484222325 ^ (band as u64).wrapping_mul(0x100000001b3);
            for r in 0..LSH_ROWS {
                h ^= fp.minhash[band * LSH_ROWS + r];
                h = h.wrapping_mul(0x100000001b3);
            }
            buckets.entry((band, h)).or_default().push(idx);
        }
    }
    for members in buckets.values() {
        if members.len() > stop_df {
            pairs.extend(spanning_pairs(members, fps));
        } else {
            pairs.extend(all_pairs(members));
        }
    }

    // Winnowing inverted index: any two units sharing a fingerprint are span candidates.
    // Stop-shingle guard: fingerprints whose document frequency exceeds a small fraction of
    // the corpus are ubiquitous boilerplate grams that otherwise flood candidates with
    // near-zero-similarity pairs (the survey's boilerplate failure mode).
    let mut winv: FxHashMap<u64, Vec<usize>> = FxHashMap::default();
    for (idx, fp) in fps.iter().enumerate() {
        for &w in &fp.winnow {
            winv.entry(w).or_default().push(idx);
        }
    }
    // Require ≥WINNOW_MIN_SHARED shared fingerprints for a winnow candidate: a single shared
    // 5-gram is weak evidence and floods candidates with near-zero-similarity pairs; a real
    // partial/contained overlap shares many fingerprints.
    const WINNOW_MIN_SHARED: u32 = 3;
    // Ubiquitous fingerprints say little one by one, so they count only where they make up this
    // share of the smaller unit, which any accepted relation far exceeds.
    const WINNOW_COMMON_SHARE: usize = 4;
    let mut shared: FxHashMap<(usize, usize), (u32, u32)> = FxHashMap::default();
    for members in winv.values() {
        if members.len() > stop_df {
            for pair in spanning_pairs(members, fps) {
                shared.entry(pair).or_default().1 += 1;
            }
        } else {
            for pair in all_pairs(members) {
                shared.entry(pair).or_default().0 += 1;
            }
        }
    }
    for ((a, b), (rare, common)) in shared {
        let smaller = fps[a].winnow.len().min(fps[b].winnow.len());
        let is_large_share =
            common > 0 && (rare + common) as usize * WINNOW_COMMON_SHARE >= smaller;
        if rare >= WINNOW_MIN_SHARED || is_large_share {
            pairs.insert((a, b));
        }
    }

    let mut pairs: Vec<_> = pairs.into_iter().collect();
    pairs.sort_unstable();
    pairs
}

fn all_pairs(members: &[usize]) -> impl Iterator<Item = (usize, usize)> + '_ {
    members
        .iter()
        .enumerate()
        .flat_map(|(at, &a)| members[at + 1..].iter().map(move |&b| order(a, b)))
}

/// A number of pairs linear in the members that still connects them all: each with its
/// neighbor, and each with the smallest, which is the one that the others may contain.
fn spanning_pairs<'a>(
    members: &'a [usize],
    fps: &[Fingerprint],
) -> impl Iterator<Item = (usize, usize)> + 'a {
    let smallest = members.iter().min_by_key(|&&m| (fps[m].winnow.len(), m));
    let star = smallest.into_iter().flat_map(move |&center| {
        let others = members.iter().filter(move |&&m| m != center);
        others.map(move |&m| order(center, m))
    });
    let chain = members.windows(2).map(|pair| order(pair[0], pair[1]));
    // A pair that is in both would count twice.
    let is_in_star = move |&(a, b): &(usize, usize)| smallest.is_some_and(|&m| m == a || m == b);
    star.chain(chain.filter(move |pair| !is_in_star(pair)))
}

fn order(a: usize, b: usize) -> (usize, usize) {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unit::split_units;

    fn fp(text: &str) -> Fingerprint {
        let u = split_units("t.md", text);
        Fingerprint::of(&u[0])
    }

    #[test]
    fn the_folded_remainder_is_the_divided_one() {
        let m = MERSENNE;
        let largest = (m - 1) * u128::from(u32::MAX) + m - 1;
        for x in [0, 1, m - 1, m, m + 1, 2 * m - 1, 2 * m, 2 * m + 1, largest] {
            assert_eq!(u128::from(mod_mersenne(x)), x % m, "{x}");
        }
        for (a, b) in minhash_coeffs() {
            for h in [0, 1, 0x8000_0000, u32::MAX] {
                let x = a * u128::from(h) + b;
                assert_eq!(u128::from(mod_mersenne(x)), x % m, "{x}");
            }
        }
    }

    #[test]
    fn minhash_tracks_true_jaccard() {
        let a = fp("the quick brown fox jumps over the lazy dog in the morning light");
        let b = fp("the quick brown fox leaps over a lazy dog in the evening light");
        let exact = jaccard(&a.shingles, &b.shingles);
        let est = minhash_est(&a.minhash, &b.minhash);
        assert!((exact - est).abs() < 0.12, "exact={exact} est={est}");
    }

    #[test]
    fn identical_text_is_candidate_and_full_jaccard() {
        let t = "the quick brown fox jumps over the lazy dog in the morning";
        let fps = vec![fp(t), fp(t)];
        assert_eq!(jaccard(&fps[0].shingles, &fps[1].shingles), 1.0);
        let cands = candidate_pairs(&fps);
        assert!(cands.contains(&(0, 1)));
    }

    #[test]
    fn containment_catches_small_in_large() {
        let small = fp("error handling requires careful resource cleanup on every path");
        let large = fp(
            "this document is very long and discusses many topics at length. \
             error handling requires careful resource cleanup on every path. \
             it then continues for a while with much additional unrelated material.",
        );
        let c = containment(&small.shingles, &large.shingles);
        let j = jaccard(&small.shingles, &large.shingles);
        assert!(c > 0.8, "containment={c}");
        assert!(c > j, "containment {c} should exceed jaccard {j}");
    }

    #[test]
    fn unrelated_text_not_full_jaccard() {
        let a = fp("the quick brown fox jumps over the lazy dog");
        let b = fp("database indexes accelerate lookups across large tables");
        assert!(jaccard(&a.shingles, &b.shingles) < 0.2);
    }

    #[test]
    fn deterministic_minhash() {
        let a = fp("deterministic fingerprints must be byte identical across runs always");
        let b = fp("deterministic fingerprints must be byte identical across runs always");
        assert_eq!(a.minhash, b.minhash);
        assert_eq!(a.winnow, b.winnow);
    }

    #[test]
    fn hashed_ngrams_match_string_ngrams() {
        let u = split_units("t.md", "# Title\n\nhéllo wiki world")[0].clone();
        let mut expected: Vec<u64> = u.shingles().iter().map(|g| fnv1a(g)).collect();
        expected.sort_unstable();
        expected.dedup();
        assert_eq!(Fingerprint::of(&u).shingles, expected);
    }
}
