//! Variables that change in the middle of an expression.
//!
//! `log(p++)`, `if ((c = next()) > 0)`, `if m := match(s)` and `run(func() { err = do() })` all
//! change a variable without an assignment statement. Evaluating an expression leaves the
//! environment alone, so a later read saw the old value, and `log(p++); return p` equalled the
//! function that returns `p` from before the increment.
//!
//! These writes are applied after the expression was evaluated. Where it is unknown whether or
//! when a write happens, the variable gets a value of its own that still names the old one.

use super::super::inside::{is_statement_list, Inside};
use super::super::*;
use super::loop_results::{INDEX_EXIT_KEY, LOOP_EXIT_KEY};
use crate::state_reads::{
    in_evaluation_order, reads_own_state, runs_closures, runs_unknown_code, use_of_closure,
};
use crate::variable_writes::{
    closure_writes, may_skip_operands, reference_argument, stored_references, written_variables,
};

/// `[value, position]`: a variable that a pattern takes out of a value.
const DESTRUCTURED_TAG: u64 = 0x4445_5354_5255;
/// `[old, new]`: a write on only one path of the expression.
const MAYBE_WRITTEN_TAG: u64 = 0x4D41_5942_4557;
/// `[result]`: an operator whose operand reads memory after an earlier operand stored to it.
const READ_AFTER_STORE_TAG: u64 = 0x5245_4144_5354;
/// `[old, closure, position]`: a closure that assigns the variable exists.
const CAPTURED_TAG: u64 = 0x4341_5054_5552;
/// `[old]`: a call that may have run such a closure.
const CALLED_TAG: u64 = 0x4341_4C4C_4544;
/// `[old, call, position]`: the variable was passed by reference.
const PASSED_TAG: u64 = 0x5041_5353_4544;

/// What an expression does that an operand beside it can notice.
#[derive(Clone, Copy, Default)]
pub(in crate::value_graph) struct OperandUse {
    writes: bool,
    reads: bool,
    calls: bool,
}

impl<'a> Builder<'a> {
    /// Note the expressions below `node` with an operand that reads what an earlier operand wrote,
    /// as in `(c = next()) && c != end`, and the operands that read state before a later one makes
    /// a call, as in `[t.at, t.next()]`.
    pub(super) fn note_operand_writes(&mut self, node: NodeId) -> OperandUse {
        let inside = self.inside(node);
        if !inside.has(Inside::WRITE | Inside::UNKNOWN_CODE | Inside::LAMBDA) {
            return OperandUse {
                reads: inside.has(Inside::READ),
                ..OperandUse::default()
            };
        }
        let kids = self.il.children(node);
        let mut all = OperandUse::default();
        let mut read_later = false;
        let readers = self.operand_readers.len();
        for (position, kid) in in_evaluation_order(self.il, node) {
            read_later |= all.writes;
            let runs = self.il.kind(kid) == NodeKind::Lambda && runs_closures(self.il, node);
            let mut used = self.note_operand_writes(kid);
            if runs {
                (used.calls, used.reads) = use_of_closure(self.il, kid);
            }
            if used.calls {
                if self.reads_before_call.is_empty() {
                    self.reads_before_call.reserve(64);
                }
                self.reads_before_call
                    .extend(self.operand_readers.drain(readers..));
            }
            // `a.b.push(f(x))` is `y = f(x); a.b.push(y)` by convention.
            let callee = position == 0 && self.il.kind(node) == NodeKind::Call;
            // Nothing is left of the condition when a branch runs, as after an `if` statement.
            let condition = position == 0 && self.il.kind(node) == NodeKind::If;
            if used.reads && !callee && !condition {
                self.operand_readers.push(kid);
            }
            all.writes |= used.writes;
            all.reads |= used.reads;
            all.calls |= used.calls;
        }
        self.operand_readers.truncate(readers);
        all.writes = match self.il.kind(node) {
            NodeKind::Assign => true,
            kind if is_statement_list(kind) => return OperandUse::default(),
            _ => {
                if read_later {
                    self.writing_operands.insert(node);
                }
                let passed = |&kid: &NodeId| reference_argument(self.il, self.interner, kid);
                let is_call = self.il.kind(node) == NodeKind::Call;
                all.writes || (is_call && kids.iter().any(|kid| passed(kid).is_some()))
            }
        };
        // What a variable holds may be a part of an object: `n = o.n; [n, o.go()]`.
        all.reads |= reads_own_state(self.il, node) || self.il.var_cid(node).is_some();
        all.calls |= runs_unknown_code(self.il, node);
        all
    }

