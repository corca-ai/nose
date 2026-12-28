use super::*;
use nose_il::LoopKind;

/// One `except` / `rescue` / `catch` clause.
pub(crate) struct HandlerClause {
    pub span: Span,
    /// The exception types as written, or `None` when the clause catches everything.
    pub types: Option<String>,
    /// What stands for the exception in the type test, if not all of the types are written out.
    pub value: Option<NodeId>,
    /// The variable that receives the exception.
    pub binding: Option<NodeId>,
    pub block: NodeId,
}

/// Lower the clauses of a `try` to its one handler block: `if caught T1 { b1 } else if caught T2
/// { b2 } else { rethrow }`. An exception that no clause names keeps propagating, which is also
/// what a `try … finally` without clauses does.
pub(crate) fn exception_handler(
    lo: &mut Lowering,
    span: Span,
    clauses: Vec<HandlerClause>,
) -> NodeId {
    let mut handler = rethrow_block(lo, span);
    for clause in clauses.into_iter().rev() {
        let block = bind_exception(lo, clause.binding, clause.block);
        let Some(types) = clause.types else {
            handler = block;
            continue;
        };
        let exception = clause.value.unwrap_or_else(|| {
            let null = Payload::Lit(LitClass::Null);
            lo.add(NodeKind::Lit, null, clause.span, &[])
        });
        let tag = format!("{}{types}", nose_semantics::CAUGHT_TYPE_MARKER);
        let caught = lo.tagged_operand(&tag, clause.span, exception);
        handler = lo.add(
            NodeKind::If,
            Payload::None,
            clause.span,
            &[caught, block, handler],
        );
    }
    handler
}

/// Start the handler `block` with an assignment of the exception to `binding`, if the block
/// mentions it. The name is then a variable like any other, and one that existed before is seen
/// to change. A name that is never read makes no difference: `catch (e) { stop() }` stays equal
/// to `catch { stop() }`.
pub(crate) fn bind_exception(lo: &mut Lowering, binding: Option<NodeId>, block: NodeId) -> NodeId {
    let Some(binding) = binding.filter(|&binding| mentions_name_of(lo, block, binding)) else {
        return block;
    };
    let span = lo.b.node(binding).span;
    let exception = lo.add(NodeKind::Lit, Payload::Lit(LitClass::Null), span, &[]);
    // The exceptions of a handler and of one inside it are two values.
    let tag = format!("caught{}", nested_tries(lo, block));
    let caught = lo.tagged_operand(&tag, span, exception);
    let bind = lo.add(NodeKind::Assign, Payload::None, span, &[binding, caught]);
    let stmts = [&[bind], lo.b.children(block)].concat();
    let whole = lo.b.node(block).span;
    lo.add(NodeKind::Block, Payload::None, whole, &stmts)
}

/// Whether `block` mentions a variable of the pattern `target`.
fn mentions_name_of(lo: &Lowering, block: NodeId, target: NodeId) -> bool {
    if lo.b.kind(target) == NodeKind::Var {
        return mentions(lo, block, lo.b.payload(target));
    }
    let parts = lo.b.children(target);
    parts.iter().any(|&it| mentions_name_of(lo, block, it))
}

fn mentions(lo: &Lowering, node: NodeId, name: Payload) -> bool {
    (lo.b.kind(node) == NodeKind::Var && lo.b.payload(node) == name)
        || lo.b.children(node).iter().any(|&it| mentions(lo, it, name))
}

fn nested_tries(lo: &Lowering, node: NodeId) -> usize {
    let below = lo.b.children(node).iter().map(|&it| nested_tries(lo, it));
    below.max().unwrap_or(0) + usize::from(lo.b.kind(node) == NodeKind::Try)
}

/// The handler of a `try … finally` without clauses: the exception keeps propagating.
pub(crate) fn rethrow_block(lo: &mut Lowering, span: Span) -> NodeId {
    let rethrow = lo.add(NodeKind::Throw, Payload::None, span, &[]);
    lo.add(NodeKind::Block, Payload::None, span, &[rethrow])
}

/// Lower a C-family `do B while (C)`.
pub(crate) fn do_while_loop(
    lo: &mut Lowering,
    node: TsNode,
    lower_cond: impl FnOnce(&mut Lowering, TsNode) -> NodeId,
    lower_body: impl FnOnce(&mut Lowering, TsNode) -> NodeId,
) -> NodeId {
    let span = lo.span(node);
    let body = node
        .child_by_field_name("body")
        .map(|b| lower_body(lo, b))
        .unwrap_or_else(|| lo.empty_block(span));
    let cond = node
        .child_by_field_name("condition")
        .map(|c| lower_cond(lo, c))
        .unwrap_or_else(|| lo.empty_block(span));
    post_test_loop(lo, node.kind(), span, body, cond)
}

/// Lower a loop that runs `body` before its first test to `while true { body; if !cond { break } }`.
/// A `continue` in `body` still reaches the test, which that shape cannot express, so such a loop
/// stays closed under `tag`.
pub(crate) fn post_test_loop(
    lo: &mut Lowering,
    tag: &str,
    span: Span,
    body: NodeId,
    cond: NodeId,
) -> NodeId {
    if contains_unowned(lo, body, NodeKind::Continue) {
        return lo.raw(tag, span, &[body, cond]);
    }
    let runs_once = matches!(
        lo.b.payload(cond),
        Payload::LitInt(0) | Payload::LitBool(false)
    );
    if runs_once && !contains_unowned(lo, body, NodeKind::Break) {
        return body; // `do { … } while (0)`
    }
    // The test stands at the condition: a region over the whole loop has to hold the body too.
    let at = lo.b.node(cond).span;
    let leave = lo.add(NodeKind::Break, Payload::None, at, &[]);
    let test = if runs_once {
        leave
    } else {
        let done = lo.add(NodeKind::UnOp, Payload::Op(Op::Not), at, &[cond]);
        let leave = lo.add(NodeKind::Block, Payload::None, at, &[leave]);
        lo.add(NodeKind::If, Payload::None, at, &[done, leave])
    };
    let body = lo.add(NodeKind::Block, Payload::None, span, &[body, test]);
    let always = lo.add(NodeKind::Lit, Payload::LitBool(true), span, &[]);
    lo.add(
        NodeKind::Loop,
        Payload::Loop(LoopKind::While),
        span,
        &[always, body],
    )
}

/// Whether `node` holds an unlabeled `target` (`Break` or `Continue`) that belongs to a
/// construct around `node` rather than to a loop or function inside it.
pub(crate) fn contains_unowned(lo: &Lowering, node: NodeId, target: NodeKind) -> bool {
    let mut stack = vec![node];
    while let Some(id) = stack.pop() {
        match lo.b.kind(id) {
            kind if kind == target => return true,
            NodeKind::Loop | NodeKind::Func | NodeKind::Lambda => {}
            NodeKind::Raw
                if target == NodeKind::Break
                    && matches!(lo.b.payload(id), Payload::Name(tag)
                        if lo.interner.resolve(tag) == "switch_break") => {}
            _ => stack.extend(lo.b.children(id)),
        }
    }
    false
}
