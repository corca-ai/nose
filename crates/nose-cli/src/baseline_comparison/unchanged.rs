//! Source that was accepted and is as it was then.
//!
//! Another version of nose may report a part of an accepted copy, or join copies in another way. If
//! every line of a family is accepted source that nobody has changed, the duplication was there
//! when the baseline was written, so it is not new.

use crate::baseline::{Baseline, SourceDigests};
use nose_detect::{Loc, RefactorFamily};
use std::collections::HashMap;

#[derive(Clone, Copy)]
struct Lines<'a> {
    start: u32,
    end: u32,
    entry: usize,
    digest: &'a str,
}

#[derive(Default)]
struct File<'a> {
    accepted: Vec<Lines<'a>>,
    /// The accepted ranges that are unchanged, by their start. Read from disk once, and only if a
    /// family has a place in this file.
    unchanged: Option<Vec<Lines<'a>>>,
}

impl<'a> File<'a> {
    fn unchanged(&mut self, path: &str, sources: &mut SourceDigests) -> &[Lines<'a>] {
        let accepted = &mut self.accepted;
        self.unchanged.get_or_insert_with(|| {
            let mut ranges = std::mem::take(accepted);
            ranges.sort_by_key(|range| (range.start, range.end));
            // Many families share a copy.
            let mut last: Option<(Lines, bool)> = None;
            ranges.retain(|range| {
                let same = last.filter(|(seen, _)| {
                    (seen.start, seen.end, seen.digest) == (range.start, range.end, range.digest)
                });
                let unchanged = match same {
                    Some((_, unchanged)) => unchanged,
                    None => sources
                        .digest(path, range.start, range.end)
                        .is_ok_and(|now| now == range.digest),
                };
                last = Some((*range, unchanged));
                unchanged
            });
            ranges
        })
    }
}

pub(super) struct UnchangedSource<'a> {
    files: HashMap<&'a str, File<'a>>,
}

impl<'a> UnchangedSource<'a> {
    pub(super) fn of(baseline: &'a Baseline) -> Self {
        let mut files: HashMap<&str, File> = HashMap::new();
        for (entry, accepted) in baseline.entries.iter().enumerate() {
            for member in &accepted.members {
                if let (Some(start), Some(end)) = (member.key.start_line, member.key.end_line) {
                    let file = files.entry(&member.key.file).or_default();
                    file.accepted.push(Lines {
                        start,
                        end,
                        entry,
                        digest: &member.source_digest,
                    });
                }
            }
        }
        Self { files }
    }

    /// The entries that accepted the lines of `family`, or nothing if one line is not accepted or
    /// has changed.
    pub(super) fn holding(
        &mut self,
        family: &RefactorFamily,
        sources: &mut SourceDigests,
    ) -> Option<Vec<usize>> {
        let mut entries = Vec::new();
        for loc in &family.locations {
            entries.extend(self.around(loc, sources)?);
        }
        Some(entries)
    }

    fn around(&mut self, loc: &Loc, sources: &mut SourceDigests) -> Option<Vec<usize>> {
        let file = self.files.get_mut(loc.file.as_str())?;
        let mut entries = Vec::new();
        let mut next = loc.start_line;
        for range in file.unchanged(&loc.file, sources) {
            if range.start > next || range.start > loc.end_line {
                break;
            }
            if range.end >= loc.start_line {
                entries.push(range.entry);
                next = next.max(range.end + 1);
            }
        }
        (next > loc.end_line).then_some(entries)
    }
}

#[cfg(test)]
mod tests {
    use super::super::accepted_source::AcceptedSource;
    use super::*;

    /// Forty lines. `change` is added to line 5.
    fn write(source: &AcceptedSource, change: &str) {
        let line = |k: u32| format!("line {k}{}", if k == 5 { change } else { "" });
        source.write((1..=40).map(line));
    }

    fn source(name: &str) -> AcceptedSource {
        let source = AcceptedSource::new(name);
        write(&source, "");
        source
    }

    fn is_held(source: &AcceptedSource, baseline: &Baseline, places: &[(u32, u32)]) -> bool {
        let family = source.family(places);
        UnchangedSource::of(baseline)
            .holding(&family, &mut SourceDigests::default())
            .is_some()
    }

    #[test]
    fn accepted_source_stays_accepted_in_other_families() {
        let source = source("accepted");
        let accepted = source.accept(&[&[(1, 10), (11, 20)], &[(21, 30), (31, 38)]]);
        for (ranges, why) in [
            (vec![(1, 10), (11, 20)], "the accepted family"),
            (vec![(2, 9), (12, 19)], "a part of each copy"),
            (vec![(2, 9), (22, 29)], "copies of two families"),
            (vec![(1, 4), (6, 9)], "two parts of one copy"),
            (vec![(8, 13), (28, 33)], "ranges across accepted ones"),
        ] {
            assert!(is_held(&source, &accepted, &ranges), "{why}");
        }
    }

    #[test]
    fn a_line_that_nobody_accepted_is_reported() {
        let source = source("reported");
        let accepted = source.accept(&[&[(2, 10), (12, 20), (22, 30)]]);
        for (ranges, why) in [
            (vec![(1, 10), (12, 20)], "a line before"),
            (vec![(2, 10), (12, 21)], "a line after"),
            (vec![(8, 14), (22, 28)], "a line between"),
            (vec![(2, 10), (12, 20), (32, 40)], "a further copy"),
        ] {
            assert!(!is_held(&source, &accepted, &ranges), "{why}");
        }
    }

    #[test]
    fn an_edited_copy_is_reported() {
        let source = source("edited");
        let accepted = source.accept(&[&[(1, 10), (11, 20), (21, 30)]]);
        write(&source, " changed");
        assert!(!is_held(&source, &accepted, &[(1, 10), (11, 20)]));
        assert!(is_held(&source, &accepted, &[(12, 19), (22, 29)]));
    }
}
