use super::super::*;

impl<'a> Builder<'a> {
    pub(in crate::value_graph) fn process_stmt(
        &mut self,
        stmt: NodeId,
        env: &mut FxHashMap<u32, ValueId>,
    ) {
        self.end_calls();
        match self.il.kind(stmt) {
            NodeKind::Block | NodeKind::Try => {}
            NodeKind::If | NodeKind::Loop => {
                if let Some(&head) = self.il.children(stmt).first() {
                    self.note_operand_writes(head);
                }
            }
            _ => {
                self.note_operand_writes(stmt);
            }
        }
        match self.il.kind(stmt) {
            NodeKind::Block => self.process_block(stmt, env),
            // That a function can throw or is a generator is no part of what its body does.
            NodeKind::Raw
                if self.raw_is(stmt, "throwing_function")
                    || self.raw_is(stmt, "generator_function") =>
            {
                for &body in self.il.children(stmt) {
                    self.process_stmt(body, env);
                }
            }
            NodeKind::Raw if self.is_async_protocol_raw(&self.il.node(stmt).payload) => {
                self.process_async_protocol_body(stmt, env);
            }
            NodeKind::Assign => self.process_assign_stmt(stmt, env),
            NodeKind::Return => {
                // A bare `return;` (no value) is still behaviorally significant: as an
                // *early* exit inside a loop/branch it changes which later code runs, and
                // its path guard distinguishes a conditional early-return from an
                // unconditional one. Model it as a guarded void-return sink (previously a
                // valueless return pushed nothing, so two functions differing only in a
                // conditional early `return;` collapsed — cf. the break sink, §AS).
                let v = match self.il.children(stmt).first() {
                    Some(&e) => self.eval(e, env),
                    None => self.sentinel_const(sentinel::VOID_RETURN),
                };
                self.forget_past_loops();
                self.settle_calls(Some(v));
                self.emit_return(v);
            }
            NodeKind::Throw => {
                let v = match self.il.children(stmt).first() {
                    Some(&e) => self.eval(e, env),
                    None => self.sentinel_const(sentinel::THROW),
                };
                let v = match self.il.children(stmt).get(1) {
                    Some(&cause) => {
                        let cause = self.eval(cause, env);
                        self.mk(ValOp::Opaque(RAISED_FROM_TAG), vec![v, cause])
                    }
                    None => v,
                };
                self.forget_past_loops();
                self.settle_calls(Some(v));
                self.emit_throw(v);
            }
            NodeKind::ExprStmt => {
                if let Some(&e) = self.il.children(stmt).first() {
                    if matches!(
                        self.il.kind(e),
                        NodeKind::Return | NodeKind::Throw | NodeKind::Break | NodeKind::Continue
                    ) {
                        self.process_stmt(e, env);
                        return;
                    }
                    // A `coll.append(x)` to an ACTIVE local builder var records the
                    // per-element contribution (so the loop becomes a `Map`) instead of an
                    // opaque effect. Anything irregular (2nd append, multi-arg) spoils it.
                    if self.try_record_append(e, env) {
                        return;
                    }
                    let v = self.eval(e, env);
                    // an expression statement is kept only if it has effect value
                    self.push_effect(v);
                    self.apply_nested_writes(e, env);
                }
            }
            NodeKind::If => self.process_if(stmt, env),
            NodeKind::Loop => self.process_loop(stmt, env),
            NodeKind::Try => self.process_try(stmt, env),
            NodeKind::Break => {
                // An early `break` truncates the loop to a prefix — the result is NOT
                // the full-iteration fold. Record the break's *path condition* as a sink
                // so an early-exit loop no longer fingerprints identically to one that
                // runs to completion, and two loops breaking on different conditions stay
                // distinct.
                let marker = self.sentinel_const(sentinel::BREAK);
                let marker = self.after_calls(marker);
                let g = self.guarded(marker);
                let g = self.in_current_loops(g);
                self.sinks.push(Sink::new(SinkKind::Break, g));
                self.record_iteration_exit(env);
            }
            NodeKind::Continue => self.record_iteration_exit(env),
            _ => {
                self.keep_order_around_inner_stores(stmt);
                // unknown statement: evaluate as effect best-effort
                let v = self.eval(stmt, env);
                self.push_effect(v);
                self.apply_nested_writes(stmt, env);
            }
        }
    }

    fn process_async_protocol_body(&mut self, stmt: NodeId, env: &mut FxHashMap<u32, ValueId>) {
        let Some(&body) = self.il.children(stmt).first() else {
            return;
        };
        let prior_depth = self.async_protocol_depth;
        self.async_protocol_depth = prior_depth.saturating_add(1);
        self.process_stmt(body, env);
        self.async_protocol_depth = prior_depth;
    }

