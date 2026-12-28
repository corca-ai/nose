//! Lists of conditions of which most start like the one before.
use super::ValueId;

/// The last entry of a list, plus one, or zero for the empty list.
pub(super) type PathId = u32;

/// After `if a { return } if b { return }` and so on, each statement runs under one condition more
/// than the one before. To keep each list by itself takes memory that grows with their square.
#[derive(Default)]
pub(super) struct Paths {
    /// Each condition with the list before it.
    entries: Vec<(ValueId, PathId)>,
    /// The list that was added last, with the number of each of its parts.
    last: Vec<(ValueId, PathId)>,
}

impl Paths {
    pub(super) fn add(&mut self, conditions: impl Iterator<Item = ValueId>) -> PathId {
        let mut length = 0;
        for condition in conditions {
            if self
                .last
                .get(length)
                .is_none_or(|&(known, _)| known != condition)
            {
                self.last.truncate(length);
                let before = self.last.last().map_or(0, |&(_, id)| id);
                self.entries.push((condition, before));
                self.last.push((condition, self.entries.len() as PathId));
            }
            length += 1;
        }
        self.last.truncate(length);
        self.last.last().map_or(0, |&(_, id)| id)
    }

    /// The conditions of a list, the last one first.
    pub(super) fn conditions(&self, path: PathId) -> Vec<ValueId> {
        let entry = |id: PathId| self.entries.get((id as usize).checked_sub(1)?).copied();
        let entries = std::iter::successors(entry(path), |&(_, before)| entry(before));
        entries.map(|(condition, _)| condition).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_share_their_start_and_stay_apart() {
        let mut paths = Paths::default();
        let lists: [&[ValueId]; 6] = [&[1, 2], &[1, 2, 3], &[1], &[1, 4], &[], &[1, 2, 3]];
        let ids = lists.map(|list| paths.add(list.iter().copied()));
        for (list, id) in lists.iter().zip(ids) {
            let mut found = paths.conditions(id);
            found.reverse();
            assert_eq!(found, *list);
        }
        assert_eq!(ids[4], 0);
        assert!(paths.entries.len() < lists.concat().len());
    }
}
