use super::super::*;

impl<'a> Builder<'a> {
    /// The value of a callback body or of one branch of an expression-`if`, with assignments to
    /// local variables applied to `env`. A body that is not a plain computation (a loop, an
    /// effect, a missing `return`) is an opaque value keyed by its content and by the values
    /// that it reads, so it equals nothing but the same body over the same values.
    pub(in crate::value_graph) fn eval_block_return(
        &mut self,
        node: NodeId,
        env: &mut FxHashMap<u32, ValueId>,
    ) -> Option<ValueId> {
        let is_statement = matches!(
            self.il.kind(node),
            NodeKind::Block | NodeKind::Return | NodeKind::ExprStmt
        );
        if !is_statement {
            return Some(self.eval(node, env));
        }
        if let Some(value) = self.statements_value(&[node], env) {
            return Some(value);
        }
        let mut read: Vec<u32> = mentioned_cids(self.il, node).into_iter().collect();
        read.sort_unstable();
        let read = read.iter().filter_map(|cid| env.get(cid).copied());
        let args = read.collect();
        let content = self.valued_subtree_hash(node);
        Some(self.mk(ValOp::Opaque(combine(OPAQUE_BODY_TAG, content)), args))
    }

    /// The value that `stmts` return: the first `return` on each path, or the trailing
    /// expression where the language has implicit results. `None` when a statement does
    /// anything else than bind a local variable or choose between returned values.
    fn statements_value(
        &mut self,
        stmts: &[NodeId],
        env: &mut FxHashMap<u32, ValueId>,
    ) -> Option<ValueId> {
        let mut stmts = stmts.to_vec();
        let mut at = 0;
        while let Some(&stmt) = stmts.get(at) {
            at += 1;
            let is_last = at == stmts.len();
            let kids = self.il.children(stmt);
            match self.il.kind(stmt) {
                NodeKind::Block => {
                    stmts.splice(..at, kids.iter().copied());
                    at = 0;
                }
                NodeKind::Return => return kids.first().map(|&e| self.eval(e, env)),
                NodeKind::Assign => {
                    let &[target, value] = kids else {
                        return None;
                    };
                    let (NodeKind::Var, Payload::Cid(cid)) =
                        (self.il.kind(target), self.il.node(target).payload)
                    else {
                        return None;
                    };
                    let value = self.eval(value, env);
                    env.insert(cid, value);
                }
                NodeKind::ExprStmt if is_last && self.trailing_expression_is_result() => {
                    return kids.first().map(|&e| self.eval(e, env));
                }
                NodeKind::If if !is_last => {
                    return self.guarded_statements_value(stmt, &stmts[at..], env)
                }
                NodeKind::ExprStmt
                | NodeKind::Loop
                | NodeKind::Break
                | NodeKind::Continue
                | NodeKind::Throw
                | NodeKind::Try => return None,
                _ => return is_last.then(|| self.eval(stmt, env)),
            }
        }
        None
    }

    /// `if c { return a } rest` → `Phi(c, a, rest)`. A branch that can reach `rest` after
    /// changing a variable is left to the caller's opaque value.
    fn guarded_statements_value(
        &mut self,
        stmt: NodeId,
        rest: &[NodeId],
        env: &FxHashMap<u32, ValueId>,
    ) -> Option<ValueId> {
        let kids = self.il.children(stmt).to_vec();
        let (&cond, branches) = kids.split_first()?;
        let returns = |branch: Option<&NodeId>| branch.is_some_and(|&b| self.ends_in_return(b));
        let (then, els) = (branches.first(), branches.get(1));
        let (then_returns, else_returns) = (returns(then), returns(els));
        if !then_returns && !else_returns {
            return None;
        }
        let cond = self.eval(cond, env);
        let mut args = vec![cond];
        let calls = self.call_point();
        let mut other_calls = BranchCalls::default();
        for (branch, returns) in [(then, then_returns), (els, else_returns)] {
            let mut path: Vec<NodeId> = branch.copied().into_iter().collect();
            if !returns {
                path.extend_from_slice(rest);
            }
            other_calls = self.take_branch_calls(calls, false);
            args.push(self.statements_value(&path, &mut env.clone())?);
        }
        self.join_branch_calls(calls, other_calls);
        Some(self.mk(ValOp::Phi, args))
    }

    fn ends_in_return(&self, node: NodeId) -> bool {
        match self.il.kind(node) {
            NodeKind::Return => true,
            NodeKind::Block => {
                let last = self.il.children(node).last();
                last.is_some_and(|&last| self.ends_in_return(last))
            }
            _ => false,
        }
    }

    /// `|x| { x + 1 }` returns `x + 1`; `x => { x + 1; }` returns nothing.
    fn trailing_expression_is_result(&self) -> bool {
        matches!(self.il.meta.lang, Lang::Rust | Lang::Ruby | Lang::Swift)
    }
}
