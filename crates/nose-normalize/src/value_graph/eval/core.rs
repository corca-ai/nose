use super::super::*;

impl<'a> Builder<'a> {
    pub(in crate::value_graph) fn eval(
        &mut self,
        expr: NodeId,
        env: &FxHashMap<u32, ValueId>,
    ) -> ValueId {
        if matches!(self.il.kind(expr), NodeKind::Var | NodeKind::Lit) {
            return self.eval_unmemoized(expr, env);
        }
        // Special cases evaluate operands, reject the shape, and let the general path evaluate
        // them again, which doubled the work per nesting level (`a + -b + -c`, `x in list(…)`).
        let key = std::ptr::from_ref(env) as usize;
        match self.eval_memo.last() {
            Some(frame) if frame.env == key => {
                if let Some(&value) = frame.values.get(&expr) {
                    return value;
                }
                let value = self.eval_unmemoized(expr, env);
                if let Some(frame) = self.eval_memo.last_mut() {
                    frame.values.insert(expr, value);
                }
                value
            }
            _ => {
                self.eval_memo.push(EvalMemoFrame {
                    env: key,
                    values: FxHashMap::default(),
                });
                let value = self.eval_unmemoized(expr, env);
                self.eval_memo.pop();
                value
            }
        }
    }

    fn eval_unmemoized(&mut self, expr: NodeId, env: &FxHashMap<u32, ValueId>) -> ValueId {
        let changed = self.operand_env.get(&expr).cloned();
        let env = changed.as_deref().unwrap_or(env);
        if self.writing_operands.contains(&expr) {
            self.sequence_operands(expr, env);
        }
        // Track the enclosing source expression so EVERY node created while evaluating it (the top
        // node AND the intermediate nodes a reduce/map unfolds via `mk`) is stamped with its span
        // at creation — those intermediates are exactly what a heavy sub-DAG anchor points at.
        let prev = self.cur_span;
        self.cur_span = Some(self.il.node(expr).span);
        // Mirror `cur_span` for the opaque census (#391 probe): the save/restore makes the
        // current kind the node whose handler mints an `Opaque`, not a just-evaluated child.
        let prev_kind = self.cur_il_kind;
        self.cur_il_kind = Some(self.il.node(expr).kind);
        let mut v = self.eval_inner(expr, env);
        if self.writing_operands.contains(&expr) {
            v = self.keep_store_order(expr, v);
        }
        if self.reads_before_call.contains(&expr) {
            v = self.read_before_call(v);
        }
        if let Some(spans) = &mut self.witness_spans {
            spans.observe(v, self.il.node(expr).span);
        }
        self.cur_span = prev;
        self.cur_il_kind = prev_kind;
        v
    }
    /// Whether a `Raw` node is an async protocol boundary that the near channel models as a
    /// value-preserving wrapper. Exact admission still sees the original `Raw` IL node.
    pub(in crate::value_graph) fn is_async_protocol_raw(&self, payload: &Payload) -> bool {
        let Payload::Name(symbol) = payload else {
            return false;
        };
        matches!(
            self.interner.resolve(*symbol),
            "await" | "async_block" | "async_function"
        )
    }

    /// `x?` in Rust, `try x` in Swift and `yield x`: the operand is computed, and then the function
    /// may stop here for good or until its caller goes on.
    pub(in crate::value_graph) fn is_stopping_operator(&self, payload: &Payload) -> bool {
        let Payload::Name(name) = payload else {
            return false;
        };
        let name = self.interner.resolve(*name);
        matches!(name, "try" | "try!" | "try?" | "yield" | "yield_from")
    }

    /// The value of such an operator or of `await`. When it runs matters as it does for a call.
    fn stopping_value(&mut self, expr: NodeId, env: &FxHashMap<u32, ValueId>) -> ValueId {
        let Payload::Name(name) = self.il.node(expr).payload else {
            return self.mk(ValOp::Opaque(0), vec![]);
        };
        let mut args = vec![self.sentinel_const(self.interner.symbol_hash(name))];
        for &operand in self.il.children(expr) {
            args.push(self.eval(operand, env));
        }
        let value = self.mk(ValOp::Call(0), args);
        self.call_made(expr, value)
    }

