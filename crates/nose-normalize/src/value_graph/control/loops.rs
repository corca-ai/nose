use super::super::*;
use super::loop_results::IteratedSource;
use super::loop_updates::{guard_variables, CarriedUpdate};
use crate::state_reads::iteration_has_effect;
use crate::variable_writes::changed_variables;

/// Holds the element of a loop without a variable (`for range xs`), which still iterates `xs`.
pub(super) const NO_LOOP_VARIABLE: u32 = u32::MAX;

type LoopBindings = (Vec<(u32, ValueId)>, FxHashSet<ValueId>, FxHashSet<u32>);

impl<'a> Builder<'a> {
    pub(in crate::value_graph) fn process_loop(
        &mut self,
        stmt: NodeId,
        env: &mut FxHashMap<u32, ValueId>,
    ) {
        // Bracket the whole loop processing in a depth counter so an inline return
        // capture can tell a return executed *inside* a callee loop (poison) from one
        // merely written after it (fine).
        // A loop is an effect/aliasing barrier for indexed read-forwarding (#337): a forward
        // valid before the loop is invalid inside it (the array may be rewritten each
        // iteration), and a forward installed inside is invalid after. Clear on both edges.
        self.index_env.clear();
        self.loop_depth += 1;
        let before = (env.clone(), self.reads.clone());
        let (entry_sinks, entry_slot) = (self.sinks.len(), self.effect_slot);
        self.process_loop_inner(stmt, env);
        let new = self.sinks.get(entry_sinks..).unwrap_or_default();
        let mut leaves = new.iter().map(|sink| sink.kind);
        if self.effect_slot != entry_slot
            || leaves.any(|kind| matches!(kind, SinkKind::Return | SinkKind::Throw))
        {
            // What follows happens after all iterations, and only if the loop did not leave the
            // function.
            self.effect_slot = self.effect_slot.saturating_add(1);
        }
        self.hold_changed_reads((&before.0, &before.1), env);
        self.loop_depth -= 1;
        self.index_env.clear();
    }

    /// The value that decides whether the body runs at all: the element of a traversal, else the
    /// loop's test.
    fn loop_ran(
        &mut self,
        kind: LoopKind,
        kids: &[NodeId],
        pattern_bindings: &[(u32, ValueId)],
        env: &FxHashMap<u32, ValueId>,
    ) -> Option<ValueId> {
        if let Some(&(_, element)) = pattern_bindings.first() {
            return Some(element);
        }
        (kind != LoopKind::ForEach && kids.len() >= 2).then(|| self.eval(kids[0], env))
    }

    /// The kind, the parts and the body of a loop, unless it never runs.
    fn loop_parts(
        &self,
        stmt: NodeId,
        env: &FxHashMap<u32, ValueId>,
    ) -> Option<(LoopKind, Vec<NodeId>, NodeId)> {
        let kids = self.il.children(stmt).to_vec();
        let kind = match self.il.node(stmt).payload {
            Payload::Loop(kind) => kind,
            _ => LoopKind::While,
        };
        let body = *kids.last()?;
        let never_runs = kind == LoopKind::While
            && kids.len() == 2
            && self.loop_entry_condition_is_proven_false(kids[0], env);
        (!never_runs).then_some((kind, kids, body))
    }

