//! Which source lines a range of tokens covers.
use super::{Stream, LINE_RANGE_BLOCK};

pub(super) struct LineRangeIndex {
    start_min: Vec<u32>,
    end_max: Vec<u32>,
}

impl LineRangeIndex {
    pub(super) fn new(s: &Stream) -> Self {
        let start_min = s
            .start
            .chunks(LINE_RANGE_BLOCK)
            .map(|chunk| chunk.iter().copied().min().unwrap_or(0))
            .collect();
        let end_max = s
            .end
            .chunks(LINE_RANGE_BLOCK)
            .map(|chunk| chunk.iter().copied().max().unwrap_or(0))
            .collect();
        LineRangeIndex { start_min, end_max }
    }

    pub(super) fn line_span(&self, s: &Stream, lo: usize, hi: usize) -> (u32, u32) {
        self.lines_until(s, lo, hi, u32::MAX)
    }

    /// Lines the tokens of `[lo, hi)` occupy. `line_span` also covers the whole extent of a
    /// container whose header is in the run but whose body goes on past it, such as the module;
    /// here that container counts as its first line.
    pub(super) fn run_lines(&self, s: &Stream, lo: usize, hi: usize) -> u32 {
        let lo = lo.max(usize::from(s.root_is_module));
        // Everything complete within the run ends by the line the next token starts on.
        let limit = s.start.get(hi).copied().unwrap_or(u32::MAX);
        let (start, end) = self.lines_until(s, lo, hi, limit);
        end.saturating_sub(start) + 1
    }

    /// First line, last line and lines of the run without its first line, if something that opens
    /// there, such as a function, goes on past the run.
    pub(super) fn body_lines(&self, s: &Stream, lo: usize, hi: usize) -> Option<(u32, u32, u32)> {
        let lo = lo.max(usize::from(s.root_is_module));
        let limit = s.start.get(hi).copied()?;
        let first = s.start.get(lo).copied()?;
        let starts = s.start.get(lo..hi)?.iter();
        let body = lo + starts.take_while(|&&line| line <= first).count();
        let goes_on = s.end[lo..body].iter().any(|&end| end > limit);
        (goes_on && body < hi).then(|| {
            let (start, end) = self.line_span(s, body, hi);
            (start, end, self.run_lines(s, body, hi))
        })
    }

    fn lines_until(&self, s: &Stream, lo: usize, hi: usize, limit: u32) -> (u32, u32) {
        if lo >= hi {
            return (0, 0);
        }
        let mut min_start = u32::MAX;
        let mut max_end = 0u32;
        let mut i = lo;
        while i < hi {
            let block = i / LINE_RANGE_BLOCK;
            let whole = i % LINE_RANGE_BLOCK == 0 && i + LINE_RANGE_BLOCK <= hi;
            if whole && self.end_max[block] <= limit {
                min_start = min_start.min(self.start_min[block]);
                max_end = max_end.max(self.end_max[block]);
                i += LINE_RANGE_BLOCK;
                continue;
            }
            let end = if s.end[i] <= limit {
                s.end[i]
            } else {
                s.start[i]
            };
            min_start = min_start.min(s.start[i]);
            max_end = max_end.max(end);
            i += 1;
        }
        (min_start, max_end)
    }
}

#[cfg(test)]
mod tests {
    use crate::contiguous::{detect, tests::mk};

    #[test]
    fn a_run_from_the_header_into_a_function_knows_its_body() {
        // A function of 40 lines, of which the first ten are copied. A call opens on line 8 and
        // ends on line 12.
        let file = |path: &str, tail: std::ops::Range<u64>| {
            let mut stream = mk(path, (0..10).chain(tail).collect());
            stream.end[0] = 40;
            stream.end[7] = 12;
            stream
        };
        let files = [file("a.py", 100..130), file("b.py", 200..230)];
        let group = &detect(&files, 10, 5, false).0[0];
        let mut place = group.members[0].clone();
        assert_eq!((place.start_line, place.end_line), (1, 40));
        place.narrow_to_copied_body();
        assert_eq!((place.start_line, place.end_line), (2, 12));
        assert_eq!(place.span_lines, 9);
    }

    #[test]
    fn a_container_header_does_not_inflate_the_size_of_a_run() {
        // The first shared token opens a container that runs to the end of each file.
        let file = |path: &str, tail: u64, shared_lines: u32| {
            let shared = (100..124).collect::<Vec<_>>();
            let rest = (0..100).map(|token| tail + token).collect::<Vec<_>>();
            let mut stream = mk(path, [&shared[..], &rest].concat());
            for token in 0..shared.len() {
                stream.start[token] = token as u32 * shared_lines / 24 + 1;
                stream.end[token] = stream.start[token];
            }
            stream.end[0] = 124;
            stream
        };
        let sizes = |shared_lines: u32| {
            detect(
                &[
                    file("a.py", 5000, shared_lines),
                    file("b.py", 6000, shared_lines),
                ],
                10,
                5,
                false,
            )
            .0
            .iter()
            .map(|group| (group.members[0].span_lines, group.members[0].end_line))
            .collect::<Vec<_>>()
        };
        // The location keeps the container's range; the size is that of the run.
        assert_eq!(sizes(7), [(7, 124)]);
        assert!(
            sizes(3).is_empty(),
            "three shared lines are below the floor"
        );
    }
}
