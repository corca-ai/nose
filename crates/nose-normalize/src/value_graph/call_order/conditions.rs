//! The conditions a node is evaluated under.

use super::*;

/// Whether the conditions of `paths[at]` are exactly `wanted`, which is sorted.
pub(super) fn are_conditions(paths: &[Conditions], at: usize, wanted: &[ValueId]) -> bool {
    let mut met = Vec::new();
    let mut next = Some(at);
    while let Some(at) = next {
        // The outermost list has no condition twice and can be long.
        if paths[at].added.len() > wanted.len() {
            return false;
        }
        if paths[at].around.is_none() && met.is_empty() {
            return paths[at].added == wanted;
        }
        for condition in &paths[at].added {
            if wanted.binary_search(condition).is_err() {
                return false;
            }
            met.push(*condition);
        }
        next = paths[at].around;
    }
    met.sort_unstable();
    met.dedup();
    met.len() == wanted.len()
}
