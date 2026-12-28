//! Which entries still name a family.

use super::{plural, Entry, IgnoreSet};
use crate::baseline::{family_key, format_key, legacy_family_key};
use nose_detect::RefactorFamily;
use std::collections::{BTreeMap, HashMap};

const LISTED: usize = 5;

/// What the entries that name a family by its id found in an analysis.
#[derive(Default)]
pub(crate) struct IdUse {
    /// The entries with an id of an older version: the id in the file and the one of now.
    old: BTreeMap<usize, (String, String)>,
    /// The entries that found nothing, with their reasons.
    unused: Vec<(usize, String)>,
    file: String,
}

impl IgnoreSet {
    /// `families` are all of the analysis, before a baseline or this file hides any.
    pub(crate) fn id_use(&self, families: &[RefactorFamily]) -> IdUse {
        let mut open: HashMap<u64, Vec<&Entry>> = HashMap::new();
        for entry in &self.entries {
            if let Some(id) = entry.family_id {
                open.entry(id).or_default().push(entry);
            }
        }
        let mut found = IdUse {
            file: self.path.display().to_string(),
            ..IdUse::default()
        };
        for family in families {
            if open.is_empty() {
                break;
            }
            let now = family_key(family);
            open.remove(&now);
            let old = legacy_family_key(family);
            for entry in open.remove(&old).unwrap_or_default() {
                let ids = (format_key(old), format_key(now));
                found.old.insert(entry.index, ids);
            }
        }
        let unused = open.into_values().flatten();
        found.unused = unused
            .map(|entry| (entry.index, entry.reason.clone()))
            .collect();
        found.unused.sort();
        found
    }
}

impl IdUse {
    /// Old ids work until the lines of the family move, so say what to write instead.
    pub(crate) fn warn_old_ids(&self) {
        if self.old.is_empty() {
            return;
        }
        let count = self.old.len();
        eprintln!(
            "warning: {} has {count} family_id {} of an older version of nose. {} once lines are added \
             or removed above the code. Replace:",
            self.file,
            plural(count, "value", "values"),
            plural(count, "It stops to apply", "They stop to apply"),
        );
        for (entry, (old, now)) in &self.old {
            eprintln!("  ignores[{entry}]: {old} → {now}");
        }
    }

    /// Said when a gate fails, since the finding may be one that was ignored before.
    pub(crate) fn unused_note(&self) -> Option<String> {
        let count = self.unused.len();
        let listed = self.unused.iter().take(LISTED);
        let mut entries: Vec<_> = listed
            .map(|(entry, reason)| format!("ignores[{entry}] ({reason})"))
            .collect();
        if count > LISTED {
            entries.push(format!("{} more", count - LISTED));
        }
        (count > 0).then(|| {
            format!(
                "note: {count} {} of {} named no family of this analysis: {}.\n      The code may \
                 have been edited or its file renamed. If a finding is the one that was ignored, \
                 write its id there.",
                plural(count, "entry", "entries"),
                self.file,
                entries.join(", ")
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::match_tests::{family, ignore_set};
    use super::*;

    #[test]
    fn entries_with_old_and_with_unknown_ids_are_told_apart() {
        let family = family(&["python", "rust"]);
        let (now, old) = (family_key(&family), legacy_family_key(&family));
        let entry = |id: u64| format!("{{\"family_id\":\"{id:016x}\",\"reason\":\"r\"}}");
        let entries = [now, old, !now].map(entry).join(",");
        let set = ignore_set("id_use", &format!("{{\"ignores\":[{entries}]}}"));
        let found = set.id_use(&[family]);
        let expected = (1, (format_key(old), format_key(now)));
        assert_eq!(found.old.into_iter().collect::<Vec<_>>(), [expected]);
        assert_eq!(found.unused, [(2, "r".to_owned())]);
    }
}
