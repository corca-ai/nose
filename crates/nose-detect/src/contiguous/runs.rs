//! The runs that one place of a stream has in common with earlier places.
use super::{k, Stream};

/// `((stream, position), tokens)` of the earlier copy.
type Run = ((usize, usize), usize);

/// How many tokens may be compared per token of the stream to find runs that start within another.
const COVERED_WORK: usize = 8;

pub(super) struct Runs<'a> {
    streams: &'a [Stream],
    grams: &'a [Vec<u64>],
    stream: usize,
    /// The accepted runs that go on past the current place, with their ends in the stream.
    covering: Vec<(Run, usize)>,
    /// End of the accepted runs so far.
    covered: usize,
    /// Tokens that may still be compared for runs that start before `covered`.
    work: usize,
    found: Vec<Run>,
}

impl<'a> Runs<'a> {
    pub(super) fn new(streams: &'a [Stream], grams: &'a [Vec<u64>], stream: usize) -> Self {
        let work = streams[stream].tags.len().saturating_mul(COVERED_WORK);
        Runs {
            streams,
            grams,
            stream,
            covering: Vec::new(),
            covered: 0,
            work,
            found: Vec::new(),
        }
    }

    pub(super) fn clear(&mut self) {
        self.found.clear();
    }

    pub(super) fn is_covered(&self, at: usize) -> bool {
        at < self.covered
    }

    /// Accept the runs of at least `shortest` tokens that were found at `at`.
    pub(super) fn accept(&mut self, at: usize, shortest: usize) {
        self.covering.retain(|&(_, end)| end > at);
        let accepted = self.found.iter().filter(|run| run.1 >= shortest);
        self.covering.extend(accepted.map(|&run| (run, at + run.1)));
        let ends = self.covering.iter().map(|&(_, end)| end);
        self.covered = ends.fold(self.covered, usize::max);
    }

    /// The runs found last, the longest first. Copies that agree for different lengths are
    /// different families.
    pub(super) fn by_length(&self) -> impl Iterator<Item = &[Run]> {
        self.found.chunk_by(|a, b| a.1 == b.1)
    }

    /// Find the runs of at least `min_tokens` that start at `at` and at one of `places`. Where
    /// another run covers `at`, only those that go on past its end are new.
    pub(super) fn find(
        &mut self,
        at: usize,
        places: impl Iterator<Item = (usize, usize)>,
        min_tokens: usize,
    ) {
        self.found.clear();
        for (stream, from) in places {
            if self.is_covered(at) && !self.may_pass_the_end(at, (stream, from)) {
                continue;
            }
            let mut len = extend(&self.streams[stream], from, &self.streams[self.stream], at);
            if self.is_covered(at) {
                self.work = self.work.saturating_sub(len);
            }
            if stream == self.stream {
                // A run that repeats at once would match itself, shifted.
                len = len.min(at - from);
            }
            // Require the run to contain at least one operation — a flat
            // name/field/literal list (prop list, destructure, import/enum list)
            // is not extractable logic, however literally it repeats.
            let ops = &self.streams[self.stream].op[at..at + len];
            let run = ((stream, from), len);
            let known = |&(other, end): &(Run, usize)| end > at && is_shifted(other, run);
            if len >= min_tokens
                && at + len > self.covered
                && ops.contains(&true)
                && !self.covering.iter().any(known)
            {
                self.found.push(run);
            }
        }
        self.drop_shifted();
    }

    /// Whether the copy at `from` can still agree one token past the end of the covered part. The
    /// k-gram that ends there tells, without comparing the tokens before it.
    fn may_pass_the_end(&self, at: usize, (stream, from): (usize, usize)) -> bool {
        let last = (self.covered + 1).saturating_sub(k()).max(at);
        let here = self.grams[self.stream].get(last);
        self.work > 0 && here.is_some() && here == self.grams[stream].get(from + last - at)
    }

    /// Keep the longest of the runs that are one copy, shifted.
    fn drop_shifted(&mut self) {
        if self.found.len() < 2 {
            return;
        }
        self.found.sort_by_key(|&(_, len)| std::cmp::Reverse(len));
        for run in std::mem::take(&mut self.found) {
            if !self.found.iter().any(|&longer| is_shifted(longer, run)) {
                self.found.push(run);
            }
        }
    }
}

/// Whether two runs that overlap here also overlap in their earlier copies. In code that repeats
/// itself, they are the same copy, shifted.
fn is_shifted(((stream, start), n): Run, ((other, from), len): Run) -> bool {
    stream == other && start < from + len && from < start + n
}

/// How far two streams match forward from `(a, b)` (they share ≥ K tokens already).
fn extend(sa: &Stream, a: usize, sb: &Stream, b: usize) -> usize {
    let same = |(x, y): &(&u64, &u64)| x == y;
    let pairs = sa.tags[a..].iter().zip(&sb.tags[b..]);
    pairs.take_while(same).count()
}

#[cfg(test)]
mod tests {
    use crate::contiguous::{detect, tests::mk};

    /// `(file, first line, last line)` of each place of each family.
    fn families(files: &[(&str, Vec<u64>)]) -> Vec<Vec<(String, u32, u32)>> {
        let streams = files.iter().map(|(path, tags)| mk(path, tags.clone()));
        let groups = detect(&streams.collect::<Vec<_>>(), 20, 5, false).0;
        let place = |at: &crate::Loc| (at.file.clone(), at.start_line, at.end_line);
        let places = |group: &crate::Group| group.members.iter().map(place).collect();
        groups.iter().map(places).collect()
    }

    #[test]
    fn a_copy_that_starts_within_another_is_found() {
        // c starts with a copy from a, whose last tokens begin a longer copy from b.
        let found = families(&[
            ("a.py", (0..30).chain(500..510).collect()),
            ("b.py", (600..610).chain(15..70).collect()),
            ("c.py", (0..70).collect()),
        ]);
        let place = |file: &str, start, end| (file.to_string(), start, end);
        assert!(found.contains(&vec![place("a.py", 1, 30), place("c.py", 1, 30)]));
        assert!(found.contains(&vec![place("b.py", 11, 65), place("c.py", 16, 70)]));
    }

    #[test]
    fn copies_of_a_part_and_of_all_of_a_function_are_two_families() {
        // The first token is the function, with the lines of all of it.
        let function = |path: &str, own: std::ops::Range<u64>| {
            let mut stream = mk(path, (0..30).chain(own).collect());
            stream.end[0] = 60;
            stream
        };
        let files = [
            function("a.py", 30..60),
            function("b.py", 30..60),
            function("c.py", 700..730),
        ];
        let sizes = detect(&files, 20, 5, false).0;
        let mut sizes: Vec<_> = sizes
            .iter()
            .map(|group| (group.members.len(), group.members[0].span_lines))
            .collect();
        sizes.sort_unstable();
        assert_eq!(sizes, [(2, 60), (3, 30)]);
    }

    #[test]
    fn repetitive_code_is_scanned_in_time() {
        let started = std::time::Instant::now();
        let found = families(&[("a.py", vec![7; 200_000])]);
        assert!(!found.is_empty());
        let time = started.elapsed();
        assert!(time.as_secs() < 20, "the scan took {time:?}");
    }
}
