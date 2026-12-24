use super::*;
use nose_il::LoopKind;

/// Fold a non-empty list of condition nodes with left-associative `Or`.
pub(crate) fn fold_or_conditions(
    lo: &mut Lowering,
    span: Span,
    conditions: impl IntoIterator<Item = NodeId>,
) -> Option<NodeId> {
    let mut it = conditions.into_iter();
    let mut acc = it.next()?;
    for cond in it {
        acc = lo.add(NodeKind::BinOp, Payload::Op(Op::Or), span, &[acc, cond]);
    }
    Some(acc)
}

/// Combine two optional condition nodes with `And`, preserving a lone condition.
pub(crate) fn combine_optional_conditions(
    lo: &mut Lowering,
    span: Span,
    left: Option<NodeId>,
    right: Option<NodeId>,
) -> Option<NodeId> {
    match (left, right) {
        (Some(left), Some(right)) => {
            Some(lo.add(NodeKind::BinOp, Payload::Op(Op::And), span, &[left, right]))
        }
        (Some(cond), None) | (None, Some(cond)) => Some(cond),
        (None, None) => None,
    }
}

/// Lower a `condition`/`body`-shaped CST node into a canonical `While` [`Loop`].
/// Every C-family `while` lowers identically apart from *how* its condition and
/// body sub-nodes are lowered, so each frontend supplies those two as closures
/// and shares the field-extraction, empty-fallback, and node-construction here.
pub(crate) fn while_loop(
    lo: &mut Lowering,
    node: TsNode,
    lower_cond: impl FnOnce(&mut Lowering, TsNode) -> NodeId,
    lower_body: impl FnOnce(&mut Lowering, TsNode) -> NodeId,
) -> NodeId {
    let span = lo.span(node);
    let cond = node
        .child_by_field_name("condition")
        .map(|c| lower_cond(lo, c))
        .unwrap_or_else(|| lo.empty_block(span));
    let body = node
        .child_by_field_name("body")
        .map(|b| lower_body(lo, b))
        .unwrap_or_else(|| lo.empty_block(span));
    lo.add(
        NodeKind::Loop,
        Payload::Loop(LoopKind::While),
        span,
        &[cond, body],
    )
}

/// The value of `x++` / `++x`, given its lowered assignment `x = x + 1`. An assignment yields
/// the new value; the postfix form yields the old one.
pub(crate) fn update_result(lo: &mut Lowering, node: TsNode, update: NodeId) -> NodeId {
    let operator_first = node
        .child(0)
        .is_some_and(|child| matches!(child.kind(), "++" | "--"));
    if operator_first || lo.b.kind(update) != NodeKind::Assign {
        return update;
    }
    lo.tagged_operand("postfix", lo.span(node), update)
}

/// Lower a statement that may *already* be a block into a canonical [`Block`].
/// Frontends name their block node differently (`block`, `compound_statement`,
/// `statement_block`) and lower a bare statement their own way, so the block kind
/// and the two lowerings vary as params; the "already a block? lower it : wrap the
/// single statement" decision is shared.
pub(crate) fn stmt_as_block(
    lo: &mut Lowering,
    node: TsNode,
    block_kind: &str,
    lower_block: impl FnOnce(&mut Lowering, TsNode) -> NodeId,
    lower_stmt: impl FnOnce(&mut Lowering, TsNode) -> Option<NodeId>,
) -> NodeId {
    if node.kind() == block_kind {
        lower_block(lo, node)
    } else {
        let span = lo.span(node);
        let s = lower_stmt(lo, node);
        lo.block_of_stmt(span, s)
    }
}

/// Lower a `condition`/`consequence`/`alternative`-shaped CST node into a canonical
/// [`If`]. Those three field names are *shared* across the C-family grammars, so no
/// grammar wart leaks in; only how each sub-node is lowered (and how the optional
/// else branch is resolved — a bare block, or an else-if recursion) varies, so each
/// frontend supplies those as closures and shares the field-extraction,
/// empty-fallback, and `[cond, then, else?]` construction here.
pub(crate) fn if_stmt(
    lo: &mut Lowering,
    node: TsNode,
    lower_cond: impl FnOnce(&mut Lowering, TsNode) -> NodeId,
    lower_then: impl FnOnce(&mut Lowering, TsNode) -> NodeId,
    lower_else: impl FnOnce(&mut Lowering, TsNode) -> NodeId,
) -> NodeId {
    let span = lo.span(node);
    let cond = node
        .child_by_field_name("condition")
        .map(|c| lower_cond(lo, c))
        .unwrap_or_else(|| lo.empty_block(span));
    let then = node
        .child_by_field_name("consequence")
        .map(|c| lower_then(lo, c))
        .unwrap_or_else(|| lo.empty_block(span));
    let mut kids = vec![cond, then];
    if let Some(alt) = node.child_by_field_name("alternative") {
        kids.push(lower_else(lo, alt));
    }
    lo.add(NodeKind::If, Payload::None, span, &kids)
}

/// Lower an `init`/`cond`/`update`/`body` C-style `for` into a canonical `CStyle`
/// [`Loop`]. The four sub-node lowerings are closures; the two clause field names
/// that differ across grammars (`initializer` vs `init`, `update` vs `increment`)
/// are params. A clause with several expressions (Java `i++, j--`) becomes a block of them.
/// An absent condition is `true`; every other absent or empty clause falls back to an empty
/// block so the `[init, cond, update, body]` arity is fixed.
#[allow(clippy::too_many_arguments)]
pub(crate) fn c_style_for(
    lo: &mut Lowering,
    node: TsNode,
    init_field: &str,
    update_field: &str,
    lower_init: impl FnMut(&mut Lowering, TsNode) -> Option<NodeId>,
    lower_cond: impl FnOnce(&mut Lowering, TsNode) -> NodeId,
    mut lower_update: impl FnMut(&mut Lowering, TsNode) -> NodeId,
    lower_body: impl FnOnce(&mut Lowering, TsNode) -> NodeId,
) -> NodeId {
    let span = lo.span(node);
    let init = for_clause(lo, node, init_field, lower_init);
    let cond = node
        .child_by_field_name("condition")
        .map(|c| lower_cond(lo, c))
        .filter(|&c| lo.b.kind(c) != NodeKind::Block)
        .unwrap_or_else(|| lo.add(NodeKind::Lit, Payload::LitBool(true), span, &[]));
    let update = for_clause(lo, node, update_field, |lo, u| Some(lower_update(lo, u)));
    let body = node
        .child_by_field_name("body")
        .map(|b| lower_body(lo, b))
        .unwrap_or_else(|| lo.empty_block(span));
    lo.add(
        NodeKind::Loop,
        Payload::Loop(LoopKind::CStyle),
        span,
        &[init, cond, update, body],
    )
}

fn for_clause(
    lo: &mut Lowering,
    node: TsNode,
    field: &str,
    mut lower: impl FnMut(&mut Lowering, TsNode) -> Option<NodeId>,
) -> NodeId {
    let span = lo.span(node);
    let mut cursor = node.walk();
    let parts: Vec<TsNode> = node
        .children_by_field_name(field, &mut cursor)
        .filter(|part| part.is_named() && !is_trivia(part.kind()))
        .collect();
    let lowered: Vec<NodeId> = parts.into_iter().filter_map(|p| lower(lo, p)).collect();
    match lowered.as_slice() {
        [only] => *only,
        several => lo.add(NodeKind::Block, Payload::None, span, several),
    }
}
