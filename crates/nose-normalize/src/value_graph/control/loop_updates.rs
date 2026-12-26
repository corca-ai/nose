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
    /// What the variable holds after the loop.
    pub(in crate::value_graph) exit: ValueId,
}

/// What the guard of a loop reads before the first iteration.
#[derive(Default)]
pub(super) struct Tested {
    /// The values of its variables and literals, and what those are made of.
    values: FxHashSet<ValueId>,
    /// Values that several of its variables and literals have.
    shared: FxHashSet<ValueId>,
    /// The hash of the guard.
    guard: u64,
}

impl<'a> Builder<'a> {
    /// Give each carried variable a value that stands for what it holds from the iteration
    /// before. A variable that only its own updates read has no part in the numbering, so the
    /// others keep their numbers without it.
    pub(super) fn seed_loop_carried(
        &mut self,
        parts: &[NodeId],
        carried: &[u32],
        body_env: &mut FxHashMap<u32, ValueId>,
    ) -> (FxHashMap<u32, ValueId>, FxHashMap<u32, u32>, FxHashSet<u32>) {
        const UNREAD: u32 = 1 << 31;
        let (mut set, mut read) = (Vec::new(), FxHashSet::default());
        for &part in parts {
            self.add_variables_read(part, None, &mut set, &mut read);
        }
        let mut loop_vals: FxHashMap<u32, ValueId> = FxHashMap::default();
        let mut loop_keys: FxHashMap<u32, u32> = FxHashMap::default();
        let mut loop_key_set: FxHashSet<u32> = FxHashSet::default();
        for &cid in carried {
            let next = match read.contains(&cid) {
                true => &mut self.next_loop_key,
                false => &mut self.next_unread_loop_key,
            };
            let key = *next | if read.contains(&cid) { 0 } else { UNREAD };
            *next += 1;
            loop_keys.insert(cid, key);
            loop_key_set.insert(key);
            let lv = self.mk(ValOp::Loop(key), vec![]);
            loop_vals.insert(cid, lv);
            body_env.insert(cid, lv);
        }
        self.next_loop_key += 1;
        (loop_vals, loop_keys, loop_key_set)
    }

    /// The variables that `node` may read from before it, except for those in `set` and `x` in
    /// `x = x + 1`, where `own` is `x`.
    fn add_variables_read(
        &self,
        node: NodeId,
        own: Option<u32>,
        set: &mut Vec<u32>,
        read: &mut FxHashSet<u32>,
    ) {
        let variable = |node: NodeId| match (self.il.kind(node), self.il.node(node).payload) {
            (NodeKind::Var, Payload::Cid(cid)) => Some(cid),
            _ => None,
        };
        if let Some(cid) = variable(node) {
            if own != Some(cid) && !set.contains(&cid) {
                read.insert(cid);
            }
            return;
        }
        let kids = self.il.children(node);
        match (self.il.kind(node), kids) {
            (NodeKind::Assign, &[target, value]) if variable(target).is_some() => {
                self.add_variables_read(value, variable(target), set, read);
                set.extend(variable(target));
            }
            (NodeKind::Block, _) => {
                for &kid in kids {
                    self.add_variables_read(kid, own, set, read);
                }
            }
            _ => {
                for &kid in kids {
                    let before = set.len();
                    self.add_variables_read(kid, own, set, read);
                    // Only sometimes.
                    set.truncate(before);
                }
            }
        }
    }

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
        tested: &Tested,
        (entry_sinks, entry_calls): (usize, CallPoint),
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
            .chain(self.field_env.values().map(|stored| stored.value))
            .collect();
        let mut live = self.placeholders_read_by(observed, floor);
        for update in updates {
            let mut read = self.placeholders_read_by(vec![update.value], floor);
            read.remove(&update.placeholder);
            live.extend(read);
        }
        let has_calls = self.calls_made_since(entry_calls).next().is_some();
        for update in updates {
            if !update.in_guard && !live.contains(&update.placeholder) {
                if has_calls {
                    self.note_call_operand(update.placeholder, update.exit);
                }
                continue;
            }
            let marker = self.sentinel_const(sentinel::LOOP_UPDATE);
            let seed = update
                .seed
                .unwrap_or_else(|| self.sentinel_const(sentinel::BOTTOM));
            let value = self.countdown_step(update, seed).unwrap_or(update.value);
            let mut args = vec![marker, update.placeholder, seed, value];
            if !update.in_guard && tested.values.contains(&seed) {
                // `while (n)` after `p = n`: the test reads the same as `while (p)`.
                args.push(self.sentinel_const(sentinel::BOTTOM));
            } else if update.in_guard && tested.shared.contains(&seed) {
                // `while (x < n && y < 2)` after `n = 2` reads the same as with the two swapped.
                args.push(self.mk(ValOp::Opaque(tested.guard), vec![]));
            }
            let value = self.mk(ValOp::Call(0), args);
            self.sinks.push(Sink::new(SinkKind::Cond, value));
        }
    }

    /// What the guard of a conditional loop reads before the loop.
    pub(super) fn tested_values(
        &mut self,
        kind: LoopKind,
        kids: &[NodeId],
        env: &FxHashMap<u32, ValueId>,
    ) -> Tested {
        let mut tested = Tested::default();
        let (LoopKind::While | LoopKind::CStyle, [guard, _, ..]) = (kind, kids) else {
            return tested;
        };
        tested.guard = self.valued_subtree_hash(*guard);
        let mut readers: FxHashMap<ValueId, Payload> = FxHashMap::default();
        let mut nodes = vec![*guard];
        while let Some(node) = nodes.pop() {
            let payload = self.il.node(node).payload;
            let value = match (self.il.kind(node), payload) {
                (NodeKind::Var, Payload::Cid(cid)) => env.get(&cid).copied(),
                (NodeKind::Lit, _) => Some(self.eval_lit_expr(payload)),
                _ => None,
            };
            if let Some(value) = value {
                if readers
                    .insert(value, payload)
                    .is_some_and(|other| other != payload)
                {
                    tested.shared.insert(value);
                }
            }
            nodes.extend(self.il.children(node));
        }
        let mut values: Vec<ValueId> = readers.into_keys().collect();
        while let Some(value) = values.pop() {
            if tested.values.insert(value) {
                values.extend(self.nodes[value as usize].args.iter().copied());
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
