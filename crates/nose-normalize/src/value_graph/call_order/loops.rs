//! The calls of a loop, and calls that nothing shows.

use super::*;

impl Builder<'_> {
    /// At the end of a loop body: a call held inside it is used by what the iteration leaves
    /// behind, or marked. One that is used waits for what happens after the loop.
    pub(in crate::value_graph) fn settle_loop_calls(
        &mut self,
        carried: &[u32],
        env: &FxHashMap<u32, ValueId>,
    ) {
        let depth = self.loop_depth;
        let waiting = std::mem::take(&mut self.calls.waiting);
        let (inside, outside) = waiting
            .into_iter()
            .partition::<Vec<_>, _>(|call| call.loop_depth == depth);
        self.calls.waiting = outside;
        let (past, mut inside) = inside
            .into_iter()
            .partition::<Vec<_>, _>(|call| call.in_past_loop);
        let mut used: Vec<ValueId> = past.into_iter().map(|call| call.value).collect();
        for cid in carried {
            let Some(&value) = env.get(cid) else {
                continue;
            };
            // The variable that holds the call is not a use of it.
            if inside.is_empty() || inside.iter().any(|call| call.value == value) {
                continue;
            }
            let conditions = self.conjuncts(&self.path);
            let placed = self.calls_in_place(value, conditions, depth, &inside);
            let in_place = inside.iter().zip(&placed).filter(|(_, &placed)| placed);
            used.extend(in_place.map(|(call, _)| call.value));
            inside = keep_unplaced(inside, &placed);
        }
        self.mark_calls(inside);
        self.note_calls(&used);
        self.hold_past_calls(&used, depth.saturating_sub(1));
    }

    /// `test`, evaluated since `from`, decides which code runs next. Returns the calls in it.
    pub(in crate::value_graph) fn test_calls(
        &mut self,
        from: CallPoint,
        test: ValueId,
    ) -> Vec<ValueId> {
        let mut calls = self.use_calls(test);
        let made = self.calls.made.get(from.made..).unwrap_or_default();
        calls.extend(self.shown_of(test, made.iter().map(|&(_, value)| value)));
        self.note_calls(&calls);
        calls
    }

    fn note_calls(&mut self, calls: &[ValueId]) {
        for &value in calls {
            let around = [&self.path[..], &self.calls.loops[..]].concat();
            self.calls.tested.push(TestedCall {
                value,
                position: self.effect_slot,
                around,
            });
        }
    }

    /// After an `if` without effects: its condition ran before what follows.
    pub(in crate::value_graph) fn hold_tested_calls(&mut self, calls: &[ValueId]) {
        self.hold_past_calls(calls, self.loop_depth);
    }

    /// The calls in the condition of a loop that ends here, which has no other place for them.
    pub(in crate::value_graph) fn hold_condition_calls(&mut self, from: CallPoint, test: ValueId) {
        let calls = self.test_calls(from, test);
        self.hold_past_calls(&calls, self.loop_depth.saturating_sub(1));
    }

    pub(in crate::value_graph) fn enter_loop_calls(&mut self, ran: Option<ValueId>) {
        let ran = ran.unwrap_or_else(|| self.sentinel_const(sentinel::BOTTOM));
        self.calls.loops.push(ran);
    }

    pub(in crate::value_graph) fn leave_loop_calls(&mut self) {
        self.calls.loops.pop();
    }

    pub(in crate::value_graph) fn calls_made_since(
        &self,
        from: CallPoint,
    ) -> impl Iterator<Item = ValueId> + '_ {
        let calls = self.calls.made.get(from.made..).unwrap_or_default();
        calls.iter().map(|&(_, value)| value)
    }

    fn hold_past_calls(&mut self, calls: &[ValueId], loop_depth: u32) {
        if calls.is_empty() {
            return;
        }
        let guard = self.path_cond();
        let conditions = self.conjuncts(&self.path);
        for &value in calls {
            self.calls.held += 1;
            self.calls.waiting.push(WaitingCall {
                number: self.calls.held,
                value,
                position: self.effect_slot,
                order: 0,
                guard,
                conditions: conditions.clone(),
                loop_depth,
                loops: self.calls.loops.clone(),
                in_past_loop: true,
            });
        }
    }

    /// An effect with `value` happens here. A loop before it with calls ran before it, unless the
    /// effect shows what the loop made.
    pub(in crate::value_graph) fn settle_past_loops(&mut self, value: ValueId) {
        if !self.calls.waiting.iter().any(|call| call.in_past_loop) {
            return;
        }
        let shown = self.values_in(value);
        self.calls
            .waiting
            .retain(|call| !call.in_past_loop || !shown.contains(&call.value));
    }

    /// The code ends here, so nothing comes after the loops.
    pub(in crate::value_graph) fn forget_past_loops(&mut self) {
        self.calls.waiting.retain(|call| !call.in_past_loop);
    }

    /// A call whose result decides nothing, as in `if f() { x = 1 }` with an `x` that nobody
    /// reads, still runs.
    pub(super) fn mark_lost_calls(&mut self) {
        let tested = std::mem::take(&mut self.calls.tested);
        if tested.is_empty() && self.calls.operands.is_empty() {
            return;
        }
        let mut shown = FxHashSet::default();
        let mut stack: Vec<ValueId> = self.sinks.iter().map(|sink| sink.value).collect();
        stack.extend(&self.calls.markers);
        self.add_values(stack, &mut shown);
        for call in tested {
            if shown.contains(&call.value) || self.makes_collection(call.value) {
                continue;
            }
            let marker = self.call_marker(sentinel::CALL_LOST, call.value, call.position);
            let around = self.conjuncts(&call.around);
            let marker = self.marked_with(marker, &around);
            self.calls.markers.push(marker);
            self.add_values(vec![marker], &mut shown);
        }
        self.mark_call_operands(shown);
    }

    /// A call in a loop may read `placeholder`, the variable's value from the iteration before.
    pub(in crate::value_graph) fn note_call_operand(
        &mut self,
        placeholder: ValueId,
        exit: ValueId,
    ) {
        self.calls.operands.push((placeholder, exit));
    }

    /// `n = f(n)` with an `n` that nobody reads after the loop: the calls get what `n` started
    /// with and how it changed.
    fn mark_call_operands(&mut self, mut shown: FxHashSet<ValueId>) {
        let mut operands = std::mem::take(&mut self.calls.operands);
        loop {
            let waiting = operands.len();
            operands.retain(|&(placeholder, exit)| {
                if !shown.contains(&placeholder) {
                    return true;
                }
                if !shown.contains(&exit) {
                    let kind = self.sentinel_const(sentinel::LOOP_UPDATE);
                    let marker = self.mk(ValOp::Call(0), vec![kind, placeholder, exit]);
                    self.calls.markers.push(marker);
                    self.add_values(vec![marker], &mut shown);
                }
                false
            });
            if operands.len() == waiting {
                return;
            }
        }
    }

    pub(super) fn marked_with(&mut self, marker: ValueId, around: &[ValueId]) -> ValueId {
        let mut marker = marker;
        for &condition in around {
            let kind = self.sentinel_const(sentinel::CALL_LOST);
            marker = self.mk(ValOp::Call(0), vec![kind, marker, condition]);
        }
        marker
    }

    /// `value` and all values it is made from, also inside a compact recurrence.
    pub(in crate::value_graph) fn values_in(&self, value: ValueId) -> FxHashSet<ValueId> {
        let mut found = FxHashSet::default();
        self.add_values(vec![value], &mut found);
        found
    }

    /// Those of `targets` that `value` shows.
    pub(in crate::value_graph) fn shown_of(
        &self,
        value: ValueId,
        targets: impl Iterator<Item = ValueId> + Clone,
    ) -> Vec<ValueId> {
        let Some(first) = targets.clone().min() else {
            return Vec::new();
        };
        // Arguments precede their parent, unless a recurrence stands for a later value.
        let floor = if self.recurrence_updates.is_empty() {
            first
        } else {
            0
        };
        let mut seen = FxHashSet::default();
        let mut stack = vec![value];
        while let Some(v) = stack.pop() {
            if v < floor || !seen.insert(v) {
                continue;
            }
            let node = &self.nodes[v as usize];
            if let ValOp::Recurrence(key) = node.op {
                stack.extend(self.recurrence_updates.get(&key).copied());
            }
            stack.extend(&node.args);
        }
        targets.filter(|target| seen.contains(target)).collect()
    }

    fn add_values(&self, mut stack: Vec<ValueId>, found: &mut FxHashSet<ValueId>) {
        while let Some(v) = stack.pop() {
            if !found.insert(v) {
                continue;
            }
            let node = &self.nodes[v as usize];
            if let ValOp::Recurrence(key) = node.op {
                stack.extend(self.recurrence_updates.get(&key).copied());
            }
            stack.extend(&node.args);
        }
    }
}
