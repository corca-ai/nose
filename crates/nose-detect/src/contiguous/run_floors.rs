//! Shortest acceptable run from each position, so hopeless extensions are never walked.
use super::Stream;
use std::collections::VecDeque;

/// Growing a run only adds tokens, operations and lines. A run from `i` therefore meets
/// every floor exactly when it reaches `min_end[i]`. Positions past the vector's end
/// cannot meet the floors at all.
pub(super) struct RunFloors {
    min_end: Vec<usize>,
}

impl RunFloors {
    pub(super) fn new(stream: &Stream, min_tokens: usize, min_lines: u32) -> Self {
        let tokens = stream.tags.len();
        let mut min_end = Vec::with_capacity(tokens);
        // Sliding-window extrema over `position..line_end`: the front is the window's
        // earliest start line and latest end line.
        let mut starts = VecDeque::new();
        let mut ends = VecDeque::new();
        let mut line_end = 0;
        let mut operation = 0;
        for position in 0..tokens {
            while !spans_lines(stream, &starts, &ends, min_lines) && line_end < tokens {
                push_extremum(&mut starts, line_end, |old| {
                    stream.start[old] >= stream.start[line_end]
                });
                push_extremum(&mut ends, line_end, |old| {
                    stream.end[old] <= stream.end[line_end]
                });
                line_end += 1;
            }
            operation = operation.max(position);
            while stream.op.get(operation) == Some(&false) {
                operation += 1;
            }
            let end = line_end.max(operation + 1).max(position + min_tokens);
            // Every bound is nondecreasing, so no later position can qualify either.
            if end > tokens || !spans_lines(stream, &starts, &ends, min_lines) {
                break;
            }
            min_end.push(end);
            for extrema in [&mut starts, &mut ends] {
                if extrema.front() == Some(&position) {
                    extrema.pop_front();
                }
            }
        }
        Self { min_end }
    }

    /// Fewest tokens a run from `position` needs to meet every floor; always at least 1.
    pub(super) fn min_len(&self, position: usize) -> Option<usize> {
        self.min_end.get(position).map(|&end| end - position)
    }
}

fn spans_lines(
    stream: &Stream,
    starts: &VecDeque<usize>,
    ends: &VecDeque<usize>,
    min_lines: u32,
) -> bool {
    matches!((starts.front(), ends.front()), (Some(&start), Some(&end))
        if stream.end[end].saturating_sub(stream.start[start]).saturating_add(1) >= min_lines)
}

fn push_extremum(window: &mut VecDeque<usize>, new: usize, superseded: impl Fn(usize) -> bool) {
    while window.back().is_some_and(|&old| superseded(old)) {
        window.pop_back();
    }
    window.push_back(new);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contiguous::{detect, detect_primitives, extend, kgrams, tests::mk};
    use std::collections::HashMap;

    #[test]
    fn rejected_one_line_stream_still_seeds_a_later_multiline_copy() {
        let mut one_line = mk("minified.js", vec![7; 8_192]);
        one_line.start.fill(1);
        one_line.end.fill(1);
        assert_eq!(RunFloors::new(&one_line, 24, 5).min_len(0), None);
        let multiline = mk("formatted.js", vec![7; 8_192]);
        let groups = detect(&[one_line, multiline], 24, 5, false).0;
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].members.len(), 2);
        assert_eq!(groups[0].members[0].file, "minified.js");
        assert_eq!(groups[0].members[1].file, "formatted.js");
    }

    /// One side of an accepted match: stream, start line, end line, token count.
    type Site = (usize, u32, u32, usize);

    /// The original rule: walk every candidate to its full length, then test each floor.
    fn matches_by_full_extension(
        streams: &[Stream],
        k: usize,
        min_tokens: usize,
        min_lines: u32,
    ) -> Vec<(Site, Site)> {
        let lines = |s: &Stream, lo: usize, hi: usize| {
            let start = *s.start[lo..hi].iter().min().unwrap();
            (start, *s.end[lo..hi].iter().max().unwrap())
        };
        let mut seen = HashMap::new();
        let mut found = Vec::new();
        for (si, s) in streams.iter().enumerate() {
            let grams = kgrams(&s.tags, k);
            let mut i = 0;
            while i < grams.len() {
                let (sj, j) = *seen.entry(grams[i]).or_insert((si, i));
                if sj != si || i - j >= k {
                    let len = extend(&streams[sj], j, s, i);
                    let (start, end) = lines(s, i, i + len);
                    if len >= min_tokens
                        && s.op[i..i + len].contains(&true)
                        && end.saturating_sub(start) + 1 >= min_lines
                    {
                        let (first, last) = lines(&streams[sj], j, j + len);
                        found.push(((sj, first, last, len), (si, start, end, len)));
                        i += len;
                        continue;
                    }
                }
                i += 1;
            }
        }
        found
    }

    #[test]
    fn probing_accepts_exactly_the_runs_full_extension_accepts() {
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut random = move |bound: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % bound
        };
        let mut accepted = 0;
        for _ in 0..600 {
            let streams = (0..2)
                .map(|_| {
                    let mut tags = Vec::new();
                    while tags.len() < 160 {
                        // Period 1..=4 repeats, or an aperiodic stretch from a small alphabet.
                        let (period, len) = (1 + random(4), 1 + random(60));
                        let mixed = random(3) == 0;
                        tags.extend((0..len).map(|t| if mixed { random(6) } else { t % period }));
                    }
                    let mut s = mk("generated.py", tags);
                    let (op_gap, line_gap) = (1 + random(80), 1 + random(80));
                    let mut line = 10;
                    for t in 0..s.tags.len() {
                        s.op[t] = random(op_gap) == 0;
                        line += u32::from(random(line_gap) == 0);
                        // Children may start before, or end after, their successors.
                        s.start[t] = line - random(3) as u32;
                        s.end[t] = line + random(3) as u32;
                    }
                    s
                })
                .collect::<Vec<_>>();
            let (k, min_tokens) = (3, random(24) as usize);
            let min_lines = random(9) as u32;
            let grams = streams
                .iter()
                .map(|s| kgrams(&s.tags, k))
                .collect::<Vec<_>>();
            let (locs, pairs) =
                detect_primitives(&streams, &grams, &[0, 1], k, min_tokens, min_lines);

            // Replay the reference through the same first-wins location interning.
            let mut expected_locs: Vec<Site> = Vec::new();
            let mut expected_pairs = Vec::new();
            let mut intern = |site: Site| {
                let same = |old: &Site| (old.0, old.1, old.2) == (site.0, site.1, site.2);
                expected_locs.iter().position(same).unwrap_or_else(|| {
                    expected_locs.push(site);
                    expected_locs.len() - 1
                })
            };
            for (a, b) in matches_by_full_extension(&streams, k, min_tokens, min_lines) {
                let (a, b) = (intern(a), intern(b));
                if a != b {
                    expected_pairs.push((a, b));
                }
            }
            let sites = locs
                .iter()
                .map(|l| (l.stream, l.start_line, l.end_line, l.sem))
                .collect::<Vec<_>>();
            assert_eq!((sites, &pairs), (expected_locs, &expected_pairs));
            accepted += pairs.len();
        }
        assert!(
            accepted > 600,
            "the generator must exercise acceptance: {accepted}"
        );
    }
}
