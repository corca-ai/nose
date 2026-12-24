//! `try` statements: the protected body, its handler, and `finally`.

use super::super::*;

const NESTED_HANDLER_TAG: u64 = 0x4841_4E44_4C45_5232;

impl<'a> Builder<'a> {
    pub(super) fn process_try(&mut self, stmt: NodeId, env: &mut FxHashMap<u32, ValueId>) {
        let kids = self.il.children(stmt).to_vec();
        let Some((&body, rest)) = kids.split_first() else {
            return;
        };
        // Frontends lower to `[body, handler, finally?]`. Without a clause the handler
        // rethrows; an empty one swallows the error.
        let (handler, finally) = (rest.first().copied(), rest.get(1).copied());
        if let (Some(handler), None) = (handler, finally) {
            if !self.handler_tests_exception(handler)
                && (self.is_effect_free_static_err_body(body, env)
                    || (!self.branch_returns(body) && self.is_effect_free_throw_body(body)))
            {
                self.process_stmt(handler, env);
                return;
            }
        }
        let entry = env.clone();
        let body_sinks = self.sinks.len();
        self.process_stmt(body, env);
        // Erasing the handlers is sound ONLY when the body provably cannot raise
        // (`try { return 1 }` — the pinned no-throw convention). A body that evaluates
        // throw-capable expressions (`return x+1` can TypeError in Python) keeps them as
        // the EXCEPTIONAL path: processed under a synthetic exception guard so their sinks
        // join the multiset distinctly — `try {return x+1} except {return x}` does not
        // fingerprint as the bare `return x+1` (#210).
        let throw_free = self.branch_returns(body) && self.branch_returns_throw_free(body);
        if let Some(handler) = handler.filter(|_| !throw_free) {
            self.sink_region(sentinel::TRY_BODY, body_sinks, &entry, env);
            self.process_handler(body, handler, &entry, env);
        }
        if let Some(finally) = finally {
            let entry = env.clone();
            let finally_sinks = self.sinks.len();
            self.process_stmt(finally, env);
            self.sink_region(sentinel::FINALLY, finally_sinks, &entry, env);
        }
    }

    /// The handler starts from a state in which the body ran only partly, and joins the
    /// normal path when it falls through.
    fn process_handler(
        &mut self,
        body: NodeId,
        handler: NodeId,
        entry: &FxHashMap<u32, ValueId>,
        env: &mut FxHashMap<u32, ValueId>,
    ) {
        let mut caught = self.sentinel_const(sentinel::EXC);
        while self.path.contains(&caught) {
            caught = self.mk(ValOp::Seq(NESTED_HANDLER_TAG), vec![caught]);
        }
        let mut raised = env.clone();
        self.join_env(caught, entry, &mut raised);
        let exits = self.iteration_exit_count();
        self.path.push(caught);
        self.process_stmt(handler, &mut raised);
        self.path.pop();
        self.exits_happen_under(exits, caught);
        if self.branch_exits(handler) {
            return;
        }
        if self.branch_returns(body) {
            *env = raised;
        } else {
            self.join_env(caught, &raised, env);
        }
    }

    /// `env[x] = caught ? other[x] : env[x]` for every variable the two disagree on.
    fn join_env(
        &mut self,
        caught: ValueId,
        other: &FxHashMap<u32, ValueId>,
        env: &mut FxHashMap<u32, ValueId>,
    ) {
        let mut cids: Vec<u32> = other.keys().chain(env.keys()).copied().collect();
        cids.sort_unstable();
        cids.dedup();
        for cid in cids {
            let (raised, normal) = (other.get(&cid).copied(), env.get(&cid).copied());
            if raised == normal {
                continue;
            }
            let unset = self.sentinel_const(sentinel::BOTTOM);
            let phi = self.mk(
                ValOp::Phi,
                vec![caught, raised.unwrap_or(unset), normal.unwrap_or(unset)],
            );
            env.insert(cid, phi);
        }
    }

    /// Record which effects and assignments a protected body or a `finally` holds: `try { a();
    /// b() }` protects `b()`, `try { a() } …; b()` does not, and an empty handler still
    /// swallows the error.
    fn sink_region(
        &mut self,
        marker: u64,
        first_sink: usize,
        before: &FxHashMap<u32, ValueId>,
        after: &FxHashMap<u32, ValueId>,
    ) {
        let mut region = vec![self.sentinel_const(marker)];
        region.extend(self.sinks[first_sink..].iter().map(|sink| sink.value));
        let mut assigned: Vec<(u32, ValueId)> = after
            .iter()
            .filter(|&(cid, value)| before.get(cid) != Some(value))
            .map(|(&cid, &value)| (cid, value))
            .collect();
        assigned.sort_unstable();
        region.extend(assigned.into_iter().map(|(_, value)| value));
        let value = self.mk(ValOp::Call(0), region);
        let value = self.guarded(value);
        self.sinks.push(Sink::new(SinkKind::Cond, value));
    }
}
