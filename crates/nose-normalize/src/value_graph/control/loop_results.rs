//! What a loop leaves behind, tied to what it iterates.
//!
//! `for x in xs: n += 1` adds the same 1 for every element, so its update says nothing about
//! `xs`, and the loop equalled the same one over `ys`. Every result of a loop shows its source:
//! in the update itself, or else through [`Builder::per_iteration`]. A variable that is no
//! clean fold also keeps its value from before the loop, which stays when the loop never runs.

use super::super::*;
use super::loops::NO_LOOP_VARIABLE;

/// The key of a loop result that is not a fold: `[seed, value of the last iteration]`.
pub(super) const LOOP_EXIT_KEY: u64 = 0x4C4F_4F50_4558;
/// The same for an index variable after its loop, one step past the last iteration.
pub(super) const INDEX_EXIT_KEY: u64 = 0x4C4F_4F50_4958;

/// One source of a loop: the value its variable is bound to, and the element that stands for it.
/// They differ for `for i in range(len(xs))`, which converges with `for x in xs`.
pub(in crate::value_graph) struct IteratedSource {
    pub(super) bound: ValueId,
    pub(super) element: ValueId,
}

impl<'a> Builder<'a> {
    /// Whether `value` depends on an element. What an earlier loop left behind, as in
    /// `for x in xs { last = x }`, does not.
    fn shows_element(&self, value: ValueId) -> bool {
        let mut seen = FxHashSet::default();
        let mut stack = vec![value];
        while let Some(v) = stack.pop() {
            let node = &self.nodes[v as usize];
            match node.op {
                ValOp::Elem(_) => return true,
                ValOp::Recurrence(_) => {}
                _ if self.before_loop.contains(&v) => {}
                _ if seen.insert(v) => stack.extend(&node.args),
                _ => {}
            }
        }
        false
    }

    /// The values that the variables have before a loop over `bound`.
    pub(super) fn values_before(
        &mut self,
        bound: &[ValueId],
        env: &FxHashMap<u32, ValueId>,
    ) -> FxHashSet<ValueId> {
        let held = env.iter().map(|(&cid, &value)| self.held_value(cid, value));
        let mut values: FxHashSet<ValueId> = held.collect();
        values.extend(env.values());
        values.retain(|value| {
            let node = &self.nodes[*value as usize];
            // What an earlier loop made once per element is no element of the loops around.
            let of_loop =
                |&source: &ValueId| matches!(self.nodes[source as usize].op, ValOp::Opaque(_));
            let is_element = matches!(node.op, ValOp::Elem(_)) && !node.args.iter().any(of_loop);
            !node.args.is_empty() && !is_element && !bound.contains(value)
        });
        values
    }

    /// An ELEMENT-FREE effect under a loop is keyed by WHAT is iterated: wrap it
    /// with the loop's canonical element source (`Elem(iterable)` — already
    /// canonical across loop shapes, so `while i < len(xs)` and `for x in xs`
    /// still converge; a bare `while cond` keys by its condition). Without this,
    /// `for k in obj.keys(): log(MSG)` and `for v of arr: log(MSG)` fingerprint
    /// identically — same effect, different iteration — the #210 for-in/for-of
    /// false merge. Element-REFERENCING effects already differ via `Elem`, and
    /// builder contributions never reach raw effect sinks, so the celebrated
    /// builder ↔ comprehension convergences are untouched.
    /// A loop with a condition has no element, so all its effects get the guard.
    pub(super) fn guard_element_free_loop_effects(
        &mut self,
        guard: Option<ValueId>,
        sink_start: usize,
        bound: &[ValueId],
        calls: CallPoint,
    ) {
        let Some(guard) = guard else { return };
        let bot = self.sentinel_const(sentinel::BOTTOM);
        let has_element = !bound.is_empty();
        let calls: Vec<ValueId> = self.calls_made_since(calls).collect();
        for i in sink_start..self.sinks.len() {
            let sink = self.sinks[i];
            let is_guarded = match sink.kind {
                SinkKind::Effect => !has_element || !self.shows_element(sink.value),
                // `for x in xs { return 1 }` returns only if there is an element.
                SinkKind::Return | SinkKind::Throw => {
                    let bound = bound.iter().copied();
                    let shown = self.shown_outside(sink.value, bound, &self.before_loop);
                    shown.is_empty()
                }
                // The test of an inner loop that makes a call.
                SinkKind::Cond => {
                    let has_call = !self.shown_of(sink.value, calls.iter().copied()).is_empty();
                    has_call && (!has_element || !self.shows_element(sink.value))
                }
                SinkKind::Break => false,
            };
            if !is_guarded {
                continue;
            }
            self.sinks[i].value = self.mk(ValOp::Phi, vec![guard, sink.value, bot]);
        }
    }

