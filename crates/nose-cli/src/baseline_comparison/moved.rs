//! Where accepted source is now.
//!
//! A baseline has line numbers, and every line that is added or removed above a copy changes them.
//! So a comparison first moves the accepted places along with their source.

use crate::baseline::{Baseline, SourceDigests};
use nose_detect::RefactorFamily;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

pub(super) type Lines = (u32, u32);

/// The places of the families in each file.
pub(super) fn reported_places(families: &[RefactorFamily]) -> HashMap<&str, BTreeSet<Lines>> {
    let mut places: HashMap<&str, BTreeSet<Lines>> = HashMap::new();
    for loc in families.iter().flat_map(|family| &family.locations) {
        let lines = (loc.start_line, loc.end_line);
        places.entry(&loc.file).or_default().insert(lines);
    }
    places
}

/// Give each accepted place whose source is elsewhere in its file the lines that it has now.
///
/// A place moves to one place only. So one more copy of accepted source in a file is still new.
pub(super) fn follow_moved_source(
    baseline: &mut Baseline,
    families: &[RefactorFamily],
    sources: &mut SourceDigests,
) {
    let mut accepted: HashMap<&str, BTreeMap<Lines, &str>> = HashMap::new();
    for member in baseline.entries.iter().flat_map(|entry| &entry.members) {
        if let Some(lines) = member.key.lines() {
            let places = accepted.entry(&member.key.file).or_default();
            places.insert(lines, &member.source_digest);
        }
    }
    let moved: HashMap<String, HashMap<Lines, Lines>> = reported_places(families)
        .into_iter()
        .filter_map(|(file, places)| {
            let moves = moves_in_file(file, accepted.get(file)?, &places, sources);
            (!moves.is_empty()).then(|| (file.to_owned(), moves))
        })
        .collect();
    for member in baseline
        .entries
        .iter_mut()
        .flat_map(|entry| &mut entry.members)
    {
        let key = &mut member.key;
        let moves = moved.get(&key.file).zip(key.lines());
        if let Some(&(start, end)) = moves.and_then(|(moves, lines)| moves.get(&lines)) {
            (key.start_line, key.end_line) = (Some(start), Some(end));
        }
    }
}

fn moves_in_file(
    file: &str,
    accepted: &BTreeMap<Lines, &str>,
    current: &BTreeSet<Lines>,
    sources: &mut SourceDigests,
) -> HashMap<Lines, Lines> {
    let mut digest = |(start, end): Lines| sources.digest(file, start, end).ok();
    let (here, away): (Vec<Lines>, Vec<Lines>) = accepted
        .iter()
        .map(|(&place, _)| place)
        .partition(|&place| digest(place).as_deref() == Some(accepted[&place]));
    if away.is_empty() {
        return HashMap::new();
    }
    let mut taken: BTreeSet<Lines> = here.iter().copied().collect();

    // Reported copies with the same source, in the order of the file.
    let mut free: HashMap<String, VecDeque<Lines>> = HashMap::new();
    for &place in current.difference(&taken) {
        if let Some(digest) = digest(place) {
            free.entry(digest).or_default().push_back(place);
        }
    }
    let mut found: BTreeMap<Lines, Lines> = here.into_iter().map(|place| (place, place)).collect();
    let mut missing = Vec::new();
    for place in away {
        match free.get_mut(accepted[&place]).and_then(VecDeque::pop_front) {
            Some(now) => {
                found.insert(place, now);
                taken.insert(now);
            }
            None => missing.push(place),
        }
    }

    // Another version may report only a part of an accepted copy. Look for the copy as far away as
    // its neighbours have moved.
    let mut moves = HashMap::new();
    for place in missing {
        let now = as_neighbours_moved(place, &found)
            .find(|now| !taken.contains(now) && digest(*now).as_deref() == Some(accepted[&place]));
        if let Some(now) = now {
            moves.insert(place, now);
            taken.insert(now);
        }
    }
    moves.extend(found.into_iter().filter(|(old, now)| old != now));
    moves
}

/// Where `place` would be if it had moved like the closest found place before or after it.
fn as_neighbours_moved(
    place: Lines,
    found: &BTreeMap<Lines, Lines>,
) -> impl Iterator<Item = Lines> + '_ {
    let before = found.range(..place).next_back();
    let after = found.range(place..).next();
    [before, after]
        .into_iter()
        .flatten()
        .filter_map(move |(old, now)| {
            let by = i64::from(now.0) - i64::from(old.0);
            let shift = |line: u32| u32::try_from(i64::from(line) + by).ok();
            Some((shift(place.0)?, shift(place.1)?))
        })
}

#[cfg(test)]
mod tests;
