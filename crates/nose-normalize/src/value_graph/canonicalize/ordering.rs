use super::super::*;

impl<'a> Builder<'a> {
    pub(super) fn order_bin_operands(&mut self, op: &mut ValOp, args: &mut [ValueId]) {
        let ValOp::Bin(opc) = *op else { return };
        // Canonicalize comparison DIRECTION: `a > b` ≡ `b < a`, `a >= b` ≡ `b <= a`.
        // Reduce the >/>= family to </<= with swapped operands so a guard converges
        // however it was written or negated (`0 < v`, `v > 0`, `!(v <= 0)` all become
        // one node). Language-agnostic and sound (total order). This is what lets a
        // `reduce(λa,v: a+v if v>0 else a, …)` fold converge with its loop, whose
        // guard may lower to the mirror comparison. `algebra` applies the same rule to calls
        // whose order would change.
        if args.len() == 2
            && (opc == Op::Gt as u32 || opc == Op::Ge as u32)
            && self.comparison_law_enabled(ComparisonLaw::DirectionCanon)
            && self.sides_may_swap(args[0], args[1])
        {
            if opc == Op::Gt as u32 {
                *op = ValOp::Bin(Op::Lt as u32);
                args.swap(0, 1);
            } else {
                *op = ValOp::Bin(Op::Le as u32);
                args.swap(0, 1);
            }
        }
        // Canonicalize commutative operands by structural hash. The commute is gated per op
        // (`ac_chain_commutes`): `+` is held ordered when an operand is PROVEN string/list
        // (concat, `s + x` ≠ `x + s`, #283-C) and `*` when it could be a Ruby string/list
        // repetition (`"ab" * 3` ≠ `3 * "ab"`, series 9) — both distinguished by the
        // free-monoid oracle. Unknown operands keep commuting (optimistic, oracle-checked),
        // so the common untyped numeric case is unaffected; `& | ^`, `==`/`!=`, min/max all
        // Err-or-symmetric regardless of order and stay safe.
        if let ValOp::Bin(o) = *op {
            if is_commutative(o)
                && args.len() == 2
                && self.ac_chain_commutes(o, args, ValueLaw::AddCommutativity)
                && if o == Op::Eq as u32 || o == Op::Ne as u32 {
                    self.sides_may_swap(args[0], args[1])
                } else {
                    self.reorder_safe(args[0]) && self.reorder_safe(args[1])
                }
                && self.vhash[args[0] as usize] > self.vhash[args[1] as usize]
            {
                args.swap(0, 1);
            }
        }
    }
    /// Whether no unproven call on one side of a comparison runs before instead of after
    /// something on the other side that can observe it. A place that is read before the call
    /// shows that already.
    pub(in crate::value_graph) fn sides_may_swap(&mut self, left: ValueId, right: ValueId) -> bool {
        if self.reorder_safe(left) && self.reorder_safe(right) {
            return true;
        }
        let calls = |op: &ValOp| {
            matches!(op, ValOp::Call(tag) if *tag == 0
                || *tag == builtin_tag(Builtin::Print)
                || *tag == builtin_tag(Builtin::Append))
                || matches!(op, ValOp::Opaque(tag) if *tag != UNSET_TAG)
        };
        let observes = |op: &ValOp| {
            matches!(op, ValOp::Call(0) | ValOp::Hof(_) | ValOp::Opaque(_)) || is_division(op)
        };
        !(self.any_in_value(left, calls) && self.any_in_value(right, observes)
            || self.any_in_value(right, calls) && self.any_in_value(left, observes))
    }
    pub(in crate::value_graph) fn any_in_value(
        &self,
        value: ValueId,
        holds: impl Fn(&ValOp) -> bool,
    ) -> bool {
        let mut seen = FxHashSet::default();
        let mut stack = vec![value];
        while let Some(n) = stack.pop() {
            if !seen.insert(n) {
                continue;
            }
            let node = &self.nodes[n as usize];
            if holds(&node.op) {
                return true;
            }
            stack.extend(node.args.iter().copied());
        }
        false
    }
    /// Effect-free ⇒ safe to reorder past a sibling operand. A subtree with a
    /// call/HOF/lambda/opaque node can carry an observable effect whose order the
    /// interpreter tracks, so it is held in place (coevo §CE / §AS).
    pub(in crate::value_graph) fn reorder_safe(&mut self, v: ValueId) -> bool {
        if let Some(&safe) = self.reorder_safe_cache.get(&v) {
            return safe;
        }
        let mut seen = FxHashSet::default();
        let mut stack = vec![v];
        let mut safe = true;
        while let Some(n) = stack.pop() {
            if !seen.insert(n) {
                continue;
            }
            // A long chain asks for each of its prefixes.
            match self.reorder_safe_cache.get(&n) {
                Some(true) => continue,
                Some(false) => {
                    safe = false;
                    break;
                }
                None => {}
            }
            match self.nodes[n as usize].op {
                ValOp::Call(_)
                | ValOp::Hof(_)
                | ValOp::Lambda(_)
                | ValOp::Loop(_)
                | ValOp::Recurrence(_)
                | ValOp::Opaque(_) => {
                    safe = false;
                    break;
                }
                _ => {}
            }
            stack.extend(self.nodes[n as usize].args.iter().copied());
        }
        self.reorder_safe_cache.insert(v, safe);
        safe
    }
}