    /// The sources behind a loop's variables. Call it before the loop's sources are left.
    pub(super) fn iterated_sources(&mut self, bindings: &[(u32, ValueId)]) -> Vec<IteratedSource> {
        let values: Vec<ValueId> = bindings.iter().map(|&(_, value)| value).collect();
        let mut sources: Vec<IteratedSource> = Vec::new();
        for bound in self.source_elements(&values) {
            let elements = match (
                &self.nodes[bound as usize].op,
                &self.nodes[bound as usize].args[..],
            ) {
                (ValOp::Idx(_), &[coll]) => {
                    let element = self.current_loop_elem(coll);
                    self.source_elements(&[element])
                }
                _ => vec![bound],
            };
            for element in elements {
                sources.push(IteratedSource { bound, element });
            }
        }
        sources
    }

    /// `value`, tied to the elements of the `sources` that it does not mention.
    pub(super) fn show_sources(&mut self, value: ValueId, sources: &[IteratedSource]) -> ValueId {
        let mut missing: Vec<ValueId> = Vec::new();
        for source in sources {
            if !missing.contains(&source.element)
                && !self.mentions(value, source.element)
                && !self.mentions(value, source.bound)
                && !sources.iter().any(|other| {
                    other.element == source.element && self.mentions(value, other.bound)
                })
            {
                missing.push(source.element);
            }
        }
        if missing.is_empty() && !self.nested_elements.is_empty() {
            missing = self.outer_elements(value, sources);
        }
        self.per_iteration(value, missing)
    }

    /// A carried variable's update as the loop itself sees it, and its value after the loop.
    pub(super) fn carried_values(
        &mut self,
        seed: Option<ValueId>,
        body_value: ValueId,
        placeholder: ValueId,
        (test, bindings): (Option<ValueId>, &[(u32, ValueId)]),
        sources: &[IteratedSource],
        cache: &mut ReductionCache,
    ) -> (ValueId, ValueId) {
        let context: Vec<ValueId> = bindings.iter().map(|&(_, value)| value).collect();
        if seed.is_some_and(|seed| self.proven_numeric(seed)) {
            cache.numeric.insert(placeholder);
        }
        let step = self.as_loop_reduction_step(body_value, placeholder, &context, cache);
        let Some(seed) = seed else {
            return (body_value, self.show_sources(body_value, sources));
        };
        if let Some((op, contribution)) = step {
            // Every loop reduction carries its seed. For folds the seed is
            // the init operand; for selections (min/max) the seed CLAMPS the
            // result — `best = 0; …max…` returns 0 on all-negative input,
            // which true `max(…)` does not — so it is behavior-defining and
            // must reach the fingerprint. The builtins build a seedless
            // 1-arg `Reduce`, so they can never merge with a seeded loop.
            let fold = self.mk(ValOp::Reduce(op), vec![seed, contribution]);
            // `while f() { s += x }` in a loop over `x` adds it any number of times.
            if let Some(test) = test.filter(|_| bindings.is_empty() && self.loop_depth > 1) {
                let contribution = self.per_iteration(contribution, vec![test]);
                return (fold, self.mk(ValOp::Reduce(op), vec![seed, contribution]));
            }
            let numeric = cache.numeric.contains(&placeholder);
            if self.accumulation_commutes(op, &[contribution], numeric) {
                let nested = std::mem::take(&mut self.nested_elements);
                let exit = self.show_reduced_sources(fold, sources);
                self.nested_elements = nested;
                return (fold, exit);
            }
            return (fold, self.show_reduced_sources(fold, sources));
        }
        if body_value == seed {
            return (seed, seed);
        }
        // The compact `Recurrence` key is the per-iteration update expression ONLY, so
        // `acc = a` (a parameter seed) collapsed onto `acc = 0`. Re-key it on the seed.
        // The result of an inner loop already has its own seed.
        let node = &self.nodes[body_value as usize];
        if let (ValOp::Recurrence(key), []) = (&node.op, &node.args[..]) {
            let update = self.mk(ValOp::Recurrence(*key), vec![seed]);
            return (update, self.show_sources(update, sources));
        }
        let shown = self.show_sources(body_value, sources);
        let exit = self.mk(ValOp::Recurrence(LOOP_EXIT_KEY), vec![seed, shown]);
        (body_value, exit)
    }