    fn process_loop_inner(&mut self, stmt: NodeId, env: &mut FxHashMap<u32, ValueId>) {
        let Some((kind, kids, body)) = self.loop_parts(stmt, env) else {
            return;
        };
        // Discover the loop's *element source* so per-element computations converge
        // across loop shapes (the §AH representation axis):
        //   • `for pat in iterable`        → element is the pattern variable;
        //   • `while i < len(xs) { … i+=1 }` → element is `xs[i]` for the induction
        //     variable `i` (index bookkeeping is iteration mechanics, not a result).
        // Both bind a single canonical `Elem(iterable)` value; an indexed `while`
        // additionally rewrites `xs[i]` → `Elem(xs)` and drops the induction variable.
        // Bindings applied to the loop's pattern/index variables (cid → value), and the
        // set of values that play the role of an *index*. Any `C[idx]` for such an
        // `idx` is the element of `C`, so indexed iteration converges with value
        // iteration. Iteration variables are not accumulators.
        let entry_sinks = self.sinks.len();
        let calls = self.call_point();
        let (pattern_bindings, index_vals, induction) =
            self.bind_loop_variables(kind, &kids, body, env);

        let bound: Vec<ValueId> = pattern_bindings.iter().map(|&(_, v)| v).collect();
        let outer_sources = self.enter_sources(&bound);
        let outer_loop_sources = std::mem::replace(&mut self.loop_sources_from, outer_sources);

        let (builder_cands, carried) = self.activate_loop_builders(stmt, body, env);

        let (mut body_env, recurrence) =
            self.enter_loop_body(kind, &kids, &carried, &pattern_bindings, env);
        let loop_vals = recurrence.loop_values.clone();
        let iter_vars: FxHashSet<u32> = pattern_bindings.iter().map(|&(c, _)| c).collect();

        // Every `C[idx]` for an index value `idx` is morally `Elem(C)`. Rewrite it
        // everywhere the body deposits values — the sinks it pushes (guard conditions,
        // effects) and the carried recurrences — so indexed iteration (`while i<len`,
        // `for i in range(len)`, multi-collection `a[i]*b[i]`) matches value iteration,
        // even when the accumulation is conditional (filter+reduce) not a clean fold.
        // (List-builder vars were activated above, before `carried`, so a Go functional-append
        // builder is excluded from numeric recurrence seeding.)
        let sink_start = self.sinks.len();
        let outer_recurrence = self.loop_recurrence.replace(recurrence);
        let pre_body_env = body_env.clone();
        let outer_elements = std::mem::take(&mut self.nested_elements);
        let before = self.values_before(&bound, env);
        let outer_before = std::mem::replace(&mut self.before_loop, before);
        let ran = self.loop_ran(kind, &kids, &pattern_bindings, env);
        let fields = self.enter_loop_fields(body);
        self.enter_loop_calls(ran);
        self.process_iteration(body, &builder_cands, &mut body_env);
        self.leave_loop_fields(ran, fields);
        let scope = std::mem::replace(&mut self.loop_recurrence, outer_recurrence);
        self.join_iteration_exits(scope.map_or_else(Vec::new, |s| s.exits), &mut body_env);
        self.guard_element_free_loop_effects(ran, sink_start, &bound, calls);
        self.rewrite_loop_index_sinks(sink_start, &index_vals, &carried, &mut body_env);
        self.leave_loop_calls();
        let sources = self.iterated_sources(&pattern_bindings);
        self.show_sources_of_sinks(sink_start, &sources, calls);
        let flag_break_reduction = self.detect_flag_break_reduction(
            body,
            &carried,
            env,
            &pre_body_env,
            &index_vals,
            sink_start,
        );
        self.finalize_loop_builders(
            &builder_cands,
            &index_vals,
            &body_env,
            &pattern_bindings,
            &sources,
            env,
        );

        // For each loop-carried accumulator, recognize an associative-commutative
        // reduction `acc = acc ⊕ contrib` and canonicalize it to a `Reduce` value —
        // so sum/product/min/max/count loops converge regardless of loop shape,
        // accumulator name, or operand grouping (the §AH representation axis). The
        // per-element `contrib` keys the value, so a `+`-loop and a `*`-loop (or
        // `a[i]*b[i]` vs `a[i]+b[i]`) stay distinct (the behavior axis). When the
        // update is not a clean reduction, thread the raw recurrence (still better
        // than a bare opaque `Loop` value reaching the sinks).
        let mut reduction_cache = ReductionCache::default();
        let mut updates = Vec::new();
        let guard_cids = guard_variables(self.il, kind, &kids);
        let tested = self.tested_values(kind, &kids, env);
        for &cid in &carried {
            let init = env.get(&cid).copied();
            let flag = flag_break_reduction;
            let special =
                self.carried_special_value(body, cid, flag, init, &pre_body_env, &index_vals);
            if let Some(v) = special {
                let v = self.show_reduced_sources(v, &sources);
                env.insert(cid, v);
                continue;
            }
            if iter_vars.contains(&cid) || induction.contains(&cid) {
                continue; // iteration mechanics, not an accumulator
            }
            let Some(&newv) = body_env.get(&cid) else {
                continue;
            };
            // A place read before an effect of the same iteration.
            let newv = self.held_value(cid, newv);
            let (update, exit) = self.carried_values(
                init,
                newv,
                loop_vals[&cid],
                (ran, &pattern_bindings),
                &sources,
                &mut reduction_cache,
            );
            updates.push(CarriedUpdate {
                in_guard: guard_cids.contains(&cid),
                placeholder: loop_vals[&cid],
                seed: init,
                value: update,
                exit,
            });
            env.insert(cid, exit);
        }
        if let Some(test) = ran.filter(|_| kind != LoopKind::ForEach && pattern_bindings.is_empty())
        {
            self.hold_condition_calls(calls, test);
        }
        self.leave_loop_variables(kind, &pattern_bindings, env);
        self.leave_nested_loop(outer_elements, &sources);
        self.leave_sources(outer_sources);
        self.loop_sources_from = outer_loop_sources;
        let entry = (entry_sinks, calls);
        self.emit_live_loop_updates(&updates, &tested, entry, &builder_cands, env);
        self.before_loop = outer_before;
    }

