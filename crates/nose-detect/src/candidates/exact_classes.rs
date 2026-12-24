//! Keep a proven claim visible inside a group that is only similar.
//!
//! A group is as strong as its weakest pair. One renamed or differently typed member turns the
//! label of the whole group into `similar`, also for members that are proven equal. Those get a
//! group of their own.
use crate::{
    exact_policy::{exact_claim_eligible, Unread},
    locations::can_enclose_fragment,
    units::UnitFeat,
};
use rustc_hash::FxHashMap;

/// The members of one group, split by what can be claimed about them.
pub(super) struct Claims {
    /// The group itself, as far as it is not repeated in `exact`.
    pub(super) similar: Option<Vec<usize>>,
    /// Sets of members that are pairwise proven equal.
    pub(super) exact: Vec<Vec<usize>>,
}

pub(super) fn claims(members: &[usize], units: &[UnitFeat]) -> Claims {
    if let [class] = proven(members, units).as_slice() {
        if class.len() == members.len() {
            return Claims {
                similar: None,
                exact: vec![members.to_vec()],
            };
        }
    }
    // The report shows the outermost members; a proof about their parts adds nothing.
    let shown = outermost(members, units);
    let exact = proven(&shown, units);
    let similar = (!exact.contains(&shown)).then(|| members.to_vec());
    Claims { similar, exact }
}

fn proven(members: &[usize], units: &[UnitFeat]) -> Vec<Vec<usize>> {
    let mut by_value: FxHashMap<(&[u64], u64), Vec<usize>> = FxHashMap::default();
    for &m in members {
        let unit = &units[m];
        if exact_claim_eligible(unit) {
            let key = (unit.value.as_slice(), unit.unread.binding);
            by_value.entry(key).or_default().push(m);
        }
    }
    let alike = by_value.into_values().filter(|alike| alike.len() >= 2);
    let mut exact = alike
        .flat_map(|alike| agreeing(&alike, units))
        .filter(|class| class.len() >= 2)
        .collect::<Vec<_>>();
    exact.sort_unstable();
    exact
}

/// Split units of equal value into sets in which every pair agrees on its unread source.
fn agreeing(alike: &[usize], units: &[UnitFeat]) -> Vec<Vec<usize>> {
    let mut parts: FxHashMap<Unread, Vec<usize>> = FxHashMap::default();
    for &m in alike {
        parts.entry(Unread::of(&units[m])).or_default().push(m);
    }
    let mut spellings: FxHashMap<_, usize> = FxHashMap::default();
    for unread in parts.keys() {
        *spellings.entry(unread.types).or_default() += 1;
    }
    let varied = spellings.values().filter(|&&n| n > 1).count();
    if varied == 0 {
        return vec![alike.to_vec()];
    }
    // A language that spells the types in one way agrees with each spelling of another language.
    let shared = parts
        .iter()
        .filter(|(unread, _)| varied == 1 && spellings[&unread.types] == 1)
        .flat_map(|(_, part)| part.iter().copied())
        .collect::<Vec<_>>();
    parts
        .into_iter()
        .filter(|(unread, _)| spellings[&unread.types] > 1 || varied > 1)
        .map(|(_, mut part)| {
            part.extend(&shared);
            part.sort_unstable();
            part
        })
        .collect()
}

/// Drop members that lie inside another member: the report shows the outer one.
fn outermost(members: &[usize], units: &[UnitFeat]) -> Vec<usize> {
    let mut by_file: FxHashMap<&str, Vec<usize>> = FxHashMap::default();
    for &m in members {
        by_file.entry(&units[m].path).or_default().push(m);
    }
    let mut kept = Vec::with_capacity(members.len());
    for sites in by_file.values_mut() {
        // Outer before inner; a function before the block that is its whole body.
        sites.sort_by_key(|&m| {
            let unit = &units[m];
            let last = std::cmp::Reverse(unit.end_line);
            (unit.start_line, last, !can_enclose_fragment(unit), m)
        });
        let mut end = 0;
        for &m in sites.iter() {
            if units[m].end_line > end {
                end = units[m].end_line;
                kept.push(m);
            }
        }
    }
    kept.sort_unstable();
    kept
}

#[cfg(test)]
mod tests;
