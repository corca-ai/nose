//! The conditions a node is evaluated under.

use super::*;

impl Builder<'_> {
    /// The conditions inside `value` under which it evaluates one of `calls`, for those that it
    /// does not always evaluate.
    pub(super) fn conditions_within(
        &mut self,
        value: ValueId,
        calls: &[ValueId],
    ) -> FxHashMap<ValueId, Vec<ValueId>> {
        let mut within = FxHashMap::default();
        let Some(&floor) = calls.iter().min() else {
            return within;
        };
        let mut seen = FxHashSet::default();
        // The parts that are always evaluated come first.
        let mut always = vec![value];
        let mut sometimes: Vec<(ValueId, Vec<ValueId>)> = Vec::new();
        while let Some((v, conditions)) = match always.pop() {
            Some(v) => Some((v, Vec::new())),
            None => sometimes.pop(),
        } {
            if v < floor || !seen.insert(v) || seen.len() > PLACE_BUDGET {
                continue;
            }
            if !conditions.is_empty() && calls.contains(&v) {
                within.insert(v, conditions.clone());
            }
            let node = &self.nodes[v as usize];
            let (op, args) = (node.op.clone(), node.args.clone());
            let (first, arms) = match (op, args.as_slice()) {
                (ValOp::Phi, &[test, when_true, when_false]) => {
                    let otherwise = self.mk(ValOp::Un(Op::Not as u32), vec![test]);
                    (test, vec![(when_true, test), (when_false, otherwise)])
                }
                (ValOp::Bin(op), &[left, right]) if op == Op::And as u32 => {
                    (left, vec![(right, left)])
                }
                (ValOp::Bin(op), &[left, right]) if op == Op::Or as u32 => {
                    let otherwise = self.mk(ValOp::Un(Op::Not as u32), vec![left]);
                    (left, vec![(right, otherwise)])
                }
                _ if conditions.is_empty() => {
                    always.extend(args);
                    continue;
                }
                _ => {
                    sometimes.extend(args.iter().map(|&arg| (arg, conditions.clone())));
                    continue;
                }
            };
            for (arm, condition) in arms {
                sometimes.push((arm, [&conditions[..], &[condition]].concat()));
            }
            match conditions.is_empty() {
                true => always.push(first),
                false => sometimes.push((first, conditions)),
            }
        }
        within
    }
}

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