    /// The loop's pattern and index variables with their values, the values that act as an
    /// index, and the induction variables.
    fn bind_loop_variables(
        &mut self,
        kind: LoopKind,
        kids: &[NodeId],
        body: NodeId,
        env: &FxHashMap<u32, ValueId>,
    ) -> LoopBindings {
        self.use_loop_source_calls(kind, kids, env);
        let mut pattern_bindings = Vec::new();
        let mut index_vals = FxHashSet::default();
        let mut induction = FxHashSet::default();
        if kind == LoopKind::ForEach && kids.len() >= 3 {
            self.bind_foreach_loop_elements(kids, env, &mut pattern_bindings, &mut index_vals);
        } else {
            self.bind_conditional_loop_elements(
                kids,
                body,
                env,
                &mut pattern_bindings,
                &mut index_vals,
                &mut induction,
            );
        }
        (pattern_bindings, index_vals, induction)
    }

    fn activate_loop_builders(
        &mut self,
        stmt: NodeId,
        body: NodeId,
        env: &FxHashMap<u32, ValueId>,
    ) -> (Vec<BuilderCandidate>, Vec<u32>) {
        let mut assigned = FxHashSet::default();
        changed_variables(self.il, self.interner, stmt, &mut assigned);
        // Any call in the loop may run a closure that assigns them.
        let captured = self.captured_writes.iter().copied();
        assigned.extend(captured.filter(|cid| env.contains_key(cid)));
        // List-builder vars (incl. Go's `r = append(r, …)`, which makes `r` assigned) are
        // activated as builders, NOT seeded as numeric loop-carried recurrences — otherwise a
        // Go builder var would be both a `Loop` placeholder and a `Map` build and collapse. The
        // seed (empty-collection) check reads the PRE-loop `env` (the real `[]` seed; the body's
        // reassignment would otherwise hide it). Builders are excluded from `carried`.
        let builder_cands = self.builder_candidates(body, env);
        let builder_set: FxHashSet<u32> = builder_cands
            .iter()
            .map(|candidate| candidate.cid)
            .collect();
        for candidate in &builder_cands {
            self.building.insert(candidate.cid, None);
            self.building_kind.insert(candidate.cid, candidate.kind);
        }
        let mut carried: Vec<u32> = assigned
            .iter()
            .copied()
            .filter(|c| !builder_set.contains(c))
            .collect();
        carried.sort_unstable();
        (builder_cands, carried)
    }

