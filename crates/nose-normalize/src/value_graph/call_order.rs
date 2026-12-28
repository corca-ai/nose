//! When a call without a contract runs, and how often.
//!
//! A call is a value, so equal calls share one node and a result bound to a variable moves to
//! where the variable is read. That is right for `t = f(x); return t`, but it loses that
//! `a = q.pop(); b = q.pop()` are two results, and that `old = m.get(k)` ran before
//! `m.set(k, v)`. Markers beside the values record both, so a value keeps its shape unless an
//! earlier result of the same call is held in a variable. A marker is no sink: it neither
//! counts as a use of the call nor gives a unit content of its own.

use super::inside::Inside;
use super::*;
use crate::state_reads::{checks_operations, fails_itself, may_fail, runs_unknown_code};
use std::rc::Rc;

mod conditions;
mod loops;
mod nullable;
mod paths;
mod placing;
pub(super) use nullable::{asked_for_null, reads_member};

use conditions::are_conditions;
use paths::{PathId, Paths};
use placing::keep_unplaced;

/// Nodes one search for a call's position may visit; a call it misses gets its marker.
const PLACE_BUDGET: usize = 1 << 10;
/// Calls that wait for a use at one time.
const WAITING_BUDGET: usize = 1 << 7;

#[derive(Default)]
pub(super) struct CallHistory {
    /// The inlined body being evaluated, 0 outside: a source position is one call per body.
    activation: u32,
    /// Conditions are evaluated more than once, so a body is known by where it is inlined.
    activations: FxHashMap<(u32, Option<Span>, NodeId), u32>,
    /// Source position of a call: its value without history, and with it.
    sites: FxHashMap<(u32, u32, u32), (ValueId, ValueId)>,
    /// The calls on the current path in order, as `(without history, value)`.
    made: Vec<(ValueId, ValueId)>,
    /// How many of the calls before each one in `made` can have an effect, as far as asked.
    orders: Vec<u32>,
    counts: FxHashMap<ValueId, u32>,
    /// Calls whose result some variable holds.
    bound: FxHashSet<ValueId>,
    /// Results held in variables that nothing observable has used yet.
    waiting: Vec<WaitingCall>,
    /// How many results were held so far.
    held: u32,
    /// Whether a call makes a known collection, as far as it was asked.
    collections: FxHashMap<ValueId, bool>,
    markers: Vec<ValueId>,
    /// Calls in conditions and loops, which nothing may show in the end.
    tested: Vec<TestedCall>,
    paths: Paths,
    /// What decides whether the bodies of the current loops run.
    loops: Vec<ValueId>,
    /// What calls read from an earlier iteration, and what that variable holds in the end.
    operands: Vec<(ValueId, ValueId)>,
    /// What the unit asks for null, by its text, once something needed it.
    nullable: Option<FxHashSet<u64>>,
    /// What a Go unit asks for a key, by its text, once something needed it.
    go_maps: Option<FxHashSet<u64>>,
}

struct TestedCall {
    value: ValueId,
    /// The effects before it.
    position: u32,
    /// The branches and loops around it.
    around: PathId,
}

struct WaitingCall {
    /// Its number among the held results.
    number: u32,
    value: ValueId,
    /// The effects before it, and the condition it runs under.
    position: u32,
    /// The calls before it that can have an effect.
    order: u32,
    guard: Option<ValueId>,
    conditions: Rc<[ValueId]>,
    loop_depth: u32,
    /// What decides whether the bodies of the loops around it run.
    loops: Rc<[ValueId]>,
    /// It ran in a loop that has ended. Only what happens after the loop needs its place.
    in_past_loop: bool,
    /// The loop ran it any number of times.
    repeated: bool,
    /// It is no call but an operation that can fail.
    fails: bool,
}

/// A point in the history, where two branches part.
#[derive(Clone, Copy)]
pub(super) struct CallPoint {
    made: usize,
    held: u32,
}

/// What one branch added to the history. The other branch does not see it.
#[derive(Default)]
pub(super) struct BranchCalls {
    made: Vec<(ValueId, ValueId)>,
    waiting: Vec<WaitingCall>,
}

impl<'a> Builder<'a> {
    /// The inlined body that is being evaluated, 0 outside.
    pub(super) fn activation(&self) -> u32 {
        self.calls.activation
    }