    /// Keep the operand order of `o[0]++ * o[0]`: both reads of `o[0]` are one value here, but
    /// the second one sees the store. `value` is what `expr` evaluated to.
    pub(in crate::value_graph) fn keep_store_order(
        &mut self,
        expr: NodeId,
        value: ValueId,
    ) -> ValueId {
        let may_reorder = match self.il.node(expr).payload {
            Payload::Op(op) => !matches!(op, Op::And | Op::Or),
            _ => false,
        };
        let stored = |&kid: &NodeId| {
            self.inside(kid).has(Inside::WRITE)
                && self.il.below(kid).any(|node| self.stores_to_memory(node))
        };
        let mut kids = self.il.children(expr).iter();
        let read_later = kids.any(stored) && kids.any(|&kid| self.reads_memory_below(kid));
        if !(may_reorder && read_later) {
            return value;
        }
        let tag = combine(READ_AFTER_STORE_TAG, self.valued_subtree_hash(expr));
        self.mk(ValOp::Opaque(tag), vec![value])
    }

    fn stores_to_memory(&self, node: NodeId) -> bool {
        let target = self.il.children(node).first();
        self.il.kind(node) == NodeKind::Assign
            && target.is_some_and(|&target| self.reads_memory_below(target))
    }

    fn reads_memory_below(&self, node: NodeId) -> bool {
        self.il.below(node).any(|node| self.reads_memory(node))
    }

    fn reads_memory(&self, node: NodeId) -> bool {
        match (self.il.kind(node), self.il.node(node).payload) {
            (NodeKind::Index, _) => true,
            // `n++` is a field that lowering made up.
            (NodeKind::Field, Payload::Name(name)) => {
                !self.interner.resolve(name).starts_with('\\')
            }
            _ => false,
        }
    }

    /// Give each operand of `expr` the environment that the operands before it leave.
    pub(in crate::value_graph) fn sequence_operands(
        &mut self,
        expr: NodeId,
        env: &FxHashMap<u32, ValueId>,
    ) {
        // Each level of `f(&a, g(&b, ..))` asks for the ones below it more than once.
        let place = (self.activation(), expr);
        if self.sequenced.get(&place) == Some(env) {
            return;
        }
        self.sequenced.insert(place, env.clone());
        let mut env = env.clone();
        let mut changed = false;
        let il = self.il;
        for &kid in il.children(expr) {
            if changed {
                self.operand_env.insert(kid, Rc::new(env.clone()));
            }
            // Chains of `&&` are evaluated without a visit to the inner ones.
            if self.writing_operands.contains(&kid) {
                self.sequence_operands(kid, &env);
            }
            changed |= self.nested_writes(kid, true, &mut env);
        }
    }

    /// Apply the writes inside `expr`, which was just evaluated in `env`.
    pub(super) fn apply_nested_writes(&mut self, expr: NodeId, env: &mut FxHashMap<u32, ValueId>) {
        let stored = reference_argument(self.il, self.interner, expr);
        self.captured_writes.extend(stored);
        self.nested_writes(expr, true, env);
    }

    /// The same for an `if` condition. Its value is kept for the guard of the statements that
    /// follow, which are reached with the environment already changed.
    pub(super) fn apply_condition_writes(
        &mut self,
        cond: NodeId,
        value: ValueId,
        env: &mut FxHashMap<u32, ValueId>,
    ) {
        let starts_fragment = self.is_fragment && env.is_empty();
        if self.nested_writes(cond, true, env) {
            self.rebinding_conditions.insert(cond, value);
            if starts_fragment {
                let written = env.values().map(|&written| (written, value));
                self.shown_by_condition.extend(written);
            }
        }
    }

    /// The value of an `if` condition that [`Self::process_if`] has already handled.
    pub(super) fn condition_value(
        &mut self,
        cond: NodeId,
        env: &FxHashMap<u32, ValueId>,
    ) -> ValueId {
        let mut value = match self.rebinding_conditions.get(&cond) {
            Some(&value) => value,
            None => self.eval(cond, env),
        };
        while let Some(inner) = self.condition_below_not(value) {
            let Some(below) = self.condition_below_not(inner) else {
                break;
            };
            value = below;
        }
        value
    }