    /// The environment that an iteration starts with.
    fn enter_loop_body(
        &mut self,
        kind: LoopKind,
        kids: &[NodeId],
        carried: &[u32],
        pattern_bindings: &[(u32, ValueId)],
        env: &mut FxHashMap<u32, ValueId>,
    ) -> (FxHashMap<u32, ValueId>, LoopRecurrenceScope) {
        // Seed each loop-carried variable with a symbolic "previous iteration" value
        // so the body expresses its update as a *recurrence* over `Loop(cid)`.
        let mut body_env = env.clone();
        for cid in carried {
            if let Some(value) = env.get(cid).copied() {
                env.insert(*cid, self.held_value(*cid, value));
            }
        }
        let (loop_values, loop_keys, loop_key_set) =
            self.seed_loop_carried(kids, carried, &mut body_env);
        // In all but the first iteration, the effects of the loop have happened.
        let building: Vec<u32> = self.building.keys().copied().collect();
        if kids
            .iter()
            .any(|&part| iteration_has_effect(self.il, part, &building))
        {
            self.end_calls();
            self.pass_effect();
        }
        // Pattern/index bindings override the `Loop` placeholder for iteration vars.
        body_env.extend(pattern_bindings.iter().copied());
        if kind != LoopKind::ForEach && kids.len() >= 2 {
            self.apply_nested_writes(kids[0], &mut body_env);
        }
        let recurrence = LoopRecurrenceScope {
            loop_values,
            loop_keys,
            loop_key_set,
            exits: Vec::new(),
        };
        (body_env, recurrence)
    }

    fn bind_foreach_loop_elements(
        &mut self,
        kids: &[NodeId],
        env: &FxHashMap<u32, ValueId>,
        pattern_bindings: &mut Vec<(u32, ValueId)>,
        index_vals: &mut FxHashSet<ValueId>,
    ) {
        let pat = kids[0];
        let it = kids[1];
        if let Some(c) = self.range_len_collection(it) {
            // `for i in range(len(C))`: `i` is a canonical index into `C`.
            let cv = self.eval(c, env);
            let ix = self.idx(cv);
            index_vals.insert(ix);
            let cids = self.pattern_cids(pat);
            let paired = kids
                .get(2)
                .is_some_and(|&body| cids.iter().any(|&i| self.subscripts_with(body, c, i)));
            self.set_index_paired(ix, paired);
            for cid in cids {
                pattern_bindings.push((cid, ix));
            }
        } else if self.il.kind(it) == NodeKind::Call
            && matches!(
                self.il.node(it).payload,
                Payload::Builtin(Builtin::Enumerate)
            )
            && self.admitted_builtin_call(it, Builtin::Enumerate)
        {
            // `for i, x in enumerate(C)`: `i` is the index, `x` the element.
            let cids = self.pattern_cids(pat);
            if let Some(&cnode) = self.il.children(it).first() {
                let cv = self.eval(cnode, env);
                let ix = self.idx(cv);
                let el = self.elem(cv);
                index_vals.insert(ix);
                if cids.len() >= 2 {
                    let paired = kids.get(2).is_some_and(|&body| {
                        mentioned_cids(self.il, body).contains(&cids[1])
                            || self.subscripts_with(body, cnode, cids[0])
                    });
                    self.set_index_paired(ix, paired);
                    pattern_bindings.push((cids[0], ix));
                    pattern_bindings.push((cids[1], el));
                } else if let Some(&only) = cids.first() {
                    pattern_bindings.push((only, el));
                }
            }
        } else {
            // Value iteration `for x in C` (or `for i in range(n)`): the
            // pattern var is an element of the iterable. NOTE: we do *not* treat
            // this element as a collection index — only a provably-*full* range
            // (`range_len_collection`, above) licenses `C[i] → Elem(C)`. A bare
            // `range(n)` or partial `range(1, len)` indexing `C[i]` must keep its
            // `Index(C, …)` so it stays distinct from the full-range loop (else a
            // subset sum merges with the full sum — a soundness bug).
            let iv = self.eval(it, env);
            let e = self.elem(iv);
            self.bind_parts(pat, e, pattern_bindings);
            if pattern_bindings.is_empty() {
                pattern_bindings.push((NO_LOOP_VARIABLE, e));
            }
        }
    }

