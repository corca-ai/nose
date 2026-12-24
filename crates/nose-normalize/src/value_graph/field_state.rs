//! Evidence-gated same-unit field state for value-graph construction.
//!
//! proof-obligation: normalize.value_graph.field_writes
// proof-claim: nose.claim.normalize.value_graph.field_writes

use super::*;
use nose_semantics::{
    exact_java_this_field, exact_java_this_var, exact_self_field_write_assignment,
};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct FieldStateKey {
    receiver: ValueId,
    field: u64,
}

impl<'a> Builder<'a> {
    /// Flush accumulated exact field writes to sinks: one (receiver, field-name, final-value)
    /// sink per distinct proven place, in canonical place order. See `field_env`.
    pub(super) fn flush_fields(&mut self) {
        let mut entries: Vec<(FieldStateKey, ValueId)> = self.field_env.drain().collect();
        entries.sort_unstable_by_key(|(key, _)| {
            (
                self.vhash[key.receiver as usize],
                key.field,
                key.receiver as u64,
            )
        });
        for (key, v) in entries {
            let f = self.mk(ValOp::Field(key.field), vec![key.receiver, v]);
            self.sinks.push(Sink::new(SinkKind::Effect, f));
        }
    }

    /// Store `rhs` in a place. Under a branch condition the earlier value stays on the other
    /// path.
    pub(super) fn write_field(&mut self, key: FieldStateKey, rhs: ValueId) {
        let value = match (self.field_env.get(&key).copied(), self.path_cond()) {
            (_, None) => rhs,
            (None, Some(_)) => self.guarded(rhs),
            (Some(earlier), Some(taken)) => {
                let (condition, holds) = self.without_negation(taken);
                let earlier = self.phi_arm(earlier, condition, !holds);
                let arms = if holds {
                    vec![condition, rhs, earlier]
                } else {
                    vec![condition, earlier, rhs]
                };
                self.mk(ValOp::Phi, arms)
            }
        };
        self.field_env.insert(key, value);
    }

    /// The part of `value` that is left once `condition` is known to be `holds`.
    fn phi_arm(&self, mut value: ValueId, condition: ValueId, holds: bool) -> ValueId {
        while let ValNode {
            op: ValOp::Phi,
            args,
        } = &self.nodes[value as usize]
        {
            let &[test, when_true, when_false] = args.as_slice() else {
                break;
            };
            let (test, polarity) = self.without_negation(test);
            if test != condition {
                break;
            }
            value = if polarity == holds {
                when_true
            } else {
                when_false
            };
        }
        value
    }

    /// `(c, false)` for `not c`, otherwise `(value, true)`.
    fn without_negation(&self, value: ValueId) -> (ValueId, bool) {
        match &self.nodes[value as usize] {
            ValNode {
                op: ValOp::Un(op),
                args,
            } if *op == Op::Not as u32 && args.len() == 1 => (args[0], false),
            _ => (value, true),
        }
    }

    /// Enter a loop body. A place it writes holds an earlier iteration's value there, not the
    /// value from before the loop. Returns the state for [`Self::leave_loop_fields`].
    pub(super) fn enter_loop_fields(&mut self, body: NodeId) -> FxHashMap<FieldStateKey, ValueId> {
        let before = self.field_env.clone();
        let mut stack = vec![body];
        while let (Some(node), false) = (stack.pop(), self.field_env.is_empty()) {
            let kids = self.il.children(node);
            stack.extend_from_slice(kids);
            if self.il.kind(node) == NodeKind::Assign {
                if let Some(key) = self.exact_field_write_state_key(node, kids[0]) {
                    self.field_env.remove(&key);
                }
            }
        }
        before
    }

    /// Leave a loop: what its body stored holds only if the loop ran.
    pub(super) fn leave_loop_fields(
        &mut self,
        ran: Option<ValueId>,
        mut before: FxHashMap<FieldStateKey, ValueId>,
    ) {
        let mut stored: Vec<(FieldStateKey, ValueId)> = self
            .field_env
            .drain()
            .filter(|(key, value)| before.get(key) != Some(value))
            .collect();
        stored.sort_unstable_by_key(|&(key, _)| (key.receiver, key.field));
        for (key, value) in stored {
            let ran = ran.unwrap_or_else(|| self.sentinel_const(sentinel::LOOP_UPDATE));
            let earlier = before.get(&key).copied();
            let earlier = earlier.unwrap_or_else(|| self.sentinel_const(sentinel::BOTTOM));
            let value = self.mk(ValOp::Phi, vec![ran, value, earlier]);
            before.insert(key, value);
        }
        self.field_env = before;
    }

    pub(super) fn exact_field_write_state_key(
        &mut self,
        assign: NodeId,
        target: NodeId,
    ) -> Option<FieldStateKey> {
        if !exact_self_field_write_assignment(self.il, self.interner, assign) {
            return None;
        }
        self.exact_field_state_key(target)
    }

    pub(super) fn exact_field_state_key(&mut self, target: NodeId) -> Option<FieldStateKey> {
        if self.il.kind(target) != NodeKind::Field {
            return None;
        }
        if !exact_java_this_field(self.il, self.interner, target) {
            return None;
        }
        let Payload::Name(field) = self.il.node(target).payload else {
            return None;
        };
        let receiver = self.il.children(target).first().copied()?;
        let receiver = self.exact_var_place_value(receiver)?;
        Some(FieldStateKey {
            receiver,
            field: self.interner.symbol_hash(field),
        })
    }

    fn exact_var_place_value(&mut self, node: NodeId) -> Option<ValueId> {
        if !exact_java_this_var(self.il, self.interner, node) {
            return None;
        }
        self.var_place_value(node)
    }

    fn var_place_value(&mut self, node: NodeId) -> Option<ValueId> {
        match self.il.node(node).payload {
            Payload::Cid(cid) => Some(self.mk(ValOp::Input(cid), vec![])),
            Payload::Name(name) => Some(self.mk(ValOp::Input(self.free_name_key(name)), vec![])),
            _ => None,
        }
    }
}