    fn process_assign_stmt(&mut self, stmt: NodeId, env: &mut FxHashMap<u32, ValueId>) {
        let kids = self.il.children(stmt).to_vec();
        if kids.len() != 2 {
            return;
        }
        // Go-style functional append `r = append(r, item)` to an ACTIVE builder var
        // IS the per-element build (the reassignment is the append), exactly like
        // the effect-form `r.append(item)`. Record the contribution so the loop
        // becomes `Map(elem, contrib)` instead of an opaque reassign.
        if self.try_record_reassign_append(kids[0], kids[1], env) {
            return;
        }
        let calls = self.call_point();
        let value_first = matches!(self.il.meta.lang, Lang::Python | Lang::Rust);
        if !value_first && has_call(self.il, kids[0]) {
            // The calls in `d[f()] = v` run before `v` is read.
            self.eval(kids[0], env);
        }
        let rhs = self.eval(kids[1], env);
        self.note_early_reads(rhs);
        if self.il.kind(kids[0]) == NodeKind::Var {
            if let Payload::Cid(c) = self.il.node(kids[0]).payload {
                self.hold_failures(kids[1], rhs, env);
                self.apply_nested_writes(kids[1], env);
                self.hold_calls(calls, rhs);
                self.hold_reads(c);
                let rhs = self.compact_coupled_recurrence(c, rhs);
                env.insert(c, rhs);
                self.hold_object(c, kids[1]);
                self.shared_lists.remove(&c);
                self.change_in_place(stmt, c, rhs);
                self.store_for_closures(stmt, c, rhs);
                return;
            }
        }
        self.process_store(stmt, &kids, rhs, calls, env);
        self.apply_nested_writes(kids[1], env);
        self.apply_target_writes(kids[0], rhs, env);
        self.stores_for_closures(stmt, kids[0], env);
    }

    /// An assignment to anything but a variable.
    fn process_store(
        &mut self,
        stmt: NodeId,
        kids: &[NodeId],
        rhs: ValueId,
        calls: CallPoint,
        env: &mut FxHashMap<u32, ValueId>,
    ) {
        // An evidence-backed exact field write updates per-place state
        // (last-write-wins), flushed as a (receiver, field, final-value)
        // sink later — order-insensitive across distinct places, correct
        // for same-place overwrites.
        if let Some(key) = self.exact_field_write_state_key(stmt, kids[0]) {
            // A field write is an observable effect a value-only inline
            // would drop — poison the active capture instead of recording.
            if let Some(frame) = self.inline_capture.last_mut() {
                frame.poisoned = true;
                return;
            }
            self.hold_calls(calls, rhs);
            self.write_field(key, rhs);
            return;
        }
        // `d[k] = v` to an ACTIVE dict-builder records a `DictEntry` contribution
        // (so the loop becomes a `Map` of entries, converging with `{k:v for x}`).
        if self.try_record_index_assign(stmt, rhs, env) {
            return;
        }
        let rhs = self.held_before_target(kids[0], rhs, calls);
        // store into an index / computed target → an ordered effect. Element WRITES stay
        // ORDERED effects (order-sensitive — sound even when two indices alias at runtime).
        // Additionally version the `(base, index)` place for READ-forwarding (#337): a later
        // `base[index]` read in the same straight-line run sees `rhs`, distinguishing `swap`
        // from `clobber`. The write TARGET is built directly from base+index (NOT via `eval`,
        // which would forward a prior write into the place itself).
        if self.il.kind(kids[0]) == NodeKind::Index {
            let ik = self.il.children(kids[0]).to_vec();
            if ik.len() == 2 {
                let mut base = self.eval(ik[0], env);
                let mut index = self.eval(ik[1], env);
                let value_first = matches!(self.il.meta.lang, Lang::Python | Lang::Rust);
                if !value_first && self.reads_before_call.contains(&kids[0]) {
                    base = self.read_before_call(base);
                    index = self.read_before_call(index);
                }
                let place = self.mk(ValOp::Index, vec![base, index]);
                let st = self.mk(ValOp::Call(0), vec![place, rhs]);
                self.push_effect(st);
                self.record_index_write(base, index, rhs);
                return;
            }
        }
        let target = self.eval(kids[0], env);
        let st = self.mk(ValOp::Call(0), vec![target, rhs]);
        self.push_effect(st);
    }

    /// Python and Rust evaluate `f()` before `g()` in `xs[g()] = f()`, as if a variable held it.
    fn held_before_target(&mut self, target: NodeId, rhs: ValueId, calls: CallPoint) -> ValueId {
        let is_first = matches!(self.il.meta.lang, Lang::Python | Lang::Rust);
        if !is_first || !has_call(self.il, target) {
            return rhs;
        }
        self.hold_calls(calls, rhs);
        self.read_before_call(rhs)
    }