    pub(in crate::value_graph) fn raw_is(&self, node: NodeId, word: &str) -> bool {
        matches!(self.il.node(node).payload, Payload::Name(name) if self.interner.resolve(name) == word)
    }

    pub(in crate::value_graph) fn async_protocol_value(&mut self, operand: ValueId) -> ValueId {
        if self.await_transparent {
            operand
        } else {
            self.mk(ValOp::Opaque(VG_PROTOCOL_AWAIT), vec![operand])
        }
    }

    fn eval_inner(&mut self, expr: NodeId, env: &FxHashMap<u32, ValueId>) -> ValueId {
        let node = *self.il.node(expr);
        if self.il.meta.lang == Lang::Ruby
            && matches!(node.kind, NodeKind::Lit | NodeKind::BinOp)
            && nose_semantics::source_literal_at_node(self.il, expr)
                == Some(nose_il::SourceLiteralKind::RubySymbol)
        {
            // Keep literal-name payloads readable by Ruby's redefinition guards,
            // while retaining the atom's distinct runtime kind in the graph.
            if let Payload::LitStr(hash) = node.payload {
                return self.mk_const(ConstKind::Symbol, hash);
            }
        }
        match node.kind {
            NodeKind::Var => self.eval_var_expr(expr, node.payload, env),
            NodeKind::Lit => self.eval_lit_expr(node.payload),
            NodeKind::BinOp => self.eval_binop_expr(expr, node.payload, env),
            NodeKind::UnOp => self.eval_unop_expr(expr, node.payload, env),
            NodeKind::Field => self.eval_field_expr(expr, node.payload, env),
            NodeKind::Index => self.eval_index_expr(expr, env),
            NodeKind::Call => self.eval_call_expr(expr, node.payload, env),
            NodeKind::HoF => self.eval_hof_expr(expr, node.payload, env),
            NodeKind::Seq => self.eval_seq_expr(expr, node.payload, env),
            NodeKind::If => self.eval_if_expr(expr, env),
            NodeKind::Lambda => {
                let (hash, captured) = self.unevaluated(expr, env);
                self.mk(ValOp::Lambda(hash), captured)
            }
            // `*xs` / `**xs` keep their operand's value under the marker, so the spread stays
            // distinct from the plain value and two different spreads stay distinct from each other.
            NodeKind::Splat => {
                let marker = match node.payload {
                    Payload::Name(s) => self.interner.symbol_hash(s),
                    _ => 0,
                };
                let operands = self.il.children(expr).to_vec();
                let values = operands.iter().map(|&v| self.eval(v, env)).collect();
                self.mk(ValOp::Opaque(combine(SPREAD_TAG, marker)), values)
            }
            // A keyword call argument `name=value` evaluated outside a call's own
            // kwarg handling (e.g. a kwarg that survived into an opaque position): key
            // it by the keyword name so `a=p` ≠ `b=p` and ≠ positional `p`.
            NodeKind::KwArg => {
                let name_hash = match node.payload {
                    Payload::Name(s) => self.interner.symbol_hash(s),
                    _ => 0,
                };
                let value = self
                    .il
                    .children(expr)
                    .first()
                    .map(|&v| self.eval(v, env))
                    .unwrap_or_else(|| self.mk(ValOp::Opaque(0), vec![]));
                self.mk(ValOp::KwArg(name_hash), vec![value])
            }
            // Async protocol wrappers (`await e`, Rust `async { ... }`, and async function
            // boundaries when evaluated in expression position) keep their operand as a child in
            // the witness build so async/sync twins can be labeled `async-mirror`. The fingerprint
            // build stays transparent for near-channel recall, while exact admission remains
            // closed because the original IL is still `Raw`.
            NodeKind::Raw if self.await_is_exact && self.raw_is(expr, "await") => {
                self.stopping_value(expr, env)
            }
            // It runs later, on what it reads here.
            NodeKind::Raw if self.await_is_exact && self.raw_is(expr, "async_block") => {
                let (hash, captured) = self.unevaluated(expr, env);
                self.mk(ValOp::Opaque(hash), captured)
            }
            NodeKind::Raw if self.is_async_protocol_raw(&node.payload) => {
                let operand = self
                    .il
                    .children(expr)
                    .first()
                    .map(|&v| self.eval(v, env))
                    .unwrap_or_else(|| self.mk(ValOp::Opaque(VG_PROTOCOL_AWAIT), vec![]));
                self.async_protocol_value(operand)
            }
            NodeKind::Raw if self.is_stopping_operator(&node.payload) => {
                self.stopping_value(expr, env)
            }
            // Any other unlowered / unhandled construct — notably `Raw`, which wraps a
            // macro, C compound literal, `#ifdef`, parse-ERROR, etc. Key it by its full
            // subtree hash (surface kind + lowered children), exactly like `Lambda`, so
            // behaviorally-different unlowered constructs produce DIFFERENT fingerprints.
            // A positional opaque counter collapsed them (e.g. two distinct C compound
            // literals → one fingerprint = an unsound false merge the interpreter oracle
            // can't catch, since `Raw` is uninterpretable). Identical constructs converge.
            // Nothing exact is claimed about it, so the calls it reads need no position.
            NodeKind::Raw => {
                for value in self.captured_values(expr, env) {
                    self.use_calls(value);
                }
                let hash = self.subtree_hash(expr);
                self.mk(ValOp::Opaque(hash), vec![])
            }
            NodeKind::HtmlElement | NodeKind::HtmlControl
                if crate::markup_reads_names(self.il, self.interner, expr) =>
            {
                self.source_salted_opaque(expr, MARKUP_TAG, env)
            }
            NodeKind::Assign => self.eval_assign_expr(expr, env),
            // A statement-like node in value position (a Rust `loop` that breaks with a value, a
            // JS `f(y = x)`) can still be exact-safe, so its literals and the values it reads
            // must stay visible: the subtree hash alone names variables, not what they hold.
            _ => {
                let (hash, captured) = self.unevaluated(expr, env);
                self.mk(ValOp::Opaque(hash), captured)
            }
        }
    }

