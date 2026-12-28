use crate::baseline;
use anyhow::Result;
use std::collections::{HashMap, HashSet};

#[cfg(test)]
mod accepted_source;
mod moved;
mod renamed;
mod unchanged;
use moved::follow_moved_source;
use renamed::follow_renamed_files;
use unchanged::UnchangedSource;

#[derive(serde::Serialize)]
pub(super) struct BaselineSummary {
    pub(super) path: String,
    pub(super) mode: &'static str,
    pub(super) baseline_families: usize,
    pub(super) new_families: usize,
    pub(super) changed_families: usize,
    pub(super) unchanged_families: usize,
    pub(super) resolved_families: usize,
}

impl BaselineSummary {
    pub(super) fn line(&self) -> String {
        format!(
            "baseline: {} new · {} changed · {} unchanged · {} resolved",
            self.new_families,
            self.changed_families,
            self.unchanged_families,
            self.resolved_families
        )
    }
}

#[derive(Clone, Copy)]
pub(super) enum BaselineStatus {
    New,
    Changed,
}

impl BaselineStatus {
    pub(super) fn as_str(&self) -> &'static str {
        match self {
            BaselineStatus::New => "new",
            BaselineStatus::Changed => "changed",
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum BaselineMatch {
    None,
    PartialMembers,
    MemberLocations,
}

impl BaselineMatch {
    pub(super) fn as_str(&self) -> &'static str {
        match self {
            BaselineMatch::None => "none",
            BaselineMatch::PartialMembers => "partial-members",
            BaselineMatch::MemberLocations => "member-locations",
        }
    }
}

#[derive(Clone)]
pub(super) struct BaselineFamilyStatus {
    pub(super) status: BaselineStatus,
    pub(super) baseline_match: BaselineMatch,
    pub(super) matched_baseline_ids: Vec<u64>,
    pub(super) accepted_member_count: usize,
    pub(super) new_member_count: usize,
}

pub(super) struct BaselineComparison {
    pub(super) summary: BaselineSummary,
    pub(super) statuses: HashMap<u64, BaselineFamilyStatus>,
    pub(super) suppressed_keys: HashSet<u64>,
    /// Set if another version of nose wrote the baseline: which one, as far as it is known.
    pub(super) other_version: Option<String>,
    /// The settings of this analysis that the one of the baseline did not have.
    pub(super) other_settings: Vec<String>,
}

/// The entries, by their index in the baseline, that have a member.
struct BaselineIndexes {
    accepted_by_member: HashMap<baseline::AcceptedMember, HashSet<usize>>,
    accepted_by_location: HashMap<baseline::MemberKey, HashSet<usize>>,
}

impl BaselineIndexes {
    fn build(entries: &[baseline::BaselineEntry]) -> Self {
        let mut accepted_by_member = HashMap::new();
        let mut accepted_by_location = HashMap::new();
        for (index, entry) in entries.iter().enumerate() {
            for member in &entry.members {
                accepted_by_member
                    .entry(member.clone())
                    .or_insert_with(HashSet::new)
                    .insert(index);
                accepted_by_location
                    .entry(member.key.clone())
                    .or_insert_with(HashSet::new)
                    .insert(index);
            }
        }
        Self {
            accepted_by_member,
            accepted_by_location,
        }
    }
}

impl BaselineComparison {
    pub(super) fn new(
        path: &std::path::Path,
        mut baseline: baseline::Baseline,
        families: &[nose_detect::RefactorFamily],
    ) -> Result<Self> {
        let mut sources = baseline::SourceDigests::default();
        follow_renamed_files(&mut baseline, families, &mut sources);
        follow_moved_source(&mut baseline, families, &mut sources);
        let indexes = BaselineIndexes::build(&baseline.entries);
        let mut unchanged_source = UnchangedSource::of(&baseline);
        let mut statuses = HashMap::new();
        let mut suppressed_keys = HashSet::new();
        let mut matched_baseline = HashSet::new();

        for family in families {
            let key = baseline::family_key(family);
            let members = baseline::accepted_members(family, &mut sources)?;
            let member_count = members.len();

            let (accepted_member_count, exact_member_matches) =
                accepted_member_matches(&indexes, &members);
            if accepted_member_count == member_count && member_count > 0 {
                suppressed_keys.insert(key);
                let same =
                    |entry: &&usize| same_accepted_members(&baseline.entries[**entry], &members);
                match exact_member_matches.iter().find(same) {
                    Some(&entry) => _ = matched_baseline.insert(entry),
                    None => matched_baseline.extend(exact_member_matches),
                }
                continue;
            }

            if let Some(entries) = unchanged_source.holding(family, &mut sources) {
                suppressed_keys.insert(key);
                matched_baseline.extend(entries);
                continue;
            }

            let location_matches = location_matches(&indexes, &members);
            let matches = exact_member_matches.union(&location_matches).copied();
            let matches: Vec<usize> = matches.collect();
            let matched_ids = matches.iter().map(|&entry| baseline.entries[entry].key);
            let status = family_status(accepted_member_count, member_count, matched_ids.collect());
            matched_baseline.extend(matches);
            statuses.insert(key, status);
        }

        let resolved_families = baseline.entries.len() - matched_baseline.len();
        let changed_families = statuses
            .values()
            .filter(|status| matches!(status.status, BaselineStatus::Changed))
            .count();
        let new_families = statuses.len().saturating_sub(changed_families);
        let unchanged_families = suppressed_keys.len();
        Ok(BaselineComparison {
            summary: BaselineSummary {
                path: path.display().to_string(),
                mode: "new-only",
                baseline_families: baseline.entries.len(),
                new_families,
                changed_families,
                unchanged_families,
                resolved_families,
            },
            statuses,
            suppressed_keys,
            other_version: other_version(baseline.written_by.as_deref()),
            other_settings: Vec::new(),
        })
    }
}

fn other_version(written_by: Option<&str>) -> Option<String> {
    match written_by {
        Some(env!("CARGO_PKG_VERSION")) => None,
        Some(version) => Some(format!("nose {version}")),
        None => Some("an older version of nose".to_owned()),
    }
}

fn accepted_member_matches(
    indexes: &BaselineIndexes,
    members: &[baseline::AcceptedMember],
) -> (usize, HashSet<usize>) {
    let mut matches = HashSet::new();
    let mut count = 0usize;
    for member in members {
        if let Some(ids) = indexes.accepted_by_member.get(member) {
            count += 1;
            matches.extend(ids.iter().copied());
        }
    }
    (count, matches)
}

fn location_matches(
    indexes: &BaselineIndexes,
    members: &[baseline::AcceptedMember],
) -> HashSet<usize> {
    let mut matches = HashSet::new();
    for member in members {
        if let Some(ids) = indexes.accepted_by_location.get(&member.key) {
            matches.extend(ids.iter().copied());
        }
    }
    matches
}

fn family_status(
    accepted_member_count: usize,
    member_count: usize,
    mut matched_baseline_ids: Vec<u64>,
) -> BaselineFamilyStatus {
    if !matched_baseline_ids.is_empty() {
        matched_baseline_ids.sort_unstable();
        matched_baseline_ids.dedup();
        return BaselineFamilyStatus {
            status: BaselineStatus::Changed,
            baseline_match: if accepted_member_count > 0 {
                BaselineMatch::PartialMembers
            } else {
                BaselineMatch::MemberLocations
            },
            matched_baseline_ids,
            accepted_member_count,
            new_member_count: member_count.saturating_sub(accepted_member_count),
        };
    }
    BaselineFamilyStatus {
        status: BaselineStatus::New,
        baseline_match: BaselineMatch::None,
        matched_baseline_ids: Vec::new(),
        accepted_member_count: 0,
        new_member_count: member_count,
    }
}

fn same_accepted_members(
    entry: &baseline::BaselineEntry,
    members: &[baseline::AcceptedMember],
) -> bool {
    if entry.members.len() != members.len() {
        return false;
    }
    let accepted: HashSet<&baseline::AcceptedMember> = entry.members.iter().collect();
    members.iter().all(|member| accepted.contains(member))
}