    fn bind_conditional_loop_elements(
        &mut self,
        kids: &[NodeId],
        body: NodeId,
        env: &FxHashMap<u32, ValueId>,
        pattern_bindings: &mut Vec<(u32, ValueId)>,
        index_vals: &mut FxHashSet<ValueId>,
        induction: &mut FxHashSet<u32>,
    ) {
        let cond = kids
            .first()
            .filter(|&&c| self.il.kind(c) != NodeKind::Block);
        // A genuine loop counter both steps by a constant *and* governs the
        // loop condition. An accumulator updated by `acc = acc + 1` (a counting
        // reduction) matches the `i = i ± c` shape too, so `induction_vars`
        // alone misclassifies it as iteration mechanics — which binds it to the
        // index and destroys the reduction (it would never reach a `Reduce`).
        // Intersect with the variables the condition actually mentions so only
        // the real counter(s) are treated as indices; the accumulator stays an
        // accumulator. (Sum loops were spared by luck — `sum += xs[i]` has a
        // non-literal operand, so `is_increment` already rejected them; counting
        // loops like `if p: count += 1` were the ones that collapsed.)
        let cond_cids = cond
            .map(|&c| mentioned_cids(self.il, c))
            .unwrap_or_default();
        *induction = induction_vars(self.il, body)
            .intersection(&cond_cids)
            .copied()
            .filter(|&cid| induction_step(self.il, body, cid).is_some())
            .collect();
        let zero = self.int_const(0);
        let counts_up = induction.iter().all(|cid| {
            env.get(cid) == Some(&zero) && induction_step(self.il, body, *cid) == Some(1)
        });
        let iter_node = cond
            .and_then(|&c| self.loop_iterable(c, &*induction, counts_up))
            .map(|it| (it, None));
        let indexed_bound_loop = iter_node.or_else(|| {
            cond.and_then(|&c| {
                self.indexed_bound_loop_iterable(c, body, &*induction)
                    .map(|(it, bound, cmp)| (it, Some((bound, cmp))))
            })
        });
        match indexed_bound_loop {
            // Indexed `while i < len(C)`: the raw `i < len(C)` guard is iteration
            // mechanics. A counter that steps by +1 from 0 visits *every* index
            // in order, so `C[i]` is the canonical `Elem(C)` (converges with `for
            // x in C`). A non-unit stride (`i += 2`) or non-zero start (`i = 1`)
            // visits a SUBSET — `C[i]` is NOT `Elem(C)` — so bind `i` to a strided
            // index that encodes start+step (distinct strides stay distinct) and
            // do NOT license the `C[i] → Elem(C)` rewrite (else a strided sum
            // merges with the full sum — the while-loop analog of the range bug).
            Some((it, bound_guard)) if !induction.is_empty() => {
                let cv = self.eval(it, env);
                let mut covered = self.idx(cv);
                let paired = induction.iter().any(|&i| self.subscripts_with(body, it, i));
                self.set_index_paired(covered, paired);
                if let Some((bound, cmp)) = bound_guard {
                    let bv = self.eval(bound, env);
                    if !self.full_pointer_length_contract(cmp, cv, bv) {
                        let gv = self.indexed_bound_guard(cmp, bv);
                        self.sinks.push(Sink::new(SinkKind::Cond, gv));
                        covered = self.bound_idx(cmp, bv);
                    } else if let (Some(arr), Some(len)) = (self.input_key(cv), self.input_key(bv))
                    {
                        // The bound `n` was dropped as "length of the array" — record
                        // (array_pos, length_pos) so the oracle interprets under n=len.
                        self.contracts.push((arr, len));
                    }
                }
                for &i in &*induction {
                    let step = induction_step(self.il, body, i);
                    let start_zero = env.get(&i).is_some_and(|&s| s == zero);
                    if step == Some(1) && start_zero {
                        index_vals.insert(covered);
                        pattern_bindings.push((i, covered));
                    } else {
                        let start_val = env.get(&i).copied().unwrap_or(zero);
                        let step_val = self.int_const(step.unwrap_or(0).rem_euclid(1 << 24) as u32);
                        let base = covered;
                        let h = combine(
                            self.vhash[base as usize],
                            combine(
                                self.vhash[start_val as usize],
                                self.vhash[step_val as usize],
                            ),
                        );
                        let strided = self.mk(ValOp::Idx(h), vec![base, start_val, step_val]);
                        pattern_bindings.push((i, strided));
                    }
                }
            }
            // Plain `while`/other: keep the raw condition; no element model.
            _ => {
                induction.clear();
                if let Some(&c) = cond {
                    let calls = self.call_point();
                    let mut cv = self.eval(c, env);
                    if self.calls_made_since(calls).next().is_some() {
                        cv = self.guarded(cv);
                    }
                    self.sinks.push(Sink::new(SinkKind::Cond, cv));
                }
            }
        }
    }

