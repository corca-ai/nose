//! Expressions without effects whose place in the program still matters: they read state that
//! a later statement may change, or they can fail.

use nose_il::{stable_symbol_hash, Builtin, Il, Lang, NodeId, NodeKind, Op, Payload};

/// Whether moving `read` past `between` could change what it returns or what ran before it fails.
pub(crate) fn effect_may_change_read(il: &Il, between: &[NodeId], read: NodeId) -> bool {
    (reads_state(il, read) || may_fail(il, read))
        && between.iter().any(|&stmt| has_effect(il, stmt))
}

/// Whether a fingerprint says between which calls and stores the outer variable `name` was read.
/// Names that hardly ever change have no such mark, as `Types` and `LIMITS` by convention.
pub fn shows_when_read(il: &Il, name: &str) -> bool {
    !matches!(name, "this" | "self" | "super" | "cls")
        && name.starts_with(|c: char| c.is_lowercase() || matches!(c, '_' | '$' | '@'))
        && !name.contains(['\\', ':', '!', '.'])
        && il
            .global_names
            .binary_search(&stable_symbol_hash(name))
            .is_err()
}

/// Whether `test` holds for a node that runs when `node` is evaluated. A closure runs later, except
/// for the ones that a known operation such as `map` calls itself.
fn any_run(il: &Il, node: NodeId, test: fn(&Il, NodeId) -> bool) -> bool {
    test(il, node)
        || il.children(node).iter().any(|&kid| match il.kind(kid) {
            NodeKind::Func => false,
            NodeKind::Lambda => runs_closures(il, node) && runs_in_closure(il, kid, test),
            _ => any_run(il, kid, test),
        })
}

fn runs_in_closure(il: &Il, closure: NodeId, test: fn(&Il, NodeId) -> bool) -> bool {
    let mut kids = il.children(closure).iter();
    kids.any(|&kid| any_run(il, kid, test))
}

/// Whether `node` calls the closures among its operands before it has a value.
pub(crate) fn runs_closures(il: &Il, node: NodeId) -> bool {
    let known_call = matches!(il.node(node).payload, Payload::Builtin(_));
    il.kind(node) == NodeKind::HoF || il.kind(node) == NodeKind::Call && known_call
}

/// Whether `node` itself runs code that is not known here or leaves the function for a while or for
/// good: a call without a contract, `await x`, `yield`, `x?` and all else that the IL has no node
/// for. All that asks what may happen between two places of the code goes by this.
pub(crate) fn runs_unknown_code(il: &Il, node: NodeId) -> bool {
    il.kind(node) == NodeKind::Raw || is_unknown_call(il, node)
}

/// Whether `node` itself, without its operands, does something that other code can notice.
fn acts(il: &Il, node: NodeId) -> bool {
    match (il.kind(node), il.node(node).payload) {
        (NodeKind::Call, Payload::Builtin(Builtin::Print | Builtin::Append)) => true,
        (NodeKind::ExprStmt | NodeKind::Throw, _) => true,
        (NodeKind::Assign, _) => {
            let target = il.children(node).first();
            target.is_some_and(|&target| il.kind(target) != NodeKind::Var)
        }
        _ => runs_unknown_code(il, node),
    }
}

/// Whether evaluating `node` does something that other code can notice.
pub(crate) fn has_effect(il: &Il, node: NodeId) -> bool {
    !matches!(il.kind(node), NodeKind::Func | NodeKind::Lambda) && any_run(il, node, acts)
}

/// What an operator does with the closure that it runs: whether that has an effect or reads state.
pub(crate) fn use_of_closure(il: &Il, closure: NodeId) -> (bool, bool) {
    let has = |test| runs_in_closure(il, closure, test);
    (has(acts), has(reads_own_state))
}

fn reads_state(il: &Il, node: NodeId) -> bool {
    any_run(il, node, reads_own_state)
}

/// Whether `node` reads state, not counting its operands.
pub(crate) fn reads_own_state(il: &Il, node: NodeId) -> bool {
    let membership = matches!(il.node(node).payload, Payload::Op(Op::In));
    // A name without a number is a variable from outside.
    let outer = il.kind(node) == NodeKind::Var && matches!(il.node(node).payload, Payload::Name(_));
    membership || outer || matches!(il.kind(node), NodeKind::Field | NodeKind::Index)
}