    /// The value of the call `expr`, whose operands alone make it `call`.
    pub(super) fn call_made(&mut self, expr: NodeId, call: ValueId) -> ValueId {
        let span = self.il.node(expr).span;
        let site = (self.calls.activation, span.start_byte, span.end_byte);
        if let Some(&(same, value)) = self.calls.sites.get(&site) {
            if same == call {
                return value;
            }
        }
        let earlier = self.calls.counts.get(&call).copied().unwrap_or(0);
        let mut value = call;
        if earlier > 0 && !self.makes_collection(call) {
            let again = self.call_marker(sentinel::CALL_AGAIN, call, earlier);
            let decided = |&test: &ValueId| !self.shown_of(test, std::iter::once(call)).is_empty();
            if self.calls.bound.contains(&call) || self.path.iter().any(decided) {
                value = again;
            }
            let order = self.calls_so_far();
            let again = self.call_marker(sentinel::CALL_ORDER, again, order);
            let again = self.guarded(again);
            let again = self.in_current_loops(again);
            self.calls.markers.push(again);
        }
        self.calls.sites.insert(site, (call, value));
        self.push_call(call, value);
        // What a variable read before may be out of date now.
        if !self.reads.call_made && !self.makes_collection(call) {
            self.reads.call_made = true;
        }
        value
    }

    /// `List.of(a, b)` is a known collection, although only its reader resolves it.
    fn makes_collection(&mut self, call: ValueId) -> bool {
        if let Some(&known) = self.calls.collections.get(&call) {
            return known;
        }
        let known =
            self.proven_collection_value(call).is_some() || self.proven_map_value(call).is_some();
        self.calls.collections.insert(call, known);
        known
    }

    fn push_call(&mut self, call: ValueId, value: ValueId) {
        self.calls.made.push((call, value));
        *self.calls.counts.entry(call).or_default() += 1;
    }

    fn call_marker(&mut self, kind: u64, call: ValueId, position: u32) -> ValueId {
        let kind = self.sentinel_const(kind);
        let position = self.int_const(position);
        self.mk(ValOp::Call(0), vec![kind, call, position])
    }

    pub(super) fn call_point(&self) -> CallPoint {
        CallPoint {
            made: self.calls.made.len(),
            held: self.calls.held,
        }
    }

    fn rewind_calls(&mut self, made: usize) -> Vec<(ValueId, ValueId)> {
        let undone = self.calls.made.split_off(made);
        self.calls.orders.truncate(made);
        for (call, _) in &undone {
            if let Some(count) = self.calls.counts.get_mut(call) {
                *count -= 1;
            }
        }
        undone
    }

    /// Go back to `from` before the other branch. The code after a branch that `leaves` does
    /// not run its calls either.
    pub(super) fn take_branch_calls(&mut self, from: CallPoint, leaves: bool) -> BranchCalls {
        let mut made = self.rewind_calls(from.made);
        if leaves {
            made.clear();
        }
        let waiting = std::mem::take(&mut self.calls.waiting);
        let (inside, outside) = waiting
            .into_iter()
            .partition(|call: &WaitingCall| call.number > from.held);
        self.calls.waiting = outside;
        BranchCalls {
            made,
            waiting: inside,
        }
    }

    /// After two branches: a call counts as often as in the branch that makes it more often.
    pub(super) fn join_branch_calls(&mut self, from: CallPoint, other: BranchCalls) {
        let mut both: FxHashMap<ValueId, u32> = FxHashMap::default();
        for &(call, _) in &self.calls.made[from.made..] {
            *both.entry(call).or_default() += 1;
        }
        for (call, value) in other.made {
            match both.get_mut(&call) {
                Some(count) if *count > 0 => *count -= 1,
                _ => self.push_call(call, value),
            }
        }
        self.calls.waiting.extend(other.waiting);
    }

    /// The place of `made[at]` among the calls that can have an effect.
    fn call_order(&mut self, at: usize) -> u32 {
        while self.calls.orders.len() <= at {
            let next = match self.calls.orders.last() {
                None => 0,
                Some(&last) => {
                    let (call, _) = self.calls.made[self.calls.orders.len() - 1];
                    last + u32::from(!self.makes_collection(call))
                }
            };
            self.calls.orders.push(next);
        }
        self.calls.orders[at]
    }

    /// The number of calls so far that can have an effect.
    fn calls_so_far(&mut self) -> u32 {
        let Some(last) = self.calls.made.len().checked_sub(1) else {
            return 0;
        };
        let (call, _) = self.calls.made[last];
        self.call_order(last) + u32::from(!self.makes_collection(call))
    }

