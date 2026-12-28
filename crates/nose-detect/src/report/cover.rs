//! Families that a larger one covers, and which of them the reader still needs.
//!
//! Ranking drops a family whose places a larger family covers. The larger one may turn out not
//! to belong on the default surface: whether its helper would be mostly parameters is known only
//! once the source lines are compared. A family that the default list does not show must not hide
//! one that it would show, so ranking hands on such candidates and `settle_covered` decides.
use super::{ranking::covers, RefactorFamily};
use rustc_hash::FxHashMap;

/// The part a family plays between ranking and [`settle_covered`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cover {
    #[default]
    None,
    /// Covers the `Inner` families with this number.
    Outer(usize),
    /// Dropped by ranking because the `Outer` family with this number covers it.
    Inner(usize),
}

/// Whether the family can end up below the default surface. A proven one on it stays.
pub(super) fn may_leave_default(family: &RefactorFamily) -> bool {
    let proven = matches!(
        family.witness.as_ref().map(|witness| witness.kind()),
        Some("exact-value-graph" | "shared-sub-dag")
    );
    !proven || family.recommended_surface() != "default"
}

/// Drop the covered families, except those on the default surface that no family there covers.
/// `families` must still have the covered ones in the order of ranking, largest first.
pub fn settle_covered(
    families: Vec<RefactorFamily>,
    is_default: impl Fn(&RefactorFamily) -> bool,
) -> Vec<RefactorFamily> {
    let (mut settled, inner): (Vec<_>, Vec<_>) = families
        .into_iter()
        .partition(|family| !matches!(family.cover, Cover::Inner(_)));
    let shown_outer = settled
        .iter()
        .filter_map(|family| match family.cover {
            Cover::Outer(id) if is_default(family) => Some((id, family)),
            _ => None,
        })
        .collect::<FxHashMap<_, _>>();
    let returning = inner.into_iter().filter(|family| {
        // The outer family may cover less than when it was ranked, see `CopiedBody`.
        let covered = matches!(family.cover, Cover::Inner(id)
            if shown_outer.get(&id).is_some_and(|outer| covers(outer, family)));
        !covered && is_default(family)
    });
    let returning = returning.collect::<Vec<_>>();
    if !returning.is_empty() {
        let mut shown: FxHashMap<String, Vec<usize>> = FxHashMap::default();
        let show = |shown: &mut FxHashMap<String, Vec<usize>>, index, family: &RefactorFamily| {
            for location in &family.locations {
                shown.entry(location.file.clone()).or_default().push(index);
            }
        };
        for (index, family) in settled.iter().enumerate() {
            if is_default(family) {
                show(&mut shown, index, family);
            }
        }
        for family in returning {
            let near = shown.get(&family.locations[0].file);
            let hidden =
                near.is_some_and(|near| near.iter().any(|&index| covers(&settled[index], &family)));
            if !hidden {
                show(&mut shown, settled.len(), &family);
                settled.push(family);
            }
        }
    }
    for family in &mut settled {
        family.cover = Cover::None;
    }
    settled
}

#[cfg(test)]
mod tests {
    use super::super::tests::support::{fam, loc};
    use super::*;

    fn pair(cover: Cover, first: (u32, u32), second: (u32, u32), params: u32) -> RefactorFamily {
        let lines = first.1 - first.0 + 1;
        let sites = vec![
            loc("src/a.rs", first.0, first.1, "rust"),
            loc("src/b.rs", second.0, second.1, "rust"),
        ];
        let mut family = fam(10.0, lines, lines, params, sites);
        family.cover = cover;
        family
    }

    fn settled(families: Vec<RefactorFamily>) -> Vec<(u32, u32)> {
        let is_default = |family: &RefactorFamily| family.recommended_surface() == "default";
        settle_covered(families, is_default)
            .iter()
            .map(|family| (family.locations[0].start_line, family.locations[0].end_line))
            .collect()
    }

    #[test]
    fn a_family_below_the_default_surface_hides_nothing_on_it() {
        let outer = |params| pair(Cover::Outer(0), (1, 40), (1, 40), params);
        let inner = pair(Cover::Inner(0), (5, 24), (5, 24), 1);
        assert_eq!(settled(vec![outer(1), inner.clone()]), [(1, 40)]);
        assert_eq!(settled(vec![outer(30), inner]), [(1, 40), (5, 24)]);
    }

    #[test]
    fn a_family_that_was_narrowed_hides_nothing_outside_of_it() {
        let outer = pair(Cover::Outer(0), (1, 20), (1, 20), 1);
        let inner = |start, end| pair(Cover::Inner(0), (start, end), (start, end), 1);
        let families = vec![outer, inner(25, 38), inner(2, 12)];
        assert_eq!(settled(families), [(1, 20), (25, 38)]);
    }

    #[test]
    fn returning_families_do_not_repeat_each_other_or_what_is_shown() {
        let outer = pair(Cover::Outer(0), (1, 40), (1, 40), 30);
        let inner = |start, end| pair(Cover::Inner(0), (start, end), (start, end), 1);
        let shown = pair(Cover::None, (25, 60), (25, 60), 1);
        let families = vec![shown, outer, inner(5, 24), inner(6, 20), inner(28, 38)];
        assert_eq!(settled(families), [(25, 60), (1, 40), (5, 24)]);
    }

    #[test]
    fn a_covered_family_below_the_default_surface_stays_out() {
        let outer = pair(Cover::Outer(0), (1, 40), (1, 40), 30);
        let inner = pair(Cover::Inner(0), (5, 24), (5, 24), 15);
        assert_eq!(settled(vec![outer, inner]), [(1, 40)]);
    }
}
