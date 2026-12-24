//! `break` and `continue`: the part of an iteration they skip.

use super::super::*;

/// One `break` or `continue` of the loop body being processed.
pub(in crate::value_graph) struct IterationExit {
    /// The branch conditions around it, innermost first, up to the statement being processed.
    conditions: Vec<ValueId>,
    /// The loop's carried variables at that point.
    values: Vec<(u32, ValueId)>,
}

impl<'a> Builder<'a> {
    pub(super) fn record_iteration_exit(&mut self, env: &FxHashMap<u32, ValueId>) {
        let Some(scope) = self.loop_recurrence.as_mut() else {
            return;
        };
        let mut values: Vec<(u32, ValueId)> = scope
            .loop_values
            .keys()
            .filter_map(|cid| Some((*cid, *env.get(cid)?)))
            .collect();
        values.sort_unstable();
        scope.exits.push(IterationExit {
            conditions: Vec::new(),
            values,
        });
    }

    pub(super) fn iteration_exit_count(&self) -> usize {
        self.loop_recurrence
            .as_ref()
            .map_or(0, |scope| scope.exits.len())
    }

    /// The exits recorded since `first` were inside a branch taken under `condition`.
    pub(super) fn exits_happen_under(&mut self, first: usize, condition: ValueId) {
        if let Some(scope) = self.loop_recurrence.as_mut() {
            for exit in &mut scope.exits[first..] {
                exit.conditions.push(condition);
            }
        }
    }

    /// Narrow the path to the code that runs when no exit recorded since `first` was taken.
    /// False when there is no such code.
    pub(super) fn narrow_path_past_exits(&mut self, first: usize) -> bool {
        for nth in first..self.iteration_exit_count() {
            let conditions = match self.loop_recurrence.as_ref() {
                Some(scope) => scope.exits[nth].conditions.clone(),
                None => return true,
            };
            let Some(taken) = self.exit_condition(conditions) else {
                return false;
            };
            let passed = self.mk(ValOp::Un(Op::Not as u32), vec![taken]);
            self.path.push(passed);
        }
        true
    }

    /// The carried variables at the end of an iteration: an exit keeps the values it left
    /// with. Otherwise `if x == t: break; s += x` equals `s += x; if x == t: break`.
    ///
    /// Earlier exits win, so a later one needs no "and no earlier exit" condition. That makes
    /// a guard clause equal the `if`/`else` it stands for.
    pub(super) fn join_iteration_exits(
        &mut self,
        exits: Vec<IterationExit>,
        env: &mut FxHashMap<u32, ValueId>,
    ) {
        for exit in exits.into_iter().rev() {
            let taken = self.exit_condition(exit.conditions);
            for (cid, left_with) in exit.values {
                let value = match (taken, env.get(&cid)) {
                    (Some(taken), Some(&stayed)) if stayed != left_with => {
                        self.mk(ValOp::Phi, vec![taken, left_with, stayed])
                    }
                    _ => left_with,
                };
                env.insert(cid, value);
            }
        }
    }

    /// The conjunction of an exit's conditions, or `None` for an unconditional exit.
    fn exit_condition(&mut self, conditions: Vec<ValueId>) -> Option<ValueId> {
        let base = self.path.len();
        self.path.extend(conditions.into_iter().rev());
        let condition = self.path_cond_from(base);
        self.path.truncate(base);
        condition
    }
}