    fn eval_unop_expr(
        &mut self,
        expr: NodeId,
        payload: Payload,
        env: &FxHashMap<u32, ValueId>,
    ) -> ValueId {
        let kids = self.il.children(expr).to_vec();
        let mut a: Vec<ValueId> = kids.iter().map(|&k| self.eval(k, env)).collect();
        let op = op_code(payload);
        // JS `~x` is `~ToInt32(x)`, an int32 — narrow the operand so it fingerprints
        // distinctly from arbitrary-precision `~` (#283-D).
        if op == Op::BitNot as u32 {
            for v in a.iter_mut() {
                *v = self.js_int32_narrow(*v);
            }
        }
        self.mk(ValOp::Un(op), a)
    }

    /// `(x = f())` is what `x` holds from here on. `(o.x = f())` runs the call as well.
    fn eval_assign_expr(&mut self, expr: NodeId, env: &FxHashMap<u32, ValueId>) -> ValueId {
        if self.sets_variable(expr) {
            return self.eval(self.il.children(expr)[1], env);
        }
        let (hash, mut args) = self.unevaluated(expr, env);
        for &kid in self.il.children(expr) {
            args.push(self.eval(kid, env));
        }
        let store = self.mk(ValOp::Opaque(hash), args);
        // Like a call it has an effect, once and in its place.
        self.call_made(expr, store)
    }

    /// Whether `assignment` gives one variable a value. A Rust assignment is `()`.
    fn sets_variable(&self, assignment: NodeId) -> bool {
        let kids = self.il.children(assignment);
        self.il.meta.lang != Lang::Rust
            && kids.len() == 2
            && matches!(self.il.node(kids[0]).payload, Payload::Cid(_))
            && self.il.kind(kids[0]) == NodeKind::Var
    }

    /// The values that an unevaluated construct reads from its surroundings, once per variable in
    /// source order. Variables bound inside the construct are absent from `env`.
    pub(in crate::value_graph) fn captured_values(
        &self,
        expr: NodeId,
        env: &FxHashMap<u32, ValueId>,
    ) -> Vec<ValueId> {
        let mut seen = FxHashSet::default();
        let mut values = Vec::new();
        let mut stack = vec![expr];
        while let Some(node) = stack.pop() {
            if let (NodeKind::Var, Payload::Cid(cid)) =
                (self.il.kind(node), self.il.node(node).payload)
            {
                if let Some(&value) = env.get(&cid) {
                    if seen.insert(cid) {
                        values.push(value);
                    }
                }
            }
            stack.extend(self.il.children(node).iter().rev());
        }
        values
    }
}
