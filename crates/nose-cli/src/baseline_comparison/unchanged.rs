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
    use super::*;
    use crate::baseline::{accepted_members, family_key, tests::fragment_family, BaselineEntry};
    use std::collections::HashSet;

    /// A file of forty lines, and families of ranges in it.
    struct Source(std::path::PathBuf);

    impl Source {
        fn new(name: &str) -> Self {
            let file = format!("nose_unchanged_{name}_{}.py", std::process::id());
            let source = Self(std::env::temp_dir().join(file));
            source.write("");
            source
        }

        /// `change` is added to line 5.
        fn write(&self, change: &str) {
            let line = |k: u32| format!("line {k}{}\n", if k == 5 { change } else { "" });
            std::fs::write(&self.0, (1..=40).map(line).collect::<String>()).unwrap();
        }

        fn family(&self, ranges: &[(u32, u32)]) -> RefactorFamily {
            let starts: Vec<u32> = ranges.iter().map(|range| range.0).collect();
            let mut family = fragment_family(&starts);
            for (loc, range) in family.locations.iter_mut().zip(ranges) {
                loc.file = self.0.to_str().unwrap().to_owned();
                loc.end_line = range.1;
            }
            family
        }

        fn baseline(&self, families: &[&[(u32, u32)]]) -> Baseline {
            let entry = |ranges: &&[(u32, u32)]| {
                let family = self.family(ranges);
                BaselineEntry {
                    key: family_key(&family),
                    members: accepted_members(&family, &mut SourceDigests::default()).unwrap(),
                }
            };
            Baseline {
                keys: HashSet::new(),
                entries: families.iter().map(entry).collect(),
                entries_by_key: HashMap::new(),
                written_by: None,
            }
        }

        fn is_held(&self, baseline: &Baseline, ranges: &[(u32, u32)]) -> bool {
            let family = self.family(ranges);
            UnchangedSource::of(baseline)
                .holding(&family, &mut SourceDigests::default())
                .is_some()
        }
    }

    impl Drop for Source {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[test]
    fn accepted_source_stays_accepted_in_other_families() {
        let source = Source::new("accepted");
        let accepted = source.baseline(&[&[(1, 10), (11, 20)], &[(21, 30), (31, 38)]]);
        for (ranges, why) in [
            (vec![(1, 10), (11, 20)], "the accepted family"),
            (vec![(2, 9), (12, 19)], "a part of each copy"),
            (vec![(2, 9), (22, 29)], "copies of two families"),
            (vec![(1, 4), (6, 9)], "two parts of one copy"),
            (vec![(8, 13), (28, 33)], "ranges across accepted ones"),
        ] {
            assert!(source.is_held(&accepted, &ranges), "{why}");
        }
    }

    #[test]
    fn a_line_that_nobody_accepted_is_reported() {
        let source = Source::new("reported");
        let accepted = source.baseline(&[&[(2, 10), (12, 20), (22, 30)]]);
        for (ranges, why) in [
            (vec![(1, 10), (12, 20)], "a line before"),
            (vec![(2, 10), (12, 21)], "a line after"),
            (vec![(8, 14), (22, 28)], "a line between"),
            (vec![(2, 10), (12, 20), (32, 40)], "a further copy"),
        ] {
            assert!(!source.is_held(&accepted, &ranges), "{why}");
        }
    }

    #[test]
    fn an_edited_copy_is_reported() {
        let source = Source::new("edited");
        let accepted = source.baseline(&[&[(1, 10), (11, 20), (21, 30)]]);
        source.write(" changed");
        assert!(!source.is_held(&accepted, &[(1, 10), (11, 20)]));
        assert!(source.is_held(&accepted, &[(12, 19), (22, 29)]));
    }
}