    fn rewrite_loop_index_sinks(
        &mut self,
        sink_start: usize,
        index_vals: &FxHashSet<ValueId>,
        carried: &[u32],
        body_env: &mut FxHashMap<u32, ValueId>,
    ) {
        self.settle_loop_calls(carried, body_env);
        if !index_vals.is_empty() {
            let mut memo = FxHashMap::default();
            for idx in sink_start..self.sinks.len() {
                let v = self.sinks[idx].value;
                self.sinks[idx].value = self.rewrite_indices(v, index_vals, &mut memo);
            }
            for &cid in carried {
                if let Some(&v) = body_env.get(&cid) {
                    let nv = self.rewrite_indices(v, index_vals, &mut memo);
                    body_env.insert(cid, nv);
                }
            }
            self.rewrite_marker_indices(index_vals, &mut memo);
        }
    }

    fn detect_flag_break_reduction(
        &mut self,
        body: NodeId,
        carried: &[u32],
        env: &FxHashMap<u32, ValueId>,
        pre_body_env: &FxHashMap<u32, ValueId>,
        index_vals: &FxHashSet<ValueId>,
        sink_start: usize,
    ) -> Option<(u32, ValueId)> {
        let mut flag_break_reduction = None;
        for &cid in carried {
            if let Some(&init) = env.get(&cid) {
                if let Some(v) =
                    self.flag_break_reduction(body, cid, init, pre_body_env, index_vals)
                {
                    flag_break_reduction = Some((cid, v));
                    self.sinks.truncate(sink_start);
                    break;
                }
            }
        }
        flag_break_reduction
    }

    fn finalize_loop_builders(
        &mut self,
        builder_cands: &[BuilderCandidate],
        index_vals: &FxHashSet<ValueId>,
        body_env: &FxHashMap<u32, ValueId>,
        pattern_bindings: &[(u32, ValueId)],
        sources: &[IteratedSource],
        env: &mut FxHashMap<u32, ValueId>,
    ) {
        // Finalize list builders: `r = []; for x: r.append(f(x))` → `r = Map(elem, f(x))`,
        // converging the loop with the comprehension `[f(x) for x in xs]` / `.map`. A
        // guarded append (`if cond: r.append(f(x))`) becomes the filtered map `Map(_, pred)`.
        // If the append happens inside a nested loop, the inner loop has already produced a
        // `Map`/`FlatMap`; wrap that per-outer-iteration collection in a `FlatMap` so
        // `for x: for y: r.append(f(x,y))` converges with `[f(x,y) for x in xs for y in ys]`.
        for candidate in builder_cands {
            let c = candidate.cid;
            if let Some(Some((mut contrib, mut guard))) = self.building.remove(&c) {
                if !index_vals.is_empty() {
                    let mut memo = FxHashMap::default();
                    contrib = self.rewrite_indices(contrib, index_vals, &mut memo);
                    guard = guard.map(|g| self.rewrite_indices(g, index_vals, &mut memo));
                }
                let map = self.built_map(contrib, guard, sources);
                env.insert(c, map);
            } else if let Some(&nested) = body_env.get(&c) {
                if let Some(flat) = self.flat_map_builder_value(nested, pattern_bindings) {
                    env.insert(c, flat);
                }
                self.building.remove(&c);
            } else {
                self.building.remove(&c);
            }
            self.building_kind.remove(&c);
        }
    }

    fn carried_special_value(
        &mut self,
        body: NodeId,
        cid: u32,
        flag_break_reduction: Option<(u32, ValueId)>,
        init: Option<ValueId>,
        pre_body_env: &FxHashMap<u32, ValueId>,
        index_vals: &FxHashSet<ValueId>,
    ) -> Option<ValueId> {
        if let Some((flag_cid, v)) = flag_break_reduction {
            if flag_cid == cid {
                return Some(v);
            }
        }
        if let Some(init) = init {
            if let Some(v) =
                self.ordered_string_concat_loop(body, cid, init, pre_body_env, index_vals)
            {
                return Some(v);
            }
        }
        None
    }
}
