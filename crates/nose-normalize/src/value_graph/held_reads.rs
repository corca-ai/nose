//! What a variable still holds of a place that may have changed since.
//!
//! `n = self.count; self.reset(); return n` returns the old count, but its value `self.count`
//! is also what `self.reset(); return self.count` returns. A variable that is read after an
//! effect therefore shows when it was bound. A call without a contract is an effect to the
//! statements after its own.

use super::objects::Objects;
use super::*;

#[derive(Clone, Default)]
pub(super) struct HeldReads {
    /// The number of effects so far on the current path.
    effects: u32,
    /// Whether the current statement made a call, which is an effect to the next one.
    pub(super) call_made: bool,
    /// That number at the last binding of each variable.
    bound: FxHashMap<u32, u32>,
    pub(super) objects: Objects,
}

impl HeldReads {
    pub(super) fn effects(&self) -> u32 {
        self.effects
    }

    /// The same with the calls of the current statement.
    pub(super) fn effects_so_far(&self) -> u32 {
        self.effects + u32::from(self.call_made)
    }
}

impl<'a> Builder<'a> {
    pub(super) fn hold_reads(&mut self, cid: u32) {
        self.end_calls();
        self.reads.bound.insert(cid, self.reads.effects);
    }

    /// The variables that a loop changed have their values from its end. One that it set to what it
    /// held `before` may still have that from then.
    pub(super) fn hold_changed_reads(
        &mut self,
        (before, reads): (&FxHashMap<u32, ValueId>, &HeldReads),
        after: &FxHashMap<u32, ValueId>,
    ) {
        self.end_calls();
        if self.reads.effects != reads.effects {
            self.pass_effect();
        }
        for (cid, value) in after {
            if before.get(cid) != Some(value) {
                self.hold_reads(*cid);
            } else if let Some(&at) = reads.bound.get(cid) {
                self.reads.bound.insert(*cid, at);
            }
        }
    }

    /// At the end of an `if`: a variable that the branches leave with different values, or bound at different times, shows in
    /// each when it was bound there. The code after it cannot tell which one ran.
    pub(super) fn show_reads_of_branches(
        &mut self,
        then: &mut HeldReads,
        env_then: &mut FxHashMap<u32, ValueId>,
        env_else: &mut FxHashMap<u32, ValueId>,
    ) {
        if then.bound.is_empty() && self.reads.bound.is_empty() {
            return;
        }
        let effects = then.effects.max(self.reads.effects);
        for (cid, in_then) in env_then {
            let rebound = then.bound.get(cid) != self.reads.bound.get(cid);
            let differ = |value: &&mut ValueId| rebound || *value != in_then;
            let Some(in_else) = env_else.get_mut(cid).filter(differ) else {
                continue;
            };
            if let Some(at) = then
                .bound
                .insert(*cid, effects)
                .filter(|&at| at < then.effects)
            {
                *in_then = self.read_earlier(*in_then, at);
            }
            let bound = self.reads.bound.insert(*cid, effects);
            if let Some(at) = bound.filter(|&at| at < self.reads.effects) {
                *in_else = self.read_earlier(*in_else, at);
            }
        }
    }

    pub(super) fn pass_effect(&mut self) {
        self.reads.effects += 1;
    }

    /// The code from here on runs after the calls so far.
    pub(super) fn end_calls(&mut self) {
        if std::mem::take(&mut self.reads.call_made) {
            self.pass_effect();
        }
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
                then.call_made |= self.reads.call_made;
                then.objects.join(&self.reads.objects);
                self.reads = then;
            }
        }
    }

    /// The value of the variable `cid`, which was bound to `value`.
    pub(super) fn held_value(&mut self, cid: u32, value: ValueId) -> ValueId {
        match self.reads.bound.get(&cid) {
            Some(&at) if at < self.reads.effects_so_far() => self.read_earlier(value, at),
            _ => value,
        }
    }

    /// The value of an operand that is evaluated before a call beside it. It is what a variable
    /// bound to it before the statement holds.
    pub(super) fn read_before_call(&mut self, expr: NodeId, value: ValueId) -> ValueId {
        // Go and C leave open which of the two comes first, unless a variable has the value already.
        let at = match self.il.meta.lang {
            Lang::Go | Lang::C if self.il.var_cid(expr).is_none() => u32::MAX,
            _ => self.reads.effects,
        };
        self.read_earlier(value, at)
    }

    /// The value inside a [`Self::read_earlier`], which is no larger computation than that.
    pub(super) fn read_value(&self, value: ValueId) -> Option<ValueId> {
        let node = &self.nodes[value as usize];
        let (&ValOp::Call(0), &[marker, read, _]) = (&node.op, node.args.as_slice()) else {
            return None;
        };
        let earlier = ValOp::Const {
            kind: ConstKind::Sentinel,
            bits: sentinel::READ_EARLIER,
        };
        (self.nodes[marker as usize].op == earlier).then_some(read)
    }

    fn read_earlier(&mut self, value: ValueId, at: u32) -> ValueId {
        if !self.shows_read[value as usize] {
            return value;
        }
        if let Some(&done) = self.earlier_reads.get(&(value, at)) {
            return done;
        }
        let node = &self.nodes[value as usize];
        let (op, args) = (node.op.clone(), node.args.clone());
        let earlier = if self.reads_place(&op, &args) {
            let kind = self.sentinel_const(sentinel::READ_EARLIER);
            let at = self.int_const(at);
            self.mk(ValOp::Call(0), vec![kind, value, at])
        } else if self.is_made_of_parts(&op, &args) {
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

    /// Whether a value of this kind is what a place held, or has a part that is.
    pub(super) fn shows_read_within(&self, op: &ValOp, args: &[ValueId]) -> bool {
        self.reads_place(op, args)
            || self.is_made_of_parts(op, args)
                && args.iter().any(|&part| self.shows_read[part as usize])
    }

    /// Whether the time of a read in a part of the value is that of the part.
    fn is_made_of_parts(&self, op: &ValOp, args: &[ValueId]) -> bool {
        match op {
            // What a loop made, once per element.
            ValOp::Elem(_) => matches!(self.nodes[args[0] as usize].op, ValOp::Opaque(_)),
            ValOp::Bin(_)
            | ValOp::Un(_)
            | ValOp::Phi
            | ValOp::Seq(_)
            | ValOp::KwArg(_)
            | ValOp::Opaque(_)
            | ValOp::Call(1..) => true,
            _ => false,
        }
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
            ValOp::Input(key) => self.outer_variables.contains(key),
            ValOp::Index => !matches!(operand(1), Some(ValOp::Idx(_))),
            ValOp::Bin(op) => *op == Op::In as u32,
            // `sum(xs)`, `[f(x) for x in xs]` and what a loop over `xs` made read its elements.
            ValOp::Reduce(_) | ValOp::Hof(_) | ValOp::Recurrence(_) => true,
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