    /// The calls made since `from` for `value` are now held in a variable or a field.
    pub(super) fn hold_calls(&mut self, from: CallPoint, value: ValueId) {
        if from.made == self.calls.made.len() {
            return;
        }
        let made: Vec<ValueId> = self.calls_made_since(from).collect();
        let within = self.conditions_within(value, &made);
        let mut calls = Vec::new();
        for at in from.made..self.calls.made.len() {
            let (call, value) = self.calls.made[at];
            self.calls.bound.insert(call);
            calls.push((value, self.call_order(at)));
        }
        self.wait_for_uses(&calls, &within, false);
    }

    /// `xs[i]` and `a / b` in the new value of a variable, or `p.x` when `p` may be null, fail here or not at all, wherever the
    /// variable is read.
    pub(super) fn hold_failures(
        &mut self,
        expr: NodeId,
        value: ValueId,
        env: &FxHashMap<u32, ValueId>,
    ) {
        let failing = self.failures_at(expr, env);
        if failing.is_empty() {
            return;
        }
        let values: Vec<_> = failing.iter().map(|&(_, value)| value).collect();
        let within = self.conditions_within(value, &values);
        let order = self.calls_so_far();
        let calls = self.nodes_run_by(expr);
        let calls: Vec<_> = calls.filter(|&it| runs_unknown_code(self.il, it)).collect();
        let start = |node: NodeId| self.il.node(node).span.start_byte;
        let failing: Vec<_> = failing
            .into_iter()
            .map(|(node, value)| {
                // `2 / b / f()` fails before the call.
                let end = self.il.node(node).span.end_byte;
                let later = calls.iter().filter(|&&call| start(call) >= end).count();
                (value, order.saturating_sub(later as u32))
            })
            .collect();
        self.wait_for_uses(&failing, &within, true);
    }

    /// The values in `expr` that end the function when there is no such element or divisor.
    pub(super) fn failures(&mut self, expr: NodeId, env: &FxHashMap<u32, ValueId>) -> Vec<ValueId> {
        let failing = self.failures_at(expr, env).into_iter();
        failing.map(|(_, value)| value).collect()
    }

    /// The same with the nodes that fail.
    fn failures_at(
        &mut self,
        expr: NodeId,
        env: &FxHashMap<u32, ValueId>,
    ) -> Vec<(NodeId, ValueId)> {
        let mut failing = Vec::new();
        if !self.inside(expr).has(Inside::FAILURE | Inside::MEMBER) {
            return failing;
        }
        if !may_fail(self.il, expr) && !self.reads_nullable(expr) {
            return failing;
        }
        for node in self.nodes_run_by(expr) {
            let nullable =
                reads_member(self.il, node) && self.is_nullable(self.il.children(node)[0]);
            if nullable || fails_itself(self.il, node) && !self.reads_go_map(node) {
                let value = self.eval(node, env);
                let fails = match self.nodes[value as usize].op {
                    ValOp::Index => !self.is_loop_element(value),
                    ValOp::Bin(_) => true,
                    ValOp::Field(_) | ValOp::Call(1..) => nullable,
                    _ => false,
                };
                if fails {
                    failing.push((node, value));
                }
            }
        }
        failing
    }

    /// `xs[i]` in a loop over the indices of `xs`.
    fn is_loop_element(&self, value: ValueId) -> bool {
        let index = self.nodes[value as usize].args.get(1);
        index.is_some_and(|&at| matches!(self.nodes[at as usize].op, ValOp::Idx(_)))
    }

    /// Whether `value` is a division or an element that ends the function when there is no such
    /// divisor or element.
    fn is_failing_operation(&self, value: ValueId) -> bool {
        let node = &self.nodes[value as usize];
        match node.op {
            ValOp::Index => checks_operations(self.il.meta.lang) && !self.is_loop_element(value),
            _ => is_division(&node.op) && matches!(self.own_failure_point(value), Some(Some(_))),
        }
    }