    /// A fold whose per-element contribution, its last operand, shows the sources.
    pub(super) fn show_reduced_sources(
        &mut self,
        fold: ValueId,
        sources: &[IteratedSource],
    ) -> ValueId {
        let (op, mut args) = {
            let node = &self.nodes[fold as usize];
            (node.op.clone(), node.args.clone())
        };
        let (ValOp::Reduce(_), Some(contribution)) = (&op, args.last_mut()) else {
            return fold;
        };
        let shown = self.show_sources(*contribution, sources);
        if shown == *contribution {
            return fold;
        }
        *contribution = shown;
        self.mk(op, args)
    }

    /// The loop's own variables after the loop. They keep the last element or index, or the
    /// value from before when the loop never ran. In languages that end their scope with the
    /// loop, a later read of the name means the outer variable.
    pub(super) fn leave_loop_variables(
        &mut self,
        kind: LoopKind,
        bindings: &[(u32, ValueId)],
        env: &mut FxHashMap<u32, ValueId>,
    ) {
        let scoped = matches!(
            self.il.meta.lang,
            Lang::Java | Lang::Rust | Lang::Swift | Lang::C
        );
        if kind == LoopKind::ForEach && scoped {
            return;
        }
        let key = match kind {
            LoopKind::ForEach => LOOP_EXIT_KEY,
            _ => INDEX_EXIT_KEY,
        };
        for &(cid, value) in bindings {
            if cid != NO_LOOP_VARIABLE {
                let unset = self.sentinel_const(sentinel::BOTTOM);
                let before = env.get(&cid).copied().unwrap_or(unset);
                let exit = self.mk(ValOp::Recurrence(key), vec![before, value]);
                env.insert(cid, exit);
            }
        }
    }

    /// The list a builder loop makes, in the form of the equal comprehension.
    pub(super) fn built_map(
        &mut self,
        contribution: ValueId,
        guard: Option<ValueId>,
        sources: &[IteratedSource],
    ) -> ValueId {
        let shown = |value: &ValueId| {
            sources.iter().all(|source| {
                [source.element, source.bound]
                    .iter()
                    .any(|&target| self.mentions(*value, target))
            })
        };
        if !shown(&contribution) && !guard.as_ref().is_some_and(shown) {
            let mut elements: Vec<ValueId> = Vec::new();
            for source in sources {
                if !elements.contains(&source.element) {
                    elements.push(source.element);
                }
            }
            return self.source_bound_map(contribution, elements, guard);
        }
        let mut args = vec![contribution];
        args.extend(guard);
        self.mk(ValOp::Hof(HoFKind::Map as u32), args)
    }

    /// `return k` in a loop runs only when there is an element, unlike the same statement after
    /// it. An effect of an inner loop shows only the elements of that loop, as it would after this
    /// one.
    pub(super) fn show_sources_of_sinks(
        &mut self,
        from: usize,
        sources: &[IteratedSource],
        calls: CallPoint,
    ) {
        let nested = std::mem::take(&mut self.nested_elements);
        let any_order = !nested.is_empty() && self.only_finds_something(from, calls);
        if !any_order {
            self.nested_elements.clone_from(&nested);
        }
        for index in from..self.sinks.len() {
            let sink = self.sinks[index];
            if matches!(
                sink.kind,
                SinkKind::Return | SinkKind::Throw | SinkKind::Effect
            ) {
                self.sinks[index].value = self.show_sources(sink.value, sources);
            }
        }
        self.nested_elements = nested;
    }

    /// Whether `target` is part of `value`, also inside a compact recurrence.
    fn mentions(&self, value: ValueId, target: ValueId) -> bool {
        let shown = self.shown_outside(value, std::iter::once(target), &self.before_loop);
        value == target || !shown.is_empty()
    }
}
