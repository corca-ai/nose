//! When a call without a contract runs, and how often.
//!
//! A call is a value, so equal calls share one node and a result bound to a variable moves to
//! where the variable is read. That is right for `t = f(x); return t`, but it loses that
//! `a = q.pop(); b = q.pop()` are two results, and that `old = m.get(k)` ran before
//! `m.set(k, v)`. Markers beside the values record both, so a value keeps its shape unless an
//! earlier result of the same call is held in a variable. A marker is no sink: it neither
//! counts as a use of the call nor gives a unit content of its own.

use super::*;

/// Nodes one search for a call's position may visit; a call it misses gets its marker.
const PLACE_BUDGET: usize = 1 << 10;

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
    conditions: Vec<ValueId>,
    loop_depth: u32,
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
            if self.calls.bound.contains(&call) {
                value = again;
            }
            let again = self.guarded(again);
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

    /// The calls made since `from` are now held in a variable or a field.
    pub(super) fn hold_calls(&mut self, from: CallPoint) {
        if from.made == self.calls.made.len() {
            return;
        }
        let guard = self.path_cond();
        let conditions = self.conjuncts(&self.path);
        for at in from.made..self.calls.made.len() {
            let (call, value) = self.calls.made[at];
            let order = self.call_order(at);
            self.calls.bound.insert(call);
            self.calls.held += 1;
            self.calls.waiting.push(WaitingCall {
                number: self.calls.held,
                value,
                position: self.effect_slot,
                order,
                guard,
                conditions: conditions.clone(),
                loop_depth: self.loop_depth,
            });
        }
    }

    /// `value` is evaluated here. A held call that sits in it unconditionally could as well
    /// have been written in place.
    pub(super) fn use_calls(&mut self, value: ValueId) {
        if self.calls.waiting.is_empty() {
            return;
        }
        let waiting = std::mem::take(&mut self.calls.waiting);
        let conditions = self.conjuncts(&self.path);
        let placed = self.calls_in_place(value, conditions, self.loop_depth, &waiting);
        self.calls.waiting = keep_unplaced(waiting, &placed);
    }

    /// `for x in xs` evaluates `xs` once, before the first iteration.
    pub(super) fn use_loop_source_calls(
        &mut self,
        kind: LoopKind,
        kids: &[NodeId],
        env: &FxHashMap<u32, ValueId>,
    ) {
        if kind == LoopKind::ForEach && kids.len() >= 3 {
            let source = self.eval(kids[1], env);
            self.use_calls(source);
        }
    }

    /// Something observable happens here: a held call that it does not use ran before it.
    pub(super) fn settle_calls(&mut self, used_by: Option<ValueId>) {
        if let Some(value) = used_by {
            self.use_calls(value);
        }
        let waiting = std::mem::take(&mut self.calls.waiting);
        self.mark_calls(waiting);
    }

    /// At the end of a loop body: a call held inside it is used by what the iteration leaves
    /// behind, or marked.
    pub(super) fn settle_loop_calls(&mut self, carried: &[u32], env: &FxHashMap<u32, ValueId>) {
        let depth = self.loop_depth;
        let waiting = std::mem::take(&mut self.calls.waiting);
        let (mut inside, outside) = waiting
            .into_iter()
            .partition::<Vec<_>, _>(|call| call.loop_depth == depth);
        self.calls.waiting = outside;
        for cid in carried {
            let Some(&value) = env.get(cid) else {
                continue;
            };
            // The variable that holds the call is not a use of it.
            if inside.is_empty() || inside.iter().any(|call| call.value == value) {
                continue;
            }
            let conditions = self.conjuncts(&self.path);
            let placed = self.calls_in_place(value, conditions, depth, &inside);
            inside = keep_unplaced(inside, &placed);
        }
        self.mark_calls(inside);
    }

    /// At the end of a unit: a call is used by a sink pushed since `from`, or marked.
    pub(super) fn finish_calls(&mut self, from: usize) {
        for at in from..self.sinks.len() {
            self.use_calls(self.sinks[at].value);
        }
        self.settle_calls(None);
    }

    fn mark_calls(&mut self, mut waiting: Vec<WaitingCall>) {
        // `f(x)` inside a marked `g(f(x))` needs no marker of its own.
        while let Some(last) = waiting.pop() {
            if self.makes_collection(last.value) {
                continue;
            }
            let marker = self.call_marker(sentinel::CALL_ORDER, last.value, last.position);
            let marker = if last.order == 0 {
                marker
            } else {
                self.call_marker(sentinel::CALL_ORDER, marker, last.order)
            };
            let marker = self.guarded_by(last.guard, marker);
            self.calls.markers.push(marker);
            if waiting.is_empty() {
                break;
            }
            let conditions = last.conditions.clone();
            let placed = self.calls_in_place(last.value, conditions, last.loop_depth, &waiting);
            waiting = keep_unplaced(waiting, &placed);
        }
    }

    /// The calls that ran after the first of `waiting`, by value, with their places.
    fn orders_since(&mut self, waiting: &[WaitingCall]) -> FxHashMap<ValueId, u32> {
        let mut orders = FxHashMap::default();
        let first = waiting.iter().map(|call| call.order).min().unwrap_or(0);
        for at in (0..self.calls.made.len()).rev() {
            let order = self.call_order(at);
            if order < first {
                break;
            }
            orders.insert(self.calls.made[at].1, order);
        }
        orders.extend(waiting.iter().map(|call| (call.value, call.order)));
        orders
    }

    /// Which of `waiting` run exactly when `value` is evaluated under `conditions`.
    fn calls_in_place(
        &mut self,
        value: ValueId,
        conditions: Vec<ValueId>,
        loop_depth: u32,
        waiting: &[WaitingCall],
    ) -> Vec<bool> {
        let mut placed = vec![false; waiting.len()];
        let Some(floor) = waiting.iter().map(|call| call.value).min() else {
            return placed;
        };
        let orders = self.orders_since(waiting);
        // The calls in `value`, the last one to be evaluated first.
        let mut evaluated: Vec<(ValueId, u32)> = Vec::new();
        let mut by_value: Vec<(ValueId, usize)> = waiting
            .iter()
            .enumerate()
            .map(|(at, call)| (call.value, at))
            .collect();
        by_value.sort_unstable();
        let mut paths = vec![Conditions {
            around: None,
            added: conditions,
        }];
        let mut seen = FxHashSet::default();
        // A node, the conditions it is evaluated under, and whether that is once per element.
        let mut stack = vec![(value, 0, false)];
        while let Some(step) = stack.pop() {
            let (v, at, repeated) = step;
            // Arguments precede their parent, so no call is reachable below the first one.
            if v < floor || !seen.insert(step) {
                continue;
            }
            if seen.len() > PLACE_BUDGET {
                break;
            }
            if !repeated {
                evaluated.extend(orders.get(&v).map(|&order| (v, order)));
                let first = by_value.partition_point(|&(value, _)| value < v);
                let held = by_value[first..].iter().take_while(|it| it.0 == v);
                for &(_, index) in held {
                    let call = &waiting[index];
                    placed[index] |= call.loop_depth == loop_depth
                        && are_conditions(&paths, at, &call.conditions);
                }
            }
            let node = &self.nodes[v as usize];
            let (op, args) = (node.op.clone(), node.args.clone());
            match (op, args.as_slice()) {
                (ValOp::Elem(_) | ValOp::Idx(_), [source, ..]) => {
                    stack.push((*source, at, false));
                }
                (ValOp::Phi, &[test, when_true, when_false]) => {
                    stack.push((test, at, repeated));
                    let otherwise = self.mk(ValOp::Un(Op::Not as u32), vec![test]);
                    for (arm, test) in [(when_true, test), (when_false, otherwise)] {
                        paths.push(self.with_condition(at, test));
                        stack.push((arm, paths.len() - 1, repeated));
                    }
                }
                (ValOp::Bin(op), &[left, right]) if op == Op::And as u32 || op == Op::Or as u32 => {
                    stack.push((left, at, repeated));
                    let reached = if op == Op::And as u32 {
                        left
                    } else {
                        self.mk(ValOp::Un(Op::Not as u32), vec![left])
                    };
                    paths.push(self.with_condition(at, reached));
                    stack.push((right, paths.len() - 1, repeated));
                }
                // The value from before the loop, then what each iteration makes of it.
                (ValOp::Reduce(_) | ValOp::Recurrence(_), &[seed, step]) => {
                    stack.push((seed, at, repeated));
                    stack.push((step, at, true));
                }
                (
                    ValOp::Hof(_)
                    | ValOp::Reduce(_)
                    | ValOp::Lambda(_)
                    | ValOp::Opaque(SOURCE_INDEPENDENT_MAP_TAG),
                    args,
                ) => {
                    stack.extend(args.iter().map(|&arg| (arg, at, true)));
                }
                (_, args) => stack.extend(args.iter().map(|&arg| (arg, at, repeated))),
            }
        }
        // `b = h(x); a = g(x); return f(a, b)` is not `f(g(x), h(x))`.
        let mut latest = 0;
        for (value, order) in evaluated.into_iter().rev() {
            if order < latest {
                let first = by_value.partition_point(|&(other, _)| other < value);
                let held = by_value[first..].iter().take_while(|it| it.0 == value);
                held.for_each(|&(_, index)| placed[index] = false);
            }
            latest = latest.max(order);
        }
        placed
    }

    fn with_condition(&self, around: usize, condition: ValueId) -> Conditions {
        Conditions {
            around: Some(around),
            added: self.conjuncts(&[condition]),
        }
    }

    /// The set of conditions that hold on `path`, with `a and b` taken apart.
    fn conjuncts(&self, path: &[ValueId]) -> Vec<ValueId> {
        let mut stack = path.to_vec();
        let mut out = Vec::new();
        while let Some(v) = stack.pop() {
            match &self.nodes[v as usize] {
                ValNode {
                    op: ValOp::Bin(op),
                    args,
                } if *op == Op::And as u32 => stack.extend(args.iter().copied()),
                _ => out.push(v),
            }
        }
        out.sort_unstable();
        out.dedup();
        out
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
        }
    }

    pub(super) fn leave_call_scope(&mut self, scope: CallScope, inlined: bool) {
        self.calls.activation = scope.caller;
        self.calls.waiting = scope.waiting;
        if !inlined {
            self.rewind_calls(scope.made);
            self.calls.markers.truncate(scope.markers);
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
}

/// The conditions a node is evaluated under: those of the path `around` it and `added` ones. A
/// chain of branches would make a list of its own for each arm quadratic.
struct Conditions {
    around: Option<usize>,
    added: Vec<ValueId>,
}

/// Whether the conditions of `paths[at]` are exactly `wanted`, which is sorted.
fn are_conditions(paths: &[Conditions], at: usize, wanted: &[ValueId]) -> bool {
    let mut met = Vec::new();
    let mut next = Some(at);
    while let Some(at) = next {
        // The outermost list has no condition twice and can be long.
        if paths[at].added.len() > wanted.len() {
            return false;
        }
        if paths[at].around.is_none() && met.is_empty() {
            return paths[at].added == wanted;
        }
        for condition in &paths[at].added {
            if wanted.binary_search(condition).is_err() {
                return false;
            }
            met.push(*condition);
        }
        next = paths[at].around;
    }
    met.sort_unstable();
    met.dedup();
    met.len() == wanted.len()
}

fn keep_unplaced(waiting: Vec<WaitingCall>, placed: &[bool]) -> Vec<WaitingCall> {
    let calls = waiting.into_iter().zip(placed);
    calls
        .filter_map(|(call, &placed)| (!placed).then_some(call))
        .collect()
}