    /// Whether anything in `env` changed. `certain` is false below a construct that may skip or
    /// repeat its operands.
    fn nested_writes(
        &mut self,
        node: NodeId,
        certain: bool,
        env: &mut FxHashMap<u32, ValueId>,
    ) -> bool {
        let inside = self.inside(node);
        let may_run_closures = !self.captured_writes.is_empty() && inside.has(Inside::UNKNOWN_CODE);
        if !inside.has(Inside::WRITE) && !may_run_closures {
            return false;
        }
        let il = self.il;
        let kids = il.children(node);
        let payload = self.il.node(node).payload;
        self.captured_writes
            .extend(stored_references(self.il, self.interner, node));
        match self.il.kind(node) {
            // A nested function has its own variables.
            NodeKind::Func => false,
            NodeKind::Lambda => self.capture_writes(node, env),
            NodeKind::Assign if kids.len() == 2 => {
                let value = self.eval(kids[1], env);
                let mut changed = self.nested_writes(kids[0], certain, env);
                changed |= self.nested_writes(kids[1], certain, env);
                self.write_target(kids[0], value, certain, env) || changed
            }
            _ if may_skip_operands(self.il, node) => {
                let mut changed = false;
                for (position, &kid) in kids.iter().enumerate() {
                    changed |= self.nested_writes(kid, certain && position == 0, env);
                }
                changed
            }
            NodeKind::Call => {
                let passed = self.passed_by_reference(node, env);
                let mut changed = !passed.is_empty();
                for &kid in kids {
                    changed |= self.nested_writes(kid, certain, env);
                }
                env.extend(passed);
                let runs_unknown_code = !matches!(payload, Payload::Builtin(_));
                (runs_unknown_code && self.run_captured_writes(env)) || changed
            }
            kind => {
                let certain = certain
                    && match kind {
                        NodeKind::Raw => {
                            self.is_async_protocol_raw(&payload)
                                || self.is_stopping_operator(&payload)
                        }
                        NodeKind::Block | NodeKind::Loop | NodeKind::Try => false,
                        _ => true,
                    };
                let mut changed = false;
                for &kid in kids {
                    changed |= self.nested_writes(kid, certain, env);
                }
                changed
            }
        }
    }

    fn write_target(
        &mut self,
        target: NodeId,
        value: ValueId,
        certain: bool,
        env: &mut FxHashMap<u32, ValueId>,
    ) -> bool {
        let mut written = Vec::new();
        written_variables(self.il, target, &mut written);
        let whole = self.il.kind(target) == NodeKind::Var;
        for (position, &cid) in written.iter().enumerate() {
            let new = if whole {
                value
            } else {
                self.destructured(value, position, written.len())
            };
            let new = match env.get(&cid) {
                Some(&old) if !certain => self.mk(ValOp::Opaque(MAYBE_WRITTEN_TAG), vec![old, new]),
                _ => new,
            };
            env.insert(cid, new);
        }
        !written.is_empty()
    }

    /// The variables of the loop pattern `target`, each with its part of `value`.
    pub(super) fn bind_parts(
        &mut self,
        target: NodeId,
        value: ValueId,
        bound: &mut Vec<(u32, ValueId)>,
    ) {
        match (self.il.kind(target), self.il.node(target).payload) {
            (NodeKind::Var, Payload::Cid(cid)) => bound.push((cid, value)),
            (NodeKind::Seq, _) => {
                let parts = self.il.children(target);
                for (position, &part) in parts.iter().enumerate() {
                    let value = self.destructured(value, position, parts.len());
                    self.bind_parts(part, value, bound);
                }
            }
            (NodeKind::Splat, _) => {
                for &rest in self.il.children(target) {
                    self.bind_parts(rest, value, bound);
                }
            }
            _ => {}
        }
    }

