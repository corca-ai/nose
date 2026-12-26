//! Conservative suffix bounds avoid extending runs that cannot meet the source floors.
// proof-obligation: detect.contiguous.run_floors
use super::{Stream, LINE_RANGE_BLOCK};

#[derive(Clone, Copy)]
struct Suffix {
    start: u32,
    end: u32,
    has_operation: bool,
}

pub(super) struct RunFloors {
    suffixes: Vec<Suffix>,
    tokens: usize,
}

impl RunFloors {
    pub(super) fn new(stream: &Stream) -> Self {
        let mut bound = Suffix {
            start: u32::MAX,
            end: 0,
            has_operation: false,
        };
        let mut suffixes = Vec::with_capacity(stream.tags.len().div_ceil(LINE_RANGE_BLOCK));
        for block in (0..stream.tags.len().div_ceil(LINE_RANGE_BLOCK)).rev() {
            let lo = block * LINE_RANGE_BLOCK;
            let hi = (lo + LINE_RANGE_BLOCK).min(stream.tags.len());
            bound.start = bound.start.min(*stream.start[lo..hi].iter().min().unwrap());
            bound.end = bound.end.max(*stream.end[lo..hi].iter().max().unwrap());
            bound.has_operation |= stream.op[lo..hi].iter().any(|&op| op);
            suffixes.push(bound);
        }
        suffixes.reverse();
        Self {
            suffixes,
            tokens: stream.tags.len(),
        }
    }

    pub(super) fn could_match(&self, position: usize, min_tokens: usize, min_lines: u32) -> bool {
        let Some(bound) = self.suffixes.get(position / LINE_RANGE_BLOCK) else {
            return false;
        };
        self.tokens.saturating_sub(position) >= min_tokens
            && bound.has_operation
            && bound.end.saturating_sub(bound.start).saturating_add(1) >= min_lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contiguous::{detect, tests::mk};

    #[test]
    fn rejected_one_line_stream_still_seeds_a_later_multiline_copy() {
        let mut one_line = mk("minified.js", vec![7; 8_192]);
        one_line.start.fill(1);
        one_line.end.fill(1);
        let floors = RunFloors::new(&one_line);
        assert!((0..one_line.tags.len()).all(|i| !floors.could_match(i, 24, 5)));
        let multiline = mk("formatted.js", vec![7; 8_192]);
        let groups = detect(&[one_line, multiline], 24, 5, false).0;
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].members.len(), 2);
        assert_eq!(groups[0].members[0].file, "minified.js");
        assert_eq!(groups[0].members[1].file, "formatted.js");
    }

    /// That these bounds drop no run is proven; this pins the tokens that each of them covers.
    #[test]
    fn a_bound_covers_the_tokens_from_its_block_to_the_end() {
        let length = 2 * LINE_RANGE_BLOCK + 1;
        let passes = |stream: &Stream| -> Vec<bool> {
            let floors = RunFloors::new(stream);
            let starts = 0..=length;
            starts
                .map(|start| floors.could_match(start, 1, 5))
                .collect()
        };
        for marked in [0, LINE_RANGE_BLOCK - 1, LINE_RANGE_BLOCK, length - 1] {
            let expected = |start: usize| {
                start < length && start / LINE_RANGE_BLOCK <= marked / LINE_RANGE_BLOCK
            };
            let expected: Vec<bool> = (0..=length).map(expected).collect();
            let mut stream = mk("computes.py", vec![7; length]);
            stream.start.fill(1);
            stream.end.fill(5);
            stream.op.fill(false);
            stream.op[marked] = true;
            assert_eq!(passes(&stream), expected);
            stream.op.fill(true);
            stream.end.fill(1);
            stream.end[marked] = 5;
            assert_eq!(passes(&stream), expected);
            stream.start.fill(5);
            stream.end.fill(5);
            stream.start[marked] = 1;
            assert_eq!(passes(&stream), expected);
        }
        let floors = RunFloors::new(&mk("tail.py", (0..12).collect()));
        assert!(floors.could_match(2, 10, 5) && !floors.could_match(3, 10, 5));
        assert!(!RunFloors::new(&mk("empty.py", vec![])).could_match(0, 10, 5));
    }
}
