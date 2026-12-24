//! What a variable still holds of a place that may have changed since.
//!
//! `n = self.count; self.reset(); return n` returns the old count, but its value `self.count`
//! is also what `self.reset(); return self.count` returns. A variable that is read after an
//! effect therefore shows when it was bound. Only effects count: a call whose result is used
//! runs where its value is, see `call_order.rs`.

use super::*;

#[derive(Clone, Default)]
pub(super) struct HeldReads {
    /// The number of effects so far on the current path.
    effects: u32,
    /// That number at the last binding of each variable.
    bound: FxHashMap<u32, u32>,
}

impl<'a> Builder<'a> {
    pub(super) fn hold_reads(&mut self, cid: u32) {
        self.reads.bound.insert(cid, self.reads.effects);
    }

    pub(super) fn pass_effect(&mut self) {
        self.reads.effects += 1;
    }

    /// After `if`: what holds on the branches that reach the next statement.
    pub(super) fn join_reads(&mut self, mut then: HeldReads, then_leaves: bool, else_leaves: bool) {
        match (then_leaves, else_leaves) {
            (true, false) => {}
            (false, true) => self.reads = then,
            _ => {
                for (&cid, &at) in &self.reads.bound {
                    let bound = then.bound.entry(cid).or_insert(at);
                    *bound = at.min(*bound);
                }
                then.effects = then.effects.max(self.reads.effects);
                self.reads = then;
            }
        }
    }

    /// The value of the variable `cid`, which was bound to `value`.
    pub(super) fn held_value(&mut self, cid: u32, value: ValueId) -> ValueId {
        match self.reads.bound.get(&cid) {
            Some(&at) if at < self.reads.effects => self.read_earlier(value, at),
            _ => value,
        }
    }

    fn read_earlier(&mut self, value: ValueId, at: u32) -> ValueId {
        if let Some(&done) = self.earlier_reads.get(&(value, at)) {
            return done;
        }
        let node = &self.nodes[value as usize];
        let (op, args) = (node.op.clone(), node.args.clone());
        let earlier = if self.reads_place(&op, &args) {
            let kind = self.sentinel_const(sentinel::READ_EARLIER);
            let at = self.int_const(at);
            self.mk(ValOp::Call(0), vec![kind, value, at])
        } else if matches!(
            op,
            ValOp::Bin(_) | ValOp::Un(_) | ValOp::Phi | ValOp::Seq(_)
        ) {
            let changed: Vec<ValueId> = args.iter().map(|&v| self.read_earlier(v, at)).collect();
            if changed == args {
                value
            } else {
                self.mk(op, changed)
            }
        } else {
            value
        };
        self.earlier_reads.insert((value, at), earlier);
        earlier
    }

    /// Whether the value is what a place held when it was evaluated.
    fn reads_place(&self, op: &ValOp, args: &[ValueId]) -> bool {
        let operand = |at: usize| args.get(at).map(|&v| &self.nodes[v as usize].op);
        match op {
            // A member of an imported module is as good as a constant.
            ValOp::Field(_) => !matches!(
                operand(0),
                Some(ValOp::ImportNamespace { .. } | ValOp::ImportBinding { .. })
            ),
            // `x = xs[i]` in a loop over the indices is the loop's element.
            ValOp::Index => !matches!(operand(1), Some(ValOp::Idx(_))),
            ValOp::Bin(op) => *op == Op::In as u32,
            ValOp::Call(tag) => [
                Builtin::Len,
                Builtin::Contains,
                Builtin::IsEmpty,
                Builtin::GetOrDefault,
                Builtin::Keys,
            ]
            .iter()
            .any(|&builtin| *tag == builtin_tag(builtin)),
            _ => false,
        }
    }
}
