//! Accepted source whose file was renamed, moved or split.

use super::moved::{reported_places, Lines};
use crate::baseline::{Baseline, SourceDigests};
use nose_detect::RefactorFamily;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

/// Name the file that now has the source, for each accepted place whose file is gone.
///
/// Only a file that is gone counts: a copy of it is a further copy while it is still there. Each
/// reported copy stands for one accepted place, so a file that was moved and copied is new once.
pub(super) fn follow_renamed_files(
    baseline: &mut Baseline,
    families: &[RefactorFamily],
    sources: &mut SourceDigests,
) {
    let mut gone: BTreeMap<&str, BTreeMap<Lines, &str>> = BTreeMap::new();
    let mut accepted_files = HashSet::new();
    for member in baseline.entries.iter().flat_map(|entry| &entry.members) {
        let file = member.key.file.as_str();
        if accepted_files.insert(file) && !Path::new(file).exists() {
            gone.insert(file, BTreeMap::new());
        }
        if let (Some(places), Some(lines)) = (gone.get_mut(file), member.key.lines()) {
            places.insert(lines, &member.source_digest);
        }
    }
    if gone.is_empty() {
        return;
    }
    let added: BTreeMap<&str, HashMap<String, usize>> = reported_places(families)
        .into_iter()
        .filter(|(file, _)| !accepted_files.contains(file))
        .map(|(file, places)| (file, count_digests(file, &places, sources)))
        .collect();
    let renamed: HashMap<String, HashMap<Lines, String>> = files_now(&gone, added);
    for member in baseline
        .entries
        .iter_mut()
        .flat_map(|entry| &mut entry.members)
    {
        let key = &mut member.key;
        let places = renamed.get(&key.file).zip(key.lines());
        if let Some(file) = places.and_then(|(places, lines)| places.get(&lines)) {
            key.file.clone_from(file);
        }
    }
}

fn count_digests(
    file: &str,
    places: &BTreeSet<Lines>,
    sources: &mut SourceDigests,
) -> HashMap<String, usize> {
    let mut counts = HashMap::new();
    for &(start, end) in places {
        if let Ok(digest) = sources.digest(file, start, end) {
            *counts.entry(digest).or_default() += 1;
        }
    }
    counts
}

/// The new file of each place of the files that are gone. Files with most source in common go
/// first, and a new file takes the places of one old file only.
fn files_now(
    gone: &BTreeMap<&str, BTreeMap<Lines, &str>>,
    mut added: BTreeMap<&str, HashMap<String, usize>>,
) -> HashMap<String, HashMap<Lines, String>> {
    let mut pairs = Vec::new();
    for (&old, places) in gone {
        for (&new, digests) in &added {
            let common = places
                .values()
                .filter(|&&digest| digests.contains_key(digest));
            let common = common.count();
            if common > 0 {
                let other_name = Path::new(old).file_name() != Path::new(new).file_name();
                pairs.push((Reverse(common), other_name, old, new));
            }
        }
    }
    pairs.sort_unstable();
    let mut renamed: HashMap<String, HashMap<Lines, String>> = HashMap::new();
    let mut best: HashMap<&str, &str> = HashMap::new();
    for (_, _, old, new) in pairs {
        let Some(mut free) = added.remove(new) else {
            continue;
        };
        best.entry(old).or_insert(new);
        let found = renamed.entry(old.to_owned()).or_default();
        for (&place, &digest) in &gone[old] {
            let left = free.get_mut(digest).filter(|left| **left > 0);
            if let (false, Some(left)) = (found.contains_key(&place), left) {
                *left -= 1;
                found.insert(place, new.to_owned());
            }
        }
    }
    // A copy that is reported in part is looked for next to the others.
    for (old, new) in best {
        let found = renamed.entry(old.to_owned()).or_default();
        for &place in gone[old].keys() {
            found.entry(place).or_insert_with(|| new.to_owned());
        }
    }
    renamed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now(old: &[(&str, &[&str])], new: &[(&str, &[&str])]) -> Vec<(String, Lines, String)> {
        let line = |index: usize| (index as u32 + 1, index as u32 + 1);
        let gone = old.iter().map(|&(file, digests)| {
            let places = digests.iter().enumerate();
            (
                file,
                places.map(|(at, &digest)| (line(at), digest)).collect(),
            )
        });
        let added = new.iter().map(|&(file, digests)| {
            let mut counts = HashMap::new();
            for digest in digests {
                *counts.entry((*digest).to_owned()).or_default() += 1;
            }
            (file, counts)
        });
        let renamed = files_now(&gone.collect(), added.collect());
        let mut all: Vec<_> = renamed
            .into_iter()
            .flat_map(|(old, places)| {
                places
                    .into_iter()
                    .map(move |(lines, new)| (old.clone(), lines, new))
            })
            .collect();
        all.sort();
        all
    }

    fn row(old: &str, line: u32, new: &str) -> (String, Lines, String) {
        (old.to_owned(), (line, line), new.to_owned())
    }

    #[test]
    fn equal_files_keep_their_names_in_a_new_directory() {
        let found = now(
            &[("a.py", &["x"]), ("b.py", &["x"])],
            &[("d/b.py", &["x"]), ("d/a.py", &["x"]), ("d/c.py", &["x"])],
        );
        assert_eq!(found, [row("a.py", 1, "d/a.py"), row("b.py", 1, "d/b.py")]);
    }

    #[test]
    fn a_file_may_be_split() {
        let found = now(
            &[("a.py", &["x", "y", "y", "z"])],
            &[("b.py", &["x", "y"]), ("c.py", &["y"])],
        );
        let rows = [(1, "b.py"), (2, "b.py"), (3, "c.py"), (4, "b.py")];
        assert_eq!(found, rows.map(|(line, new)| row("a.py", line, new)));
    }

    #[test]
    fn unlike_files_are_not_joined() {
        assert_eq!(now(&[("a.py", &["x"])], &[("b.py", &["y"])]), []);
    }
}
