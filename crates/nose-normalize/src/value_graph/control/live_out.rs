//! Values a control-flow fragment leaves behind for the rest of its function.

use super::super::*;

impl<'a> Builder<'a> {
    /// A loop, `if` or `try` fingerprinted on its own observes only its own conditions and
    /// effects, so `keys = append(keys, e.key)` equalled `vals = append(vals, e.value)`
    /// although the function returns the result. Sink every assigned value that no other
    /// sink reaches.
    ///
    /// The rule looks at the fragment alone, not at who reads the variable later: two copies
    /// of one fragment must agree whatever surrounds them. A temporary that feeds a condition
    /// or an effect is already in the fingerprint and stays silent. So does a loop index: the
    /// loop guard fixes its final value. And so does `x` in a fragment that starts with
    /// `if (x = f())`: the condition is one value that stands for the whole assignment.
    ///
    /// A fragment without any other sink has an empty fingerprint and makes no claim; it
    /// stays that way.
    pub(super) fn sink_unobserved_assignments(&mut self, env: &FxHashMap<u32, ValueId>) {
        if self.sinks.is_empty() {
            return;
        }
        let observed = self.reachable_values();
        let mut unobserved: Vec<ValueId> = env
            .values()
            .copied()
            .filter(|&value| {
                let shown = self.shown_by_condition.get(&value);
                !observed[self.assigned_value(value) as usize]
                    && !shown.is_some_and(|&condition| observed[condition as usize])
                    && !matches!(self.nodes[value as usize].op, ValOp::Idx(_))
            })
            .collect();
        unobserved.sort_unstable();
        unobserved.dedup();
        for value in unobserved {
            self.sinks.push(Sink::new(SinkKind::Effect, value));
        }
    }

    /// The value of a variable that only one branch of an `if` on `condition` assigns. Around a
    /// fragment it may have a value from before, which stays on the other path.
    pub(super) fn assigned_on_one_path(
        &mut self,
        value: ValueId,
        condition: ValueId,
        when: bool,
    ) -> ValueId {
        if !self.is_fragment {
            return value;
        }
        let unchanged = self.sentinel_const(sentinel::BOTTOM);
        let arms = if when {
            vec![condition, value, unchanged]
        } else {
            vec![condition, unchanged, value]
        };
        self.mk(ValOp::Phi, arms)
    }

    /// `value` without the conditions from [`Self::assigned_on_one_path`].
    fn assigned_value(&self, mut value: ValueId) -> ValueId {
        while let ValNode {
            op: ValOp::Phi,
            args,
        } = &self.nodes[value as usize]
        {
            match args[..] {
                [_, assigned, other] if self.is_bottom_value(other) => value = assigned,
                [_, other, assigned] if self.is_bottom_value(other) => value = assigned,
                _ => break,
            }
        }
        value
    }
}
