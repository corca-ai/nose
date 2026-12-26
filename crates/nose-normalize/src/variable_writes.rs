//! What a piece of code writes, for passes that move or remember values.
//!
//! An assignment statement is only one way to change a variable. Loop targets, destructuring,
//! `p := q` inside an expression, `&p` arguments and closures do it too, and a pass that misses
//! one of them reads a new value where the program reads the old one.

use nose_il::{Builtin, Il, Interner, LoopKind, NodeId, NodeKind, Op, Payload};
use rustc_hash::FxHashSet;

#[derive(Default)]
pub(crate) struct Writes {
    variables: FxHashSet<u32>,
    /// A store whose place has no variable at its root, such as a Python `global`.
    unknown_place: bool,
}

impl Writes {
    /// The writes of `node` at any depth. `captured` are the variables that closures of the
    /// scope assign, which any call may therefore change.
    pub(crate) fn add(
        &mut self,
        il: &Il,
        interner: &Interner,
        node: NodeId,
        captured: &FxHashSet<u32>,
    ) {
        let kids = il.children(node);
        match (il.kind(node), il.node(node).payload) {
            (NodeKind::Assign, _) | (NodeKind::Loop, Payload::Loop(LoopKind::ForEach)) => {
                if let Some(&target) = kids.first() {
                    self.add_target(il, target);
                }
            }
            (NodeKind::Call, payload) => {
                if !matches!(payload, Payload::Builtin(_)) {
                    self.variables.extend(captured);
                }
                let by_reference = kids
                    .iter()
                    .filter_map(|&kid| reference_argument(il, interner, kid));
                self.variables.extend(by_reference);
            }
            _ => {}
        }
        for &kid in kids {
            self.add(il, interner, kid, captured);
        }
    }

    fn add_target(&mut self, il: &Il, target: NodeId) {
        let mut written = Vec::new();
        written_variables(il, target, &mut written);
        self.variables.extend(written);
        self.add_places(il, target);
    }

    /// An indexed/field store `a[i] = v` / `a.f = v` MUTATES the base object, so a later read of
    /// `a` (e.g. `a[k]`) observes it. Record the base's root var as written, or `t = a[i];
    /// a[i] = a[j]; a[j] = t` inlines `t` to `a[j] = a[i]`, which reads the already-clobbered
    /// `a[i]` and turns a swap into "set both to a[j]".
    fn add_places(&mut self, il: &Il, target: NodeId) {
        match il.kind(target) {
            NodeKind::Index | NodeKind::Field => {
                let mut base = target;
                while let (NodeKind::Index | NodeKind::Field, Some(&next)) =
                    (il.kind(base), il.children(base).first())
                {
                    base = next;
                }
                match (il.kind(base), il.node(base).payload) {
                    (NodeKind::Var, Payload::Cid(cid)) => {
                        self.variables.insert(cid);
                    }
                    _ => self.unknown_place = true,
                }
            }
            NodeKind::Seq | NodeKind::Splat => {
                for &kid in il.children(target) {
                    self.add_places(il, kid);
                }
            }
            _ => {}
        }
    }

    /// Whether `expr` may have another value after these writes.
    pub(crate) fn change(&self, il: &Il, expr: NodeId) -> bool {
        let changed = match (il.kind(expr), il.node(expr).payload) {
            (NodeKind::Var, Payload::Cid(cid)) => self.variables.contains(&cid),
            (NodeKind::Field | NodeKind::Index, _) => self.unknown_place,
            _ => false,
        };
        changed || il.children(expr).iter().any(|&kid| self.change(il, kid))
    }
}

/// The variables that the assignment target `target` binds, in source order: a variable, or
/// those of a destructuring pattern.
pub(crate) fn written_variables(il: &Il, target: NodeId, out: &mut Vec<u32>) {
    match (il.kind(target), il.node(target).payload) {
        (NodeKind::Var, Payload::Cid(cid)) => out.push(cid),
        (NodeKind::Seq | NodeKind::Splat, _) => {
            for &kid in il.children(target) {
                written_variables(il, kid, out);
            }
        }
        _ => {}
    }
}

/// The variables that the closure `lambda` changes, its parameters aside.
pub(crate) fn closure_writes(
    il: &Il,
    interner: &Interner,
    lambda: NodeId,
    out: &mut FxHashSet<u32>,
) {
    let mut written = FxHashSet::default();
    changed_variables(il, interner, lambda, &mut written);
    for &kid in il.children(lambda) {
        if let (NodeKind::Param, Payload::Cid(cid)) = (il.kind(kid), il.node(kid).payload) {
            written.remove(&cid);
        }
    }
    out.extend(written);
}

/// The variables that assignments and calls below `node` change.
pub(crate) fn changed_variables(
    il: &Il,
    interner: &Interner,
    node: NodeId,
    out: &mut FxHashSet<u32>,
) {
    for node in il.below(node) {
        let kids = il.children(node);
        match (il.kind(node), kids.first()) {
            (NodeKind::Assign, Some(&target)) => {
                let mut written = Vec::new();
                written_variables(il, target, &mut written);
                out.extend(written);
            }
            (NodeKind::Call, _) => {
                let passed = kids.iter();
                out.extend(passed.filter_map(|&kid| reference_argument(il, interner, kid)));
            }
            _ => out.extend(stored_references(il, interner, node)),
        }
    }
}

/// The variables whose references `node` stores instead of passing them to a call: `x` in
/// `q = &x` and `[&x]`. Any later call may change them.
pub(crate) fn stored_references<'a>(
    il: &'a Il,
    interner: &'a Interner,
    node: NodeId,
) -> impl Iterator<Item = u32> + 'a {
    let kids = match il.kind(node) {
        NodeKind::Call => &[][..],
        _ => il.children(node),
    };
    let reference = |&kid: &NodeId| reference_argument(il, interner, kid);
    kids.iter().filter_map(reference)
}

/// The variable that the call argument `node` lets the callee change: `x` in `&x` and `(T *)&x`.
/// `&x.f` changes no variable, only what a later read of the field sees, like any other call.
pub(crate) fn reference_argument(il: &Il, interner: &Interner, node: NodeId) -> Option<u32> {
    let mut place = node;
    let mut is_reference = false;
    while let (NodeKind::Field, Payload::Name(name), &[operand]) =
        (il.kind(place), il.node(place).payload, il.children(place))
    {
        let marker = interner.resolve(name).strip_prefix('\\')?;
        is_reference |= marker == nose_semantics::REFERENCE_MARKER;
        place = operand;
    }
    match (il.kind(place), il.node(place).payload) {
        (NodeKind::Var, Payload::Cid(cid)) if is_reference => Some(cid),
        _ => None,
    }
}

/// Whether `node` evaluates only its first operand for certain: `a && b`, `a ? b : c`, `a ?? b`.
pub(crate) fn may_skip_operands(il: &Il, node: NodeId) -> bool {
    match (il.kind(node), il.node(node).payload) {
        (NodeKind::If, _) => true,
        (NodeKind::BinOp, Payload::Op(op)) => matches!(op, Op::And | Op::Or),
        (NodeKind::Call, Payload::Builtin(builtin)) => builtin == Builtin::ValueOrDefault,
        _ => false,
    }
}
