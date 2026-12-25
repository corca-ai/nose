//! Exact union of overlapping row neighborhoods, with bitsets for dense buckets.
struct Bucket {
    /// Rows in order.
    members: Vec<usize>,
    /// The ones with more than one member. Only those can end after a row that they start before.
    several: Vec<usize>,
    bits: Option<Vec<u64>>,
}

pub(super) struct Neighborhoods {
    buckets: Vec<Bucket>,
    /// A bit for each row with more than one member.
    several: Vec<u64>,
    last_members: Vec<usize>,
}

pub(super) struct Scratch {
    seen: Vec<usize>,
    bits: Vec<u64>,
}

impl Scratch {
    pub(super) fn new(rows: usize) -> Self {
        Self {
            seen: vec![usize::MAX; rows],
            bits: vec![0; rows.div_ceil(64)],
        }
    }
}

impl Neighborhoods {
    /// The first and the last member of each row, in the order of the first ones.
    pub(super) fn new(ends: &[(usize, usize)], buckets: Vec<Vec<usize>>) -> Self {
        debug_assert!(ends.is_sorted_by_key(|(first, _)| first));
        let words = ends.len().div_ceil(64);
        let has_several = |&row: &usize| ends[row].0 < ends[row].1;
        let mut several = vec![0; words];
        for row in (0..ends.len()).filter(has_several) {
            several[row / 64] |= 1 << (row % 64);
        }
        let buckets = buckets
            .into_iter()
            .map(|members| {
                let bits = (members.len() > words * 4).then(|| {
                    let mut bits = vec![0; words];
                    for &right in &members {
                        bits[right / 64] |= 1 << (right % 64);
                    }
                    bits
                });
                Bucket {
                    several: members.iter().copied().filter(has_several).collect(),
                    members,
                    bits,
                }
            })
            .collect();
        Self {
            buckets,
            several,
            last_members: ends.iter().map(|&(_, last)| last).collect(),
        }
    }

    /// The rows with a member after `left`, the first member of `row`. That is a visit tag too.
    pub(super) fn collect(
        &self,
        row: usize,
        left: usize,
        memberships: &[usize],
        scratch: &mut Scratch,
        out: &mut Vec<usize>,
    ) {
        out.clear();
        if !memberships
            .iter()
            .any(|&id| self.buckets[id].bits.is_some())
        {
            for &id in memberships {
                let Bucket {
                    members, several, ..
                } = &self.buckets[id];
                let ends_after = |right: &&usize| left < self.last_members[**right];
                let before = several.iter().take_while(|&&right| right <= row);
                let after = &members[members.partition_point(|&right| right <= row)..];
                for &right in before.filter(ends_after).chain(after) {
                    if scratch.seen[right] != left {
                        scratch.seen[right] = left;
                        out.push(right);
                    }
                }
            }
            return;
        }
        scratch.bits.fill(0);
        for &id in memberships {
            let bucket = &self.buckets[id];
            if let Some(bits) = &bucket.bits {
                for (target, source) in scratch.bits.iter_mut().zip(bits) {
                    *target |= source;
                }
            } else {
                for &right in &bucket.members {
                    scratch.bits[right / 64] |= 1 << (right % 64);
                }
            }
        }
        let own = row / 64;
        for (word, (&bits, &several)) in (0..=own).zip(scratch.bits.iter().zip(&self.several)) {
            let after = if word < own { 0 } else { !0 << (row % 64) << 1 };
            let mut bits = bits & (several | after);
            while bits != 0 {
                let right = word * 64 + bits.trailing_zeros() as usize;
                bits &= bits - 1;
                if left < self.last_members[right] {
                    out.push(right);
                }
            }
        }
        for (word, &bits) in scratch.bits.iter().enumerate().skip(own + 1) {
            let mut bits = bits;
            while bits != 0 {
                out.push(word * 64 + bits.trailing_zeros() as usize);
                bits &= bits - 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn dense_sparse_and_mixed_unions_match_every_source_admitted_neighbor() {
        for size in [0, 1, 63, 64, 65, 257] {
            let ends = (0..size).map(|i| (i * 3, i * 3 + [0, 0, 100, 0, 7][i % 5]));
            let ends = ends.collect::<Vec<_>>();
            let buckets = vec![
                (0..size).collect::<Vec<_>>(),
                (0..size).step_by(2).collect(),
                (0..size).step_by(3).collect(),
                (0..size).take(2).collect(),
            ];
            let index = Neighborhoods::new(&ends, buckets.clone());
            for memberships in [vec![], vec![0], vec![1, 2], vec![0, 1, 2, 3], vec![3]] {
                let mut scratch = Scratch::new(size);
                let mut actual = Vec::new();
                for (row, &(left, _)) in ends.iter().enumerate() {
                    let expected = memberships
                        .iter()
                        .flat_map(|&id| buckets[id].iter().copied())
                        .filter(|&right| left < ends[right].1)
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect::<Vec<_>>();
                    index.collect(row, left, &memberships, &mut scratch, &mut actual);
                    actual.sort_unstable();
                    assert_eq!(
                        actual, expected,
                        "size={size}, left={left}, memberships={memberships:?}"
                    );
                }
            }
        }
    }
}