    fn nodes_of_unit(&self) -> impl Iterator<Item = NodeId> + 'a {
        let il = self.il;
        let root = self.unit_root.into_iter();
        root.flat_map(move |root| il.below(root))
    }

    /// The nodes of `expr` that run with it, so without the closures.
    pub(super) fn nodes_run_by(&self, expr: NodeId) -> impl Iterator<Item = NodeId> + 'a {
        let il = self.il;
        il.below_except(expr, |node| il.kind(node) == NodeKind::Lambda)
    }

    /// A Go map has a value for every key.
    fn reads_go_map(&mut self, expr: NodeId) -> bool {
        if self.il.meta.lang != Lang::Go || self.il.kind(expr) != NodeKind::Index {
            return false;
        }
        let map = self.il.children(expr)[0];
        // The `ok` of `v, ok := m[k]` asks whether `k` is in `m`.
        if self.calls.go_maps.is_none() {
            let mut maps = FxHashSet::default();
            for node in self.nodes_of_unit() {
                if self.il.node(node).payload == Payload::Builtin(Builtin::Contains) {
                    let of = self.il.children(node).last();
                    maps.extend(of.map(|&of| self.subtree_hash(of)));
                }
            }
            self.calls.go_maps = Some(maps);
        }
        let is_empty = self.calls.go_maps.as_ref().is_none_or(FxHashSet::is_empty);
        let hash = if is_empty { 0 } else { self.subtree_hash(map) };
        let mut maps = self.calls.go_maps.iter();
        maps.any(|maps| maps.contains(&hash)) || self.is_map_param_expr(map)
    }

    /// `calls`, each with its place among all calls, wait for the code that uses their results.
    fn wait_for_uses(
        &mut self,
        calls: &[(ValueId, u32)],
        within: &FxHashMap<ValueId, Vec<ValueId>>,
        fails: bool,
    ) {
        self.settle_oldest_calls();
        let guard = self.path_cond();
        let conditions: Rc<[ValueId]> = self.conjuncts(&self.path).into();
        let loops: Rc<[ValueId]> = self.calls.loops[..].into();
        for &(value, order) in calls {
            let (mut guard, mut conditions) = (guard, conditions.clone());
            if let Some(within) = within.get(&value) {
                conditions = self.conjuncts(&[&self.path[..], within].concat()).into();
                guard = self.all_of(guard, within);
            }
            self.calls.held += 1;
            self.calls.waiting.push(WaitingCall {
                number: self.calls.held,
                value,
                position: self.effect_slot,
                order,
                guard,
                conditions,
                loop_depth: self.loop_depth,
                loops: loops.clone(),
                in_past_loop: false,
                repeated: false,
                fails,
            });
        }
    }

    /// Every use of a value looks through all calls that wait for one. When there are too many, the
    /// older half gets its markers, which says more than is needed and never less.
    fn settle_oldest_calls(&mut self) {
        if self.calls.waiting.len() >= WAITING_BUDGET {
            let recent = self.calls.waiting.split_off(WAITING_BUDGET / 2);
            let oldest = std::mem::replace(&mut self.calls.waiting, recent);
            self.mark_calls(oldest);
        }
    }

    fn all_of(&mut self, mut all: Option<ValueId>, conditions: &[ValueId]) -> Option<ValueId> {
        for &condition in conditions {
            all = Some(match all {
                Some(all) => self.mk(ValOp::Bin(Op::And as u32), vec![all, condition]),
                None => condition,
            });
        }
        all
    }

    /// `value` is evaluated here. A held call that sits in it unconditionally could as well
    /// have been written in place. Returns those calls.
    pub(super) fn use_calls(&mut self, value: ValueId) -> Vec<ValueId> {
        if self.calls.waiting.is_empty() {
            return Vec::new();
        }
        let waiting = std::mem::take(&mut self.calls.waiting);
        let conditions = self.conjuncts(&self.path);
        let placed = self.calls_in_place(value, conditions, self.loop_depth, &waiting);
        let used = waiting.iter().zip(&placed).filter(|(_, &placed)| placed);
        let used = used.map(|(call, _)| call.value).collect();
        self.calls.waiting = keep_unplaced(waiting, &placed);
        used
    }

    /// `for x in xs` evaluates `xs` once, before the first iteration.
    pub(super) fn use_loop_source_calls(
        &mut self,
        kind: LoopKind,
        kids: &[NodeId],
        env: &FxHashMap<u32, ValueId>,
    ) {
        if kind == LoopKind::ForEach && kids.len() >= 3 {
            let calls = self.call_point();
            let source = self.eval(kids[1], env);
            self.test_calls(calls, source);
        }
    }

    /// Start `body` of an inlined function: its calls are new ones, and what the caller
    /// holds is not its concern. Returns the state for [`Self::leave_call_scope`].
    pub(super) fn enter_call_scope(&mut self, body: NodeId) -> CallScope {
        let caller = self.calls.activation;
        let next = self.calls.activations.len() as u32 + 1;
        let place = (caller, self.cur_span, body);
        self.calls.activation = *self.calls.activations.entry(place).or_insert(next);
        CallScope {
            caller,
            waiting: std::mem::take(&mut self.calls.waiting),
            made: self.calls.made.len(),
            markers: self.calls.markers.len(),
            tested: self.calls.tested.len(),
        }
    }

    pub(super) fn leave_call_scope(&mut self, scope: CallScope, inlined: bool) {
        self.calls.activation = scope.caller;
        self.calls.waiting = scope.waiting;
        if !inlined {
            self.rewind_calls(scope.made);
            self.calls.markers.truncate(scope.markers);
            self.calls.tested.truncate(scope.tested);
        }
    }

    /// Markers that speak of `xs[i]` in a loop over the indices of `xs`; see `rewrite_indices`.
    pub(super) fn rewrite_marker_indices(
        &mut self,
        index_vals: &FxHashSet<ValueId>,
        memo: &mut FxHashMap<ValueId, ValueId>,
    ) {
        for at in 0..self.calls.markers.len() {
            let marker = self.calls.markers[at];
            self.calls.markers[at] = self.rewrite_indices(marker, index_vals, memo);
        }
        for at in 0..self.calls.waiting.len() {
            let value = self.calls.waiting[at].value;
            self.calls.waiting[at].value = self.rewrite_indices(value, index_vals, memo);
        }
    }

    /// Add a marker about the operand after its kind.
    pub(super) fn mark_call(&mut self, marker: ValueId) {
        self.calls.markers.push(marker);
    }

    pub(super) fn call_markers(&self) -> &[ValueId] {
        // On their own they say nothing about the unit.
        if self.sinks.is_empty() {
            &[]
        } else {
            &self.calls.markers
        }
    }

    /// The hash of every sink, and whether it depends on an unproven operation. Sinks carry the
    /// markers, so markers tell units apart without making a unit look larger. A marker goes to
    /// a sink that contains its call: similar units with different calls differ there anyway.
    pub(super) fn sink_hashes(&self) -> Vec<(u64, bool)> {
        let unproven = |v: ValueId| self.unproven[v as usize];
        let mut sinks: Vec<(u64, ValueId)> = self
            .sinks
            .iter()
            .map(|sink| (self.sink_hash(sink), sink.value))
            .collect();
        sinks.sort_unstable();
        let mut hashes: Vec<(u64, bool)> = sinks
            .iter()
            .map(|&(hash, value)| (hash, unproven(value)))
            .collect();
        let mut markers = self.calls.markers.clone();
        markers.sort_unstable_by_key(|&marker| self.vhash[marker as usize]);
        if hashes.is_empty() || markers.is_empty() {
            return hashes;
        }
        let contained = self.contained_calls(&markers);
        for (at, &marker) in markers.iter().enumerate() {
            let holds = |&(_, value): &(u64, ValueId)| {
                at < 64 && contained[value as usize] & (1 << at) != 0
            };
            let carrier = &mut hashes[sinks.iter().position(holds).unwrap_or(0)];
            carrier.0 = combine(carrier.0, self.vhash[marker as usize]);
            carrier.1 |= unproven(marker);
        }
        hashes
    }

    /// For every node, a bit for each of the first 64 `markers` whose call it contains.
    fn contained_calls(&self, markers: &[ValueId]) -> Vec<u64> {
        let mut contained = vec![0u64; self.nodes.len()];
        for (at, &marker) in markers.iter().take(64).enumerate() {
            contained[self.marked_call(marker) as usize] |= 1 << at;
        }
        // Arguments precede their parent.
        for v in 0..self.nodes.len() {
            let below = self.nodes[v].args.iter().map(|&a| contained[a as usize]);
            contained[v] |= below.fold(0, |bits, arg| bits | arg);
        }
        contained
    }

    /// The call that `marker` is about, below the condition it runs under.
    fn marked_call(&self, marker: ValueId) -> ValueId {
        let mut at = marker;
        while let ValNode {
            op: ValOp::Phi,
            args,
        } = &self.nodes[at as usize]
        {
            at = args[1];
        }
        self.nodes[at as usize].args.get(1).copied().unwrap_or(at)
    }
}

pub(super) struct CallScope {
    caller: u32,
    waiting: Vec<WaitingCall>,
    made: usize,
    markers: usize,
    tested: usize,
}

/// The conditions a node is evaluated under: those of the path `around` it and `added` ones. A
/// chain of branches would make a list of its own for each arm quadratic.
struct Conditions {
    around: Option<usize>,
    added: Vec<ValueId>,
}
