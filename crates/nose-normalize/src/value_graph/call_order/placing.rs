//! Where the calls whose results wait in variables get their markers.

use super::*;

impl Builder<'_> {
    /// The function can end here, or something else observable happens: a held call that it does
    /// not use ran before it.
    pub(in crate::value_graph) fn settle_calls(&mut self, used_by: Option<ValueId>) {
        if let Some(value) = used_by {
            self.use_calls(value);
        }
        let waiting = std::mem::take(&mut self.calls.waiting);
        self.mark_calls(waiting);
    }

    /// At the end of a unit: a call is used by a sink pushed since `from`, or marked.
    pub(in crate::value_graph) fn finish_calls(&mut self, from: usize) {
        for at in from..self.sinks.len() {
            self.use_calls(self.sinks[at].value);
        }
        self.forget_past_loops();
        self.settle_calls(None);
        self.mark_lost_calls(0);
    }

    /// A class does the same as another one if each of its methods does, so what the calls of the
    /// method number `position` say counts for the class as well.
    pub(in crate::value_graph) fn keep_method_markers(
        &mut self,
        method: CallHistory,
        position: usize,
    ) {
        for marker in method.markers {
            let marker = self.call_marker(sentinel::CALL_ORDER, marker, position as u32);
            self.calls.markers.push(marker);
        }
    }

    pub(super) fn mark_calls(&mut self, mut waiting: Vec<WaitingCall>) {
        // `f(x)` inside a marked `g(f(x))` needs no marker of its own.
        while let Some(last) = waiting.pop() {
            if self.makes_collection(last.value) {
                continue;
            }
            let marker = self.call_marker(sentinel::CALL_ORDER, last.value, last.position);
            let marker = if last.order == 0 {
                marker
            } else {
                self.call_marker(sentinel::CALL_ORDER, marker, last.order)
            };
            let marker = match last.repeated {
                true => self.call_marker(sentinel::CALL_AGAIN, marker, 0),
                false => marker,
            };
            let marker = self.guarded_by(last.guard, marker);
            let marker = self.marked_with(marker, &last.loops);
            self.calls.markers.push(marker);
            if waiting.is_empty() {
                break;
            }
            let conditions = last.conditions.to_vec();
            let placed = self.calls_in_place(last.value, conditions, last.loop_depth, &waiting);
            waiting = keep_unplaced(waiting, &placed);
        }
    }

    /// The calls that ran after the first of `waiting`, by value, with their places.
    pub(super) fn orders_since(&mut self, waiting: &[WaitingCall]) -> FxHashMap<ValueId, u32> {
        let mut orders = FxHashMap::default();
        let first = waiting.iter().map(|call| call.order).min().unwrap_or(0);
        for at in (0..self.calls.made.len()).rev() {
            let order = self.call_order(at);
            if order < first {
                break;
            }
            orders.insert(self.calls.made[at].1, 2 * order + 1);
        }
        // What can fail comes between two calls.
        let place = |call: &WaitingCall| 2 * call.order + u32::from(!call.fails);
        orders.extend(waiting.iter().map(|call| (call.value, place(call))));
        orders
    }

    /// Which of `waiting` run exactly when `value` is evaluated under `conditions`.
    pub(super) fn calls_in_place(
        &mut self,
        value: ValueId,
        conditions: Vec<ValueId>,
        loop_depth: u32,
        waiting: &[WaitingCall],
    ) -> Vec<bool> {
        let mut placed = vec![false; waiting.len()];
        let Some(floor) = waiting.iter().map(|call| call.value).min() else {
            return placed;
        };
        // Arguments precede their parent, so no call is reachable below the first one.
        if value < floor {
            return placed;
        }
        let orders = self.orders_since(waiting);
        let now = 2 * self.calls_so_far();
        // The calls in `value`, the last one to be evaluated first.
        let mut evaluated: Vec<(ValueId, u32)> = Vec::new();
        let mut by_value: Vec<(ValueId, usize)> = waiting
            .iter()
            .enumerate()
            .map(|(at, call)| (call.value, at))
            .collect();
        by_value.sort_unstable();
        let mut paths = vec![Conditions {
            around: None,
            added: conditions,
        }];
        let mut seen = FxHashSet::with_capacity_and_hasher(32, Default::default());
        // A node, the conditions it is evaluated under, and whether that is once per element.
        let mut stack = vec![(value, 0, false)];
        while let Some(step) = stack.pop() {
            let (v, at, repeated) = step;
            if v < floor || !seen.insert(step) {
                continue;
            }
            if seen.len() > PLACE_BUDGET {
                break;
            }
            if !repeated {
                let order = orders.get(&v).copied();
                // What fails here and was in no variable comes after all that is held.
                let order = order.or_else(|| self.is_failing_operation(v).then_some(now));
                evaluated.extend(order.map(|order| (v, order)));
                let first = by_value.partition_point(|&(value, _)| value < v);
                let held = by_value[first..].iter().take_while(|it| it.0 == v);
                for &(_, index) in held {
                    let call = &waiting[index];
                    placed[index] |= call.loop_depth == loop_depth
                        && are_conditions(&paths, at, &call.conditions);
                }
            }
            let node = &self.nodes[v as usize];
            let (op, args) = (node.op.clone(), node.args.clone());
            match (op, args.as_slice()) {
                (ValOp::Elem(_) | ValOp::Idx(_), [source, ..]) => {
                    stack.push((*source, at, false));
                }
                (ValOp::Phi, &[test, when_true, when_false]) => {
                    stack.push((test, at, repeated));
                    let otherwise = self.mk(ValOp::Un(Op::Not as u32), vec![test]);
                    for (arm, test) in [(when_true, test), (when_false, otherwise)] {
                        let inside = self.with_condition(&mut paths, at, test);
                        stack.push((arm, inside, repeated));
                    }
                }
                (ValOp::Bin(op), &[left, right]) if op == Op::And as u32 || op == Op::Or as u32 => {
                    stack.push((left, at, repeated));
                    let reached = if op == Op::And as u32 {
                        left
                    } else {
                        self.mk(ValOp::Un(Op::Not as u32), vec![left])
                    };
                    let inside = self.with_condition(&mut paths, at, reached);
                    stack.push((right, inside, repeated));
                }
                // The value from before the loop, then what each iteration makes of it.
                (ValOp::Reduce(_) | ValOp::Recurrence(_), &[seed, step]) => {
                    stack.push((seed, at, repeated));
                    stack.push((step, at, true));
                }
                (
                    ValOp::Hof(_)
                    | ValOp::Reduce(_)
                    | ValOp::Lambda(_)
                    | ValOp::Opaque(SOURCE_INDEPENDENT_MAP_TAG),
                    args,
                ) => {
                    stack.extend(args.iter().map(|&arg| (arg, at, true)));
                }
                (_, args) => stack.extend(args.iter().map(|&arg| (arg, at, repeated))),
            }
        }
        let evaluated_orders = refuse_swapped(evaluated, &by_value, &mut placed);
        // `y = a / b; x = f(); return y + g()` fails before the call of `f`.
        if waiting
            .iter()
            .zip(&placed)
            .any(|(call, &placed)| placed && call.fails)
        {
            let so_far = self.calls_so_far();
            for (call, placed) in waiting.iter().zip(&mut placed) {
                let own = evaluated_orders
                    .iter()
                    .filter(|&&order| order > 2 * call.order)
                    .count();
                *placed &= !call.fails || so_far - call.order <= own as u32;
            }
        }
        placed
    }

    /// The place in `paths` of the conditions `paths[around]` and `condition`.
    fn with_condition(
        &self,
        paths: &mut Vec<Conditions>,
        around: usize,
        condition: ValueId,
    ) -> usize {
        let mut added = self.conjuncts(&[condition]);
        // `a && f(a && g(..))` meets the same condition over and over. A list of many conditions
        // says the same with one of them twice.
        let mut known = Some(around);
        for _ in 0..8 {
            let Some(path) = known.map(|at| &paths[at]) else {
                break;
            };
            added.retain(|it| !path.added.contains(it));
            known = path.around;
        }
        if added.is_empty() {
            return around;
        }
        let around = Some(around);
        paths.push(Conditions { around, added });
        paths.len() - 1
    }

    /// The set of conditions that hold on `path`, with `a and b` taken apart.
    pub(super) fn conjuncts(&self, path: &[ValueId]) -> Vec<ValueId> {
        let mut stack = path.to_vec();
        let mut out = Vec::new();
        while let Some(v) = stack.pop() {
            match &self.nodes[v as usize] {
                ValNode {
                    op: ValOp::Bin(op),
                    args,
                } if *op == Op::And as u32 => stack.extend(args.iter().copied()),
                _ => out.push(v),
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

pub(super) fn keep_unplaced(waiting: Vec<WaitingCall>, placed: &[bool]) -> Vec<WaitingCall> {
    let calls = waiting.into_iter().zip(placed);
    calls
        .filter_map(|(call, &placed)| (!placed).then_some(call))
        .collect()
}

/// Unmark the calls that `evaluated`, whose last call comes first, runs in another order than they
/// were made: `b = h(x); a = g(x); return f(a, b)` is not `f(g(x), h(x))`. Returns the places of
/// the calls.
fn refuse_swapped(
    evaluated: Vec<(ValueId, u32)>,
    by_value: &[(ValueId, usize)],
    placed: &mut [bool],
) -> FxHashSet<u32> {
    let orders = evaluated.iter().map(|&(_, order)| order);
    let orders = orders.filter(|order| order % 2 == 1).collect();
    let mut latest = 0;
    for (value, order) in evaluated.into_iter().rev() {
        if order < latest {
            let first = by_value.partition_point(|&(other, _)| other < value);
            let held = by_value[first..].iter().take_while(|it| it.0 == value);
            held.for_each(|&(_, index)| placed[index] = false);
        }
        latest = latest.max(order);
    }
    orders
}