/// Whether a part of a loop does something that a read in a later iteration may notice. A collection
/// in `building` is known to nobody else yet.
pub(crate) fn iteration_has_effect(il: &Il, part: NodeId, building: &[u32]) -> bool {
    let kids = il.children(part);
    let builds = |target: &NodeId| match il.node(*target).payload {
        Payload::Cid(cid) => building.contains(&cid),
        _ => false,
    };
    match il.kind(part) {
        NodeKind::ExprStmt => match kids.first() {
            Some(&call) if il.node(call).payload == Payload::Builtin(Builtin::Append) => {
                let mut parts = il.children(call).iter();
                !parts.next().is_some_and(builds)
                    || parts.any(|&item| iteration_has_effect(il, item, building))
            }
            _ => true,
        },
        NodeKind::If | NodeKind::Block | NodeKind::Loop | NodeKind::Try => kids
            .iter()
            .any(|&part| iteration_has_effect(il, part, building)),
        _ => has_effect(il, part),
    }
}

fn is_unknown_call(il: &Il, node: NodeId) -> bool {
    il.kind(node) == NodeKind::Call && !matches!(il.node(node).payload, Payload::Builtin(_))
}

/// Whether `target() = value()` evaluates the value first.
pub(crate) fn assigns_value_first(lang: Lang) -> bool {
    matches!(lang, Lang::Python | Lang::Rust)
}

/// The children of `node` in the order in which they are evaluated.
pub(crate) fn in_evaluation_order(
    il: &Il,
    node: NodeId,
) -> impl Iterator<Item = (usize, NodeId)> + '_ {
    let kids = il.children(node);
    let reversed = il.kind(node) == NodeKind::Assign && assigns_value_first(il.meta.lang);
    let last = kids.len();
    let place = move |at: usize| if reversed { last - 1 - at } else { at };
    (0..last).map(move |at| (place(at), kids[place(at)]))
}

/// Whether evaluating `parts` in order runs a call before it comes to `place`, which could change
/// what `read` returns there.
pub(crate) fn call_may_change_read(il: &Il, parts: &[NodeId], place: NodeId, read: NodeId) -> bool {
    fn reaches(il: &Il, node: NodeId, place: NodeId, called: &mut bool) -> bool {
        if node == place {
            return true;
        }
        let mut parts = in_evaluation_order(il, node).map(|(_, part)| part);
        if parts.any(|part| reaches(il, part, place, called)) {
            // Go and C leave open whether an operand is read before a call after it.
            let unordered = matches!(il.meta.lang, Lang::Go | Lang::C);
            *called |= unordered && parts.any(|part| has_effect(il, part));
            return true;
        }
        *called |= acts(il, node);
        false
    }
    let mut called = false;
    (reads_state(il, read) || may_fail(il, read))
        && parts
            .iter()
            .any(|&part| reaches(il, part, place, &mut called))
        && called
}

/// Whether evaluating `node`, whose value nobody reads, can still raise an error: `xs[i]`
/// past the end, `a / b` by zero.
pub(crate) fn may_fail(il: &Il, node: NodeId) -> bool {
    il.kind(node) != NodeKind::Lambda && any_run(il, node, fails_itself)
}

/// Whether a missing element or a zero divisor ends the function.
pub(crate) fn checks_operations(lang: Lang) -> bool {
    matches!(
        lang,
        Lang::Python | Lang::Go | Lang::Java | Lang::Rust | Lang::Swift
    )
}

/// The same for `node` alone, when its operands have their values.
pub(crate) fn fails_itself(il: &Il, node: NodeId) -> bool {
    let checked = checks_operations(il.meta.lang);
    match (il.kind(node), il.node(node).payload) {
        (NodeKind::Index, _) => checked,
        (
            NodeKind::BinOp,
            Payload::Op(Op::Div | Op::TrueDiv | Op::Mod | Op::FloorDiv | Op::FloorMod),
        ) => {
            (checked || il.meta.lang == Lang::Ruby)
                && !il
                    .children(node)
                    .last()
                    .is_some_and(|&v| is_nonzero_literal(il, v))
        }
        // By a negative number.
        (NodeKind::BinOp, Payload::Op(Op::Shl | Op::Shr)) => {
            let count = il.children(node).last();
            matches!(il.meta.lang, Lang::Python | Lang::Go)
                && !count.is_some_and(|&v| matches!(il.node(v).payload, Payload::LitInt(_)))
        }
        _ => false,
    }
}

fn is_nonzero_literal(il: &Il, node: NodeId) -> bool {
    match il.node(node).payload {
        Payload::LitInt(value) => value != 0,
        Payload::LitFloat(_) => true,
        _ => false,
    }
}
