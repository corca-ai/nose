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

use crate::postings::Postings;
use crate::unit::Unit;
use rustc_hash::FxHashMap;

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

fn char_ngram_hashes(norm: &str, n: usize) -> Vec<u64> {
    let chars: Vec<char> = norm.chars().collect();
    if chars.len() < n {
        return if chars.is_empty() {
            Vec::new()
        } else {
            vec![fnv1a_chars(&chars)]
        };
    }
    (0..=chars.len() - n)
        .map(|i| fnv1a_chars(&chars[i..i + n]))
        .collect()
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
        let mut shingles: Vec<u64> = char_ngram_hashes(&unit.norm, unit.gram);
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

/// `x % MERSENNE` without a 128-bit division: 2^61 is 1 modulo 2^61 - 1, so the high bits fold
/// onto the low ones. One fold is enough for `x < 2^122`; a MinHash input is below 2^94.
fn mod_mersenne(x: u128) -> u64 {
    let folded = ((x & MERSENNE) + (x >> 61)) as u64;
    let modulus = MERSENNE as u64;
    if folded >= modulus {
        folded - modulus
    } else {
        folded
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
    let grams = char_ngram_hashes(norm, WINNOW_K);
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

/// Shared winnowing fingerprints a pair needs. A single shared 5-gram is weak evidence; a real
/// partial/contained overlap shares many fingerprints.
const WINNOW_MIN_SHARED: u32 = 3;

/// Candidate generation: the union of MinHash-LSH bands (resemblance) and shared winnowing
/// fingerprints (shared-span / small-in-large), counted one unit at a time.
pub(crate) struct CandidateIndex(Postings<u32>);

impl CandidateIndex {
    pub(crate) fn new(fps: &[Fingerprint]) -> Self {
        let mut buckets: FxHashMap<(usize, u64), Vec<u32>> = FxHashMap::default();
        let mut winv: FxHashMap<u64, Vec<u32>> = FxHashMap::default();
        for (idx, fp) in (0u32..).zip(fps) {
            for &w in &fp.winnow {
                winv.entry(w).or_default().push(idx);
            }
            if fp.shingles.is_empty() {
                continue;
            }
            for (band, rows) in fp.minhash.chunks_exact(LSH_ROWS).enumerate() {
                let mut h: u64 = 0xcbf29ce484222325 ^ (band as u64).wrapping_mul(0x100000001b3);
                for r in rows {
                    h ^= r;
                    h = h.wrapping_mul(0x100000001b3);
                }
                buckets.entry((band, h)).or_default().push(idx);
            }
        }

        // Stop-bucket guard: ubiquitous boilerplate bands/fingerprints otherwise flood
        // candidate generation with near-zero-similarity pairs on doc-heavy repos.
        let stop_df = (fps.len() / 25).max(8);
        let mut postings = Postings::new(fps.len());
        // One shared band is enough on its own, so it carries the whole winnowing minimum.
        let bands = buckets.into_values().map(|m| (m, WINNOW_MIN_SHARED));
        for (members, evidence) in bands.chain(winv.into_values().map(|m| (m, 1))) {
            if (2..=stop_df).contains(&members.len()) {
                postings.add(members, evidence);
            }
        }
        CandidateIndex(postings)
    }

    /// Candidate partners `j > i` of unit `i`, ascending. `counts` is scratch space: one zero per
    /// unit, zeroed again on return.
    pub(crate) fn partners(&self, i: usize, counts: &mut [u32]) -> Vec<usize> {
        let mut touched = Vec::new();
        self.0.for_each_later(i, |j, evidence| {
            if counts[j] == 0 {
                touched.push(j);
            }
            counts[j] += evidence;
        });
        touched.retain(|&j| std::mem::take(&mut counts[j]) >= WINNOW_MIN_SHARED);
        touched.sort_unstable();
        touched
    }
}

/// Generate candidate pairs: union of MinHash-LSH buckets and the winnowing inverted index.
/// Returns ordered unique pairs.
pub fn candidate_pairs(fps: &[Fingerprint]) -> Vec<(usize, usize)> {
    let index = CandidateIndex::new(fps);
    let mut counts = vec![0; fps.len()];
    (0..fps.len())
        .flat_map(|i| {
            let partners = index.partners(i, &mut counts);
            partners.into_iter().map(move |j| (i, j))
        })
        .collect()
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
    fn mersenne_fold_equals_division() {
        let max_input = (MERSENNE - 1) * u128::from(u32::MAX) + MERSENNE - 1;
        for multiple in [0, 1, 2, u128::from(u32::MAX)] {
            for offset in 0..3 {
                let x = multiple * MERSENNE + offset;
                for x in [x, x.saturating_sub(2), max_input - x.min(max_input)] {
                    assert_eq!(u128::from(mod_mersenne(x)), x % MERSENNE, "x={x}");
                }
            }
        }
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