    /// The `position`th of the `count` variables that a pattern takes from `value`.
    pub(in crate::value_graph) fn destructured(
        &mut self,
        value: ValueId,
        position: usize,
        count: usize,
    ) -> ValueId {
        let node = &self.nodes[value as usize];
        if matches!(node.op, ValOp::Seq(_)) && node.args.len() == count {
            return node.args[position];
        }
        let position = self.int_const(position as u32);
        let count = self.int_const(count as u32);
        self.mk(
            ValOp::Opaque(DESTRUCTURED_TAG),
            vec![value, position, count],
        )
    }

    /// The writes of an assignment's target: the variables of a pattern, and `i` in `b[i++] = x`.
    pub(super) fn apply_target_writes(
        &mut self,
        target: NodeId,
        value: ValueId,
        env: &mut FxHashMap<u32, ValueId>,
    ) {
        self.nested_writes(target, true, env);
        self.write_target(target, value, true, env);
    }

    /// A closure that assigns variables of the function around it. From here on every call may
    /// run it.
    fn capture_writes(&mut self, closure: NodeId, env: &mut FxHashMap<u32, ValueId>) -> bool {
        let mut written = FxHashSet::default();
        closure_writes(self.il, self.interner, closure, &mut written);
        let mut written: Vec<u32> = written
            .into_iter()
            .filter(|c| env.contains_key(c))
            .collect();
        if written.is_empty() {
            return false;
        }
        // Which of its variables: the closure alone does not tell `n` from `s` here.
        let mentioned = self.il.distinct_variables_in(closure);
        written.sort_unstable_by_key(|cid| mentioned.iter().position(|it| it == cid));
        let value = self.eval(closure, env);
        for (position, &cid) in written.iter().enumerate() {
            let old = env[&cid];
            let position = self.int_const(position as u32);
            let new = self.mk(ValOp::Opaque(CAPTURED_TAG), vec![old, value, position]);
            env.insert(cid, new);
            self.captured_writes.insert(cid);
        }
        true
    }

    fn run_captured_writes(&mut self, env: &mut FxHashMap<u32, ValueId>) -> bool {
        let mut changed = false;
        let mut captured: Vec<u32> = self.captured_writes.iter().copied().collect();
        captured.sort_unstable();
        for cid in captured {
            if let Some(&old) = env.get(&cid) {
                let new = self.mk(ValOp::Opaque(CALLED_TAG), vec![old]);
                env.insert(cid, new);
                changed = true;
            }
        }
        changed
    }

    /// The variables that the arguments of `call` let it change, with their values after it.
    fn passed_by_reference(
        &mut self,
        call: NodeId,
        env: &FxHashMap<u32, ValueId>,
    ) -> Vec<(u32, ValueId)> {
        let mut passed = Vec::new();
        for (position, &kid) in self.il.children(call).iter().enumerate() {
            if let Some(cid) = reference_argument(self.il, self.interner, kid) {
                passed.push((cid, position));
            }
        }
        let mut changed = Vec::new();
        for (cid, position) in passed {
            let unset = self.sentinel_const(sentinel::BOTTOM);
            let old = env.get(&cid).copied().unwrap_or(unset);
            let result = self.eval(call, env);
            let position = self.int_const(position as u32);
            let tag = ValOp::Opaque(PASSED_TAG);
            changed.push((cid, self.mk(tag, vec![old, result, position])));
        }
        changed
    }

    /// The value that the node `at` only keeps apart from an earlier or outer one. `li` after
    /// `init(&li)` is a new value, but no larger computation than `li` was before it.
    pub(in crate::value_graph) fn kept_apart(&self, at: usize) -> Option<ValueId> {
        let node = &self.nodes[at];
        match (&node.op, node.args.as_slice()) {
            (
                ValOp::Opaque(
                    DESTRUCTURED_TAG | MAYBE_WRITTEN_TAG | CAPTURED_TAG | CALLED_TAG | PASSED_TAG,
                ),
                &[value, ..],
            )
            | (ValOp::Recurrence(LOOP_EXIT_KEY | INDEX_EXIT_KEY), &[_, value]) => Some(value),
            (ValOp::Elem(_), &[repeated]) => match &self.nodes[repeated as usize] {
                ValNode {
                    op: ValOp::Opaque(SOURCE_INDEPENDENT_MAP_TAG),
                    args,
                } => Some(args[0]),
                _ => None,
            },
            (ValOp::Call(0), _) => self.read_value(at as ValueId),
            _ => None,
        }
    }
}
