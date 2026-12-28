//! The calls of a loop, and calls that nothing shows.

use super::*;
use crate::value_graph::control::returns::PATH_COND_FORMULA_THRESHOLD;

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
        let mut used: Vec<ValueId> = past.iter().map(|call| call.value).collect();
        // Each use says in which order its own calls run.
        let mut uses: Vec<Vec<(u32, ValueId)>> = past
            .into_iter()
            .map(|call| vec![(call.order, call.value)])
            .collect();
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
            let in_place: Vec<_> = in_place.map(|(call, _)| call).collect();
            for call in &in_place {
                self.note_calls(&[call.value], &call.conditions);
            }
            let in_place: Vec<_> = in_place.iter().map(|it| (it.order, it.value)).collect();
            used.extend(in_place.iter().map(|&(_, value)| value));
            uses.push(in_place);
            inside = keep_unplaced(inside, &placed);
        }
        self.mark_calls(inside);
        self.mark_order_of_uses(uses);
        self.note_calls(&used, &[]);
        let used = used.into_iter().map(|call| (call, Vec::new())).collect();
        self.hold_past_calls(used, depth.saturating_sub(1), true);
    }

    /// `s = s + f(x); n = n + g(x)` does not call the same as with the statements swapped, and
    /// neither variable says so.
    fn mark_order_of_uses(&mut self, uses: Vec<Vec<(u32, ValueId)>>) {
        let mut calls: Vec<(u32, usize, ValueId)> = Vec::new();
        for (at, of_one) in uses.into_iter().enumerate() {
            for (order, value) in of_one {
                if !self.makes_collection(value) {
                    calls.push((order, at, value));
                }
            }
        }
        if calls.iter().all(|call| call.1 == calls[0].1) {
            return;
        }
        calls.sort_unstable();
        calls.dedup_by_key(|call| call.2);
        let calls = calls.into_iter().map(|call| call.2);
        let mut in_order = vec![self.sentinel_const(sentinel::CALL_ORDER)];
        in_order.extend(calls);
        let marker = self.mk(ValOp::Call(0), in_order);
        self.calls.markers.push(marker);
    }

    /// `test`, evaluated since `from`, decides which code runs next. Returns the calls in it, each
    /// with the conditions in `test` that it runs under.
    pub(in crate::value_graph) fn test_calls(
        &mut self,
        from: CallPoint,
        test: ValueId,
    ) -> Vec<(ValueId, Vec<ValueId>)> {
        let mut calls = self.use_calls(test);
        let made = self.calls.made.get(from.made..).unwrap_or_default();
        calls.extend(self.shown_of(test, made.iter().map(|&(_, value)| value)));
        // Calls with one value wait for their next use as one.
        let mut seen = FxHashSet::default();
        calls.retain(|&call| seen.insert(call));
        let within = self.conditions_within(test, &calls);
        let with_conditions = |call| (call, within.get(&call).cloned().unwrap_or_default());
        let calls: Vec<_> = calls.into_iter().map(with_conditions).collect();
        for (call, within) in &calls {
            self.note_calls(&[*call], within);
        }
        calls
    }

    /// The same for what can fail in `expr`, whose value is `test`.
    pub(in crate::value_graph) fn test_failures(
        &mut self,
        expr: NodeId,
        test: ValueId,
        env: &FxHashMap<u32, ValueId>,
    ) {
        let failing = self.failures(expr, env);
        let within = self.conditions_within(test, &failing);
        for value in failing {
            self.note_calls(&[value], within.get(&value).map_or(&[], |it| it));
        }
    }

    /// Note `calls`, which run only when the path is taken and `within` holds.
    fn note_calls(&mut self, calls: &[ValueId], within: &[ValueId]) {
        if calls.is_empty() {
            return;
        }
        let around = [&self.path[..], &self.calls.loops[..], within];
        let around = self.calls.paths.add(around.into_iter().flatten().copied());
        for &value in calls {
            self.calls.tested.push(TestedCall {
                value,
                position: self.effect_slot,
                around,
            });
        }
    }

    /// After an `if` without effects: its condition ran before what follows.
    pub(in crate::value_graph) fn hold_tested_calls(
        &mut self,
        calls: Vec<(ValueId, Vec<ValueId>)>,
    ) {
        self.hold_past_calls(calls, self.loop_depth, false);
    }

    /// The calls in the condition of a loop that ends here, which has no other place for them.
    pub(in crate::value_graph) fn hold_condition_calls(&mut self, from: CallPoint, test: ValueId) {
        let calls = self.test_calls(from, test);
        self.hold_past_calls(calls, self.loop_depth.saturating_sub(1), true);
    }

    pub(in crate::value_graph) fn enter_loop_calls(&mut self, ran: Option<ValueId>) {
        let ran = ran.unwrap_or_else(|| self.sentinel_const(sentinel::BOTTOM));
        self.calls.loops.push(ran);
    }

    /// `value`, which belongs to the innermost loop, with what decides whether the bodies of the
    /// loops around it run.
    pub(in crate::value_graph) fn in_current_loops(&mut self, mut value: ValueId) -> ValueId {
        for at in (0..self.calls.loops.len()).rev() {
            let ran = self.calls.loops[at];
            if self.shown_of(value, std::iter::once(ran)).is_empty() {
                value = self.guarded_by(Some(ran), value);
            }
        }
        value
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

    fn hold_past_calls(
        &mut self,
        calls: Vec<(ValueId, Vec<ValueId>)>,
        loop_depth: u32,
        repeated: bool,
    ) {
        if calls.is_empty() {
            return;
        }
        self.settle_oldest_calls();
        let guard = self.path_cond();
        let loops: Rc<[ValueId]> = self.calls.loops[..].into();
        for (value, within) in calls {
            let conditions = self.conjuncts(&[&self.path[..], &within].concat()).into();
            let guard = self.all_of(guard, &within);
            let made = self.calls.made.iter().rposition(|call| call.1 == value);
            let order = made.map_or(0, |at| self.call_order(at));
            self.calls.held += 1;
            self.calls.waiting.push(WaitingCall {
                number: self.calls.held,
                value,
                position: self.effect_slot,
                order,
                guard,
                conditions,
                loop_depth,
                loops: loops.clone(),
                in_past_loop: true,
                repeated,
                fails: false,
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

    /// The code ends here, so nothing comes after the loops but calls whose values are used here.
    pub(in crate::value_graph) fn forget_past_loops(&mut self) {
        if !self.calls.waiting.iter().any(|call| call.in_past_loop) {
            return;
        }
        let mut last = self.calls.made.len();
        while last > 0 && self.makes_collection(self.calls.made[last - 1].0) {
            last -= 1;
        }
        let last = last.checked_sub(1).map_or(0, |at| self.call_order(at));
        self.calls
            .waiting
            .retain(|call| !call.in_past_loop || call.order < last);
    }

    /// `break` after calls that can have an effect: which of two loops with the same test it leaves.
    pub(in crate::value_graph) fn after_calls(&mut self, value: ValueId) -> ValueId {
        let calls = self.calls_so_far();
        if calls < 2 {
            return value;
        }
        self.call_marker(sentinel::CALL_ORDER, value, calls)
    }

    /// A call whose result decides nothing, as in `if f() { x = 1 }` with an `x` that nobody
    /// reads, still runs.
    /// The sinks from `since` on are those of the function.
    pub(in crate::value_graph) fn mark_lost_calls(&mut self, since: usize) {
        let tested = std::mem::take(&mut self.calls.tested);
        if tested.is_empty() && self.calls.operands.is_empty() {
            return;
        }
        let mut shown = FxHashSet::default();
        let sinks = self.sinks[since..].iter().map(|sink| sink.value).collect();
        self.add_values(sinks, &mut shown);
        // The other markers do not say in which loops and branches a call runs.
        let markers = self.calls.markers.clone();
        for call in tested {
            // Another call with the same value would show for this one.
            let is_only = self
                .calls
                .counts
                .get(&call.value)
                .is_none_or(|&count| count < 2);
            if is_only && shown.contains(&call.value) || self.makes_collection(call.value) {
                continue;
            }
            let marker = self.call_marker(sentinel::CALL_LOST, call.value, call.position);
            let around = self.calls.paths.conditions(call.around);
            let around = self.conjuncts(&around);
            let marker = self.marked_with(marker, &around);
            self.calls.markers.push(marker);
            self.add_values(vec![marker], &mut shown);
        }
        self.add_values(markers, &mut shown);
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
        let kind = self.sentinel_const(sentinel::CALL_LOST);
        let all = (around.len() >= PATH_COND_FORMULA_THRESHOLD).then(|| self.compact_all(around));
        for &condition in all.as_ref().map_or(around, std::slice::from_ref) {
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
        self.shown_outside(value, targets, &FxHashSet::default())
    }

    /// Those of `targets` that `value` shows, other than in a value of `hidden`.
    pub(in crate::value_graph) fn shown_outside(
        &self,
        value: ValueId,
        targets: impl Iterator<Item = ValueId> + Clone,
        hidden: &FxHashSet<ValueId>,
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
            if hidden.contains(&v) {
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
