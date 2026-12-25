//! Which kept family covers a later one. Generated pages give families with thousands of sites in
//! a file, so comparing each site with each would take most of a run.
use super::ranking::{overlap_frac_span, SUBSUME_COVER};
use crate::Loc;
use rustc_hash::FxHashMap;

/// The lines of one family in one file.
#[derive(Default)]
struct Spans(Vec<(u32, u32)>);

impl Spans {
    fn new(mut spans: Vec<(u32, u32)>) -> Self {
        spans.sort_unstable_by_key(|&(start, end)| (start, std::cmp::Reverse(end)));
        // A span inside another covers nothing that the other does not. Without those, the ends
        // are in order as well.
        let mut last = None;
        spans.retain(|&(start, end)| {
            let extends = start <= end && last.is_none_or(|last| end > last);
            if extends {
                last = Some(end);
            }
            extends
        });
        Self(spans)
    }

    /// Whether one span holds most of `site`.
    fn cover(&self, site: &Loc) -> bool {
        // Of the spans that start at or before the site, the last one reaches furthest.
        let after = self.0.partition_point(|span| span.0 <= site.start_line);
        let near = self.0[after.saturating_sub(1)..].iter();
        let mut near = near.take_while(|span| span.0 <= site.end_line);
        near.any(|&(start, end)| overlap_frac_span(start, end, site) >= SUBSUME_COVER)
    }
}

/// The sites of the kept families, by file.
#[derive(Default)]
pub(super) struct SiteIndex {
    files: FxHashMap<String, usize>,
    /// For each file the families with sites there, in the order in which they were kept.
    by_file: Vec<Vec<(usize, Spans)>>,
    /// For each family its files, and where it stands in `by_file`.
    families: Vec<FxHashMap<usize, usize>>,
}

impl SiteIndex {
    /// The first kept family that has all `sites` inside its own and that `admits` accepts.
    pub(super) fn first_cover(
        &self,
        sites: &[Loc],
        admits: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        let file = |site: &Loc| self.files.get(site.file.as_str()).copied();
        let files = sites.iter().map(file).collect::<Option<Vec<_>>>()?;
        let (first, rest) = sites.split_first()?;
        let covers_rest = |family: usize| {
            let mut rest = files[1..].iter().zip(rest);
            rest.all(|(file, site)| {
                let at = self.families[family].get(file);
                at.is_some_and(|&at| self.by_file[*file][at].1.cover(site))
            })
        };
        let mut families = self.by_file[files[0]].iter();
        let found = families
            .find(|(family, spans)| spans.cover(first) && covers_rest(*family) && admits(*family));
        found.map(|&(family, _)| family)
    }

    /// Add the next kept family.
    pub(super) fn push(&mut self, sites: &[Loc]) {
        let family = self.families.len();
        let mut spans: FxHashMap<usize, Vec<(u32, u32)>> = FxHashMap::default();
        for site in sites {
            let next = self.by_file.len();
            let file = match self.files.get(site.file.as_str()) {
                Some(&file) => file,
                None => {
                    self.files.insert(site.file.clone(), next);
                    self.by_file.push(Vec::new());
                    next
                }
            };
            let lines = (site.start_line, site.end_line);
            spans.entry(file).or_default().push(lines);
        }
        let places = spans.into_iter().map(|(file, spans)| {
            self.by_file[file].push((family, Spans::new(spans)));
            (file, self.by_file[file].len() - 1)
        });
        let places = places.collect();
        self.families.push(places);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::tests::support::loc;

    #[test]
    fn the_index_finds_what_a_comparison_of_all_sites_finds() {
        let mut state = 7u32;
        let mut next = |below: u32| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (state >> 16) % below
        };
        let mut family = |longest: u32| {
            let sites = (0..1 + next(5)).map(|_| {
                let start = 1 + next(40);
                let file = format!("{}.rs", next(3));
                loc(&file, start, start + next(longest), "rust")
            });
            sites.collect::<Vec<_>>()
        };
        let mut index = SiteIndex::default();
        let mut kept: Vec<Vec<Loc>> = Vec::new();
        let mut found = 0;
        for round in 0..3_000 {
            let inner = family(12);
            let admits = |family: usize| (family + round) % 4 != 0;
            let expected = kept.iter().enumerate().position(|(at, outer)| {
                let covered = |site: &Loc| {
                    outer.iter().any(|it| {
                        it.file == site.file
                            && overlap_frac_span(it.start_line, it.end_line, site) >= SUBSUME_COVER
                    })
                };
                inner.iter().all(covered) && admits(at)
            });
            assert_eq!(index.first_cover(&inner, admits), expected);
            found += usize::from(expected.is_some());
            if round % 60 == 0 {
                let outer = family(25);
                index.push(&outer);
                kept.push(outer);
            }
        }
        assert!((300..2_900).contains(&found), "{found}");
    }
}