    pub(in crate::value_graph) fn process_if(
        &mut self,
        stmt: NodeId,
        env: &mut FxHashMap<u32, ValueId>,
    ) {
        let kids = self.il.children(stmt).to_vec();
        if kids.is_empty() {
            return;
        }
        // The condition is *not* a standalone sink: it is captured where it matters —
        // in the `Phi` merge of any variable the branches update, and in the path-guard
        // of any return/effect they perform. Emitting it separately would make a
        // statement-`if` that updates a variable (`if c { x = a }`) diverge from the
        // equivalent ternary (`x = a if c else x`), which has no such sink. (`cond` is
        // still evaluated — for the path stack and so its sub-values are interned.)
        let calls = self.call_point();
        let cond = self.eval(kids[0], env);
        self.test_failures(kids[0], cond, env);
        self.apply_condition_writes(kids[0], cond, env);
        let tested = self.test_calls(calls, cond);
        self.mark_early_reads(cond);
        let early_reads = self.early_reads.len();
        let calls = self.call_point();
        let reads = self.reads.clone();
        let effect_slot_base = self.effect_slot;

        let then_exits = self.iteration_exit_count();
        let mut env_then = env.clone();
        let then_effect_slot = if kids.len() >= 2 {
            self.effect_slot = effect_slot_base;
            let bound_order_base = self.bound_order_facts.len();
            self.record_bound_order_fact_for_condition(
                kids[0],
                BoundOrderGuardActivation::WhenTrue,
                env,
            );
            self.path.push(cond);
            self.process_stmt(kids[1], &mut env_then);
            self.path.pop();
            self.exits_happen_under(then_exits, cond);
            self.bound_order_facts.truncate(bound_order_base);
            self.effect_slot
        } else {
            effect_slot_base
        };
        let then_leaves = kids.len() >= 2 && self.branch_exits(kids[1]);
        let then_calls = self.take_branch_calls(calls, then_leaves);
        let then_reads = std::mem::replace(&mut self.reads, reads);
        self.early_reads.truncate(early_reads);
        let else_exits = self.iteration_exit_count();
        let mut env_else = env.clone();
        let else_effect_slot = if kids.len() >= 3 {
            self.effect_slot = effect_slot_base;
            let ncond = self.negated_condition(cond);
            let bound_order_base = self.bound_order_facts.len();
            self.record_bound_order_fact_for_condition(
                kids[0],
                BoundOrderGuardActivation::WhenFalse,
                env,
            );
            self.path.push(ncond);
            self.process_stmt(kids[2], &mut env_else);
            self.path.pop();
            self.exits_happen_under(else_exits, ncond);
            self.bound_order_facts.truncate(bound_order_base);
            self.effect_slot
        } else {
            effect_slot_base
        };
        self.effect_slot = then_effect_slot.max(else_effect_slot);
        self.early_reads.truncate(early_reads);
        let else_leaves = kids.len() >= 3 && self.branch_exits(kids[2]);
        let else_calls = self.take_branch_calls(calls, else_leaves);
        self.join_branch_calls(calls, then_calls);
        self.join_branch_calls(calls, else_calls);
        let mut then_reads = then_reads;
        self.show_reads_of_branches(&mut then_reads, &mut env_then, &mut env_else);
        self.join_reads(then_reads, then_leaves, else_leaves);
        if self.effect_slot == effect_slot_base {
            self.hold_tested_calls(tested);
        }

        // A branch that returns or ends the iteration does not reach the code after the `if`.
        if then_leaves && !else_leaves {
            *env = env_else;
            return;
        }
        if else_leaves && !then_leaves {
            *env = env_then;
            return;
        }
        let leaves = (then_leaves, else_leaves);
        self.join_variables(cond, &env_then, &env_else, leaves, env);
    }

    /// The variables after an `if` whose branches ended with `env_then` and `env_else`.
    fn join_variables(
        &mut self,
        cond: ValueId,
        env_then: &FxHashMap<u32, ValueId>,
        env_else: &FxHashMap<u32, ValueId>,
        (then_leaves, else_leaves): (bool, bool),
        env: &mut FxHashMap<u32, ValueId>,
    ) {
        // Merge: for each var that differs across branches, insert a Phi.
        let mut keys: Vec<u32> = env_then.keys().chain(env_else.keys()).copied().collect();
        keys.sort_unstable();
        keys.dedup();
        for cid in keys {
            let base = env.get(&cid).copied();
            let t = env_then.get(&cid).copied().or(base);
            let e = env_else.get(&cid).copied().or(base);
            match (t, e) {
                (Some(tv), Some(ev)) if tv == ev => {
                    env.insert(cid, tv);
                }
                (Some(tv), Some(ev)) => {
                    let phi = self.mk(ValOp::Phi, vec![cond, tv, ev]);
                    env.insert(cid, phi);
                }
                (Some(v), None) => {
                    let v = if else_leaves {
                        v
                    } else {
                        self.assigned_on_one_path(v, cond, true)
                    };
                    env.insert(cid, v);
                }
                (None, Some(v)) => {
                    let v = if then_leaves {
                        v
                    } else {
                        self.assigned_on_one_path(v, cond, false)
                    };
                    env.insert(cid, v);
                }
                (None, None) => {}
            }
        }
    }
}

fn has_call(il: &Il, node: NodeId) -> bool {
    il.kind(node) == NodeKind::Call || il.children(node).iter().any(|&kid| has_call(il, kid))
}
