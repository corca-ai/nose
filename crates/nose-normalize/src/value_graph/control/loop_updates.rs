//! Sinks for loop-carried updates that only the loop itself observes.

use super::super::*;

/// One loop-carried variable after its body was processed: its previous-iteration
/// placeholder, its pre-loop seed, and its value on loop exit.
pub(in crate::value_graph) struct CarriedUpdate {
    /// The loop guard names the variable. The guard is evaluated against the pre-loop
    /// environment, so it holds the seed and not the placeholder.
    pub(in crate::value_graph) in_guard: bool,
    pub(in crate::value_graph) placeholder: ValueId,
    pub(in crate::value_graph) seed: Option<ValueId>,
    pub(in crate::value_graph) value: ValueId,
}

impl<'a> Builder<'a> {
    /// A carried variable reaches the loop's guards, effects, and other carried values only
    /// as its `Loop` placeholder; its update reaches the fingerprint only when the variable
    /// is read after the loop. Without a sink of its own, `node = node.next` equalled
    /// `node = node.prev`, and a binary search equalled the one with its bounds swapped.
    ///
    /// Emit one `Cond` sink per variable the loop still reads. The update is iteration
    /// mechanics, like the loop guard: a containment match must find it too, and a pure
    /// inline keeps it. A variable only its own update reads is a plain accumulator or a dead
    /// store, so it stays silent and reductions keep converging.
    pub(super) fn emit_live_loop_updates(
        &mut self,
        updates: &[CarriedUpdate],
        tested: &FxHashSet<ValueId>,
        entry_sinks: usize,
        builders: &[BuilderCandidate],
        env: &FxHashMap<u32, ValueId>,
    ) {
        let Some(floor) = updates.iter().map(|update| update.placeholder).min() else {
            return;
        };
        let observed = self.sinks[entry_sinks..]
            .iter()
            .map(|sink| sink.value)
            .chain(
                builders
                    .iter()
                    .filter_map(|builder| env.get(&builder.cid).copied()),
            )
            .chain(
                self.building
                    .values()
                    .flatten()
                    .flat_map(|&(contribution, guard)| [Some(contribution), guard])
                    .flatten(),
            )
            .chain(self.field_env.values().copied())
            .collect();
        let mut live = self.placeholders_read_by(observed, floor);
        for update in updates {
            let mut read = self.placeholders_read_by(vec![update.value], floor);
            read.remove(&update.placeholder);
            live.extend(read);
        }
        for update in updates {
            if !update.in_guard && !live.contains(&update.placeholder) {
                continue;
            }
            let marker = self.sentinel_const(sentinel::LOOP_UPDATE);
            let seed = update
                .seed
                .unwrap_or_else(|| self.sentinel_const(sentinel::BOTTOM));
            let value = self.countdown_step(update, seed).unwrap_or(update.value);
            let mut args = vec![marker, update.placeholder, seed, value];
            if !update.in_guard && tested.contains(&seed) {
                // `while (n)` after `p = n`: the test reads the same as `while (p)`.
                args.push(self.sentinel_const(sentinel::BOTTOM));
            }
            let value = self.mk(ValOp::Call(0), args);
            self.sinks.push(Sink::new(SinkKind::Cond, value));
        }
    }

    /// What the variables of the loop's guard hold before the loop, and what that is made of.
    pub(super) fn tested_values(
        &self,
        guard: &FxHashSet<u32>,
        env: &FxHashMap<u32, ValueId>,
    ) -> FxHashSet<ValueId> {
        let mut tested = FxHashSet::default();
        let mut stack: Vec<ValueId> = guard.iter().filter_map(|c| env.get(c).copied()).collect();
        while let Some(value) = stack.pop() {
            if tested.insert(value) {
                stack.extend(self.nodes[value as usize].args.iter().copied());
            }
        }
        tested
    }

    /// `n = n - 1` in the form languages without `Sub` nodes already build, the fold
    /// `n = n + (-1)`. Only for a number: on a JS string `-` coerces and `+` concatenates.
    fn countdown_step(&mut self, update: &CarriedUpdate, seed: ValueId) -> Option<ValueId> {
        let (op, left, step) = self.bin_op_args(update.value)?;
        if op != Op::Sub as u32
            || left != update.placeholder
            || !self.proven_numeric(seed)
            || !matches!(
                self.nodes[step as usize].op,
                ValOp::Const {
                    kind: ConstKind::Int,
                    ..
                }
            )
        {
            return None;
        }
        let step = self.mk(ValOp::Un(Op::Neg as u32), vec![step]);
        Some(self.mk(ValOp::Reduce(Op::Add as u32), vec![seed, step]))
    }

    /// `Loop` nodes reachable from `roots`. Arguments precede their parent, so nothing below
    /// `floor` (the first placeholder of this loop) can reach one of its own.
    fn placeholders_read_by(&self, roots: Vec<ValueId>, floor: ValueId) -> FxHashSet<ValueId> {
        let mut found = FxHashSet::default();
        let mut seen = FxHashSet::default();
        let mut stack = roots;
        while let Some(v) = stack.pop() {
            if v < floor || !seen.insert(v) {
                continue;
            }
            let node = &self.nodes[v as usize];
            match node.op {
                ValOp::Loop(_) => {
                    found.insert(v);
                }
                ValOp::Recurrence(key) => {
                    stack.extend(self.recurrence_updates.get(&key).copied());
                }
                _ => {}
            }
            stack.extend(node.args.iter().copied());
        }
        found
    }
}

/// The variables a conditional loop's guard names.
pub(super) fn guard_variables(il: &Il, kind: LoopKind, kids: &[NodeId]) -> FxHashSet<u32> {
    match (kind, kids) {
        (LoopKind::ForEach, _) | (_, [] | [_]) => FxHashSet::default(),
        (_, [guard, ..]) => mentioned_cids(il, *guard),
    }
}
