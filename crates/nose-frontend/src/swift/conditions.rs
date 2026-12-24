use super::*;

pub(super) fn lower_if(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let mut cond = lower_conditions(lo, node, span);
    if node.kind() == "guard_statement" {
        // The one block of a guard is its `else`: it runs when the conditions fail.
        cond = lo.add(NodeKind::UnOp, Payload::Op(Op::Not), span, &[cond]);
    }
    let (then, alt) = if_branches(node);
    let then = then
        .map(|body| lower_block(lo, body))
        .unwrap_or_else(|| lo.empty_block(span));
    let mut kids = vec![cond, then];
    if let Some(alt) = alt {
        kids.push(if alt.kind() == "if_statement" {
            lower_if(lo, alt)
        } else {
            lower_block(lo, alt)
        });
    }
    lo.add(NodeKind::If, Payload::None, span, &kids)
}
/// The branches of an `if`, or the single block of a `guard`. `else` is a leaf token, so its
/// branch is a later sibling, and an empty `{ }` has no `statements` node at all.
fn if_branches(node: TsNode) -> (Option<TsNode>, Option<TsNode>) {
    let is_branch = |child: &TsNode| matches!(child.kind(), "statements" | "if_statement");
    let children = Lowering::named_children(node);
    let else_at = children.iter().position(|child| child.kind() == "else");
    let (before, after) = children.split_at(else_at.unwrap_or(children.len()));
    let alt = after.iter().copied().find(is_branch);
    if node.kind() == "guard_statement" {
        return (alt, None);
    }
    let then = before
        .iter()
        .copied()
        .find(|child| child.kind() == "statements");
    (then, alt)
}
/// Every comma-separated condition of an `if`, `guard`, `while` or `repeat … while`, in order.
fn lower_conditions(lo: &mut Lowering, node: TsNode, span: Span) -> NodeId {
    let mut tests = Vec::new();
    for clause in condition_clauses(node) {
        tests.push(lower_condition_clause(lo, &clause, span));
    }
    fold_and(lo, span, tests)
}
/// The grammar lists the tokens of all conditions flat under the statement. A comma between two
/// conditions carries no field; one inside a tuple pattern has the `condition` field.
fn condition_clauses(node: TsNode) -> Vec<Vec<TsNode>> {
    let mut clauses: Vec<Vec<TsNode>> = Vec::new();
    let mut cursor = node.walk();
    let mut more = cursor.goto_first_child();
    while more {
        let child = cursor.node();
        match child.kind() {
            "if" | "guard" | "while" => clauses = vec![Vec::new()],
            "," if cursor.field_name().is_none() => clauses.push(Vec::new()),
            "{" | "else" if !clauses.is_empty() => break,
            kind if is_trivia(kind) => {}
            _ => {
                if let Some(clause) = clauses.last_mut() {
                    clause.push(child);
                }
            }
        }
        more = cursor.goto_next_sibling();
    }
    clauses.retain(|clause| !clause.is_empty());
    clauses
}
fn operands<'a>(part: &[TsNode<'a>]) -> Vec<TsNode<'a>> {
    part.iter()
        .copied()
        .filter(|child| child.is_named() && !is_type_level(child.kind()))
        .collect()
}
fn lower_condition_clause(lo: &mut Lowering, clause: &[TsNode], span: Span) -> NodeId {
    let eq_at = clause.iter().position(|child| child.kind() == "=");
    let (target, value) = clause.split_at(eq_at.unwrap_or(clause.len()));
    let value = operands(value).first().map(|value| lower_expr(lo, *value));
    match (clause[0].kind(), value) {
        ("case", Some(value)) => {
            let pattern = lower_case_pattern_parts(lo, span, operands(&target[1..]));
            lo.add(
                NodeKind::BinOp,
                Payload::Op(Op::Eq),
                span,
                &[value, pattern],
            )
        }
        ("value_binding_pattern", value) => {
            // `if let x` is shorthand for `if let x = x`.
            let value = value.or_else(|| {
                let bound = operands(target).get(1).copied()?;
                Some(lower_expr(lo, bound))
            });
            lo.add(
                NodeKind::Seq,
                Payload::Name(lo.sym("swift_value_binding_pattern")),
                span,
                value.as_slice(),
            )
        }
        _ => {
            let tests = operands(clause)
                .into_iter()
                .map(|child| lower_condition(lo, child))
                .collect();
            fold_and(lo, span, tests)
        }
    }
}
pub(super) fn lower_case_pattern_parts(
    lo: &mut Lowering,
    span: Span,
    parts: Vec<TsNode>,
) -> NodeId {
    let kids: Vec<NodeId> = parts
        .into_iter()
        .map(|part| lower_pattern_value(lo, part))
        .collect();
    match kids.as_slice() {
        [only] => *only,
        _ => lo.add(
            NodeKind::Seq,
            Payload::Name(lo.sym("swift_pattern")),
            span,
            &kids,
        ),
    }
}
pub(super) fn lower_condition(lo: &mut Lowering, node: TsNode) -> NodeId {
    match node.kind() {
        "condition" | "pattern" => {
            let exprs: Vec<NodeId> = value_children(node)
                .into_iter()
                .filter(|child| !is_type_level(child.kind()))
                .map(|child| lower_expr(lo, child))
                .collect();
            fold_and(lo, lo.span(node), exprs)
        }
        _ => lower_expr(lo, node),
    }
}
pub(super) fn fold_and(lo: &mut Lowering, span: Span, mut values: Vec<NodeId>) -> NodeId {
    if values.is_empty() {
        return lo.empty_block(span);
    }
    let mut acc = values.remove(0);
    for value in values {
        acc = lo.add(NodeKind::BinOp, Payload::Op(Op::And), span, &[acc, value]);
    }
    acc
}
pub(super) fn lower_while(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let cond = lower_conditions(lo, node, span);
    let body = first_statements_child(node)
        .map(|body| lower_block(lo, body))
        .unwrap_or_else(|| lo.empty_block(span));
    lo.add(
        NodeKind::Loop,
        Payload::Loop(LoopKind::While),
        span,
        &[cond, body],
    )
}
pub(super) fn lower_repeat_while(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let body = first_statements_child(node)
        .map(|body| lower_block(lo, body))
        .unwrap_or_else(|| lo.empty_block(span));
    let cond = lower_conditions(lo, node, span);
    crate::lower::post_test_loop(lo, node.kind(), span, body, cond)
}
pub(super) fn lower_for(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let item = node.child_by_field_name("item");
    let (pattern, mut bindings) = item
        .map(|item| binding_target(lo, item, lo.span(item)))
        .unwrap_or_else(|| (lo.empty_block(span), Vec::new()));
    let iterable = node
        .child_by_field_name("collection")
        .map(|collection| lower_expr(lo, collection))
        .unwrap_or_else(|| lo.empty_block(span));
    let filter = lower_for_filter(lo, node, item);
    let mut body = first_statements_child(node)
        .map(|body| lower_block(lo, body))
        .unwrap_or_else(|| lo.empty_block(span));
    if let Some(filter) = filter {
        // `for x in xs where c { … }` is `for x in xs { if c { … } }`.
        let guarded = lo.add(NodeKind::If, Payload::None, span, &[filter, body]);
        body = lo.add(NodeKind::Block, Payload::None, span, &[guarded]);
    }
    if !bindings.is_empty() {
        bindings.extend_from_slice(lo.b.children(body));
        body = lo.add(NodeKind::Block, Payload::None, span, &bindings);
    }
    let loop_node = lo.add(
        NodeKind::Loop,
        Payload::Loop(LoopKind::ForEach),
        span,
        &[pattern, iterable, body],
    );
    match swift_for_async_iteration_kind(lo.text(node)) {
        SwiftForAsyncIterationKind::Plain => lo.protocol_boundary(
            span,
            SourceProtocolKind::AsyncIteration,
            "async_for",
            &[loop_node],
        ),
        SwiftForAsyncIterationKind::Throwing => {
            let iteration = lo.protocol_boundary(
                span,
                SourceProtocolKind::AsyncIteration,
                "async_for",
                &[loop_node],
            );
            lo.protocol_boundary(
                swift_for_try_keyword_span(lo.text(node), span),
                SourceProtocolKind::TryPropagation,
                "try",
                &[iteration],
            )
        }
        SwiftForAsyncIterationKind::Sync => loop_node,
    }
}
/// The elements a `for` skips: those that fail its `case` pattern or its `where` condition.
fn lower_for_filter(lo: &mut Lowering, node: TsNode, item: Option<TsNode>) -> Option<NodeId> {
    let span = lo.span(node);
    let mut tests = Vec::new();
    if let Some(item) = item.filter(|item| item.child(0).is_some_and(|c| c.kind() == "case")) {
        let pattern = lower_case_pattern_parts(lo, span, Lowering::named_children(item));
        tests.push(lo.add(
            NodeKind::Seq,
            Payload::Name(lo.sym("swift_for_case")),
            span,
            &[pattern],
        ));
    }
    let clause = Lowering::named_children(node)
        .into_iter()
        .find(|child| child.kind() == "where_clause");
    if let Some(condition) = clause.and_then(first_expr_child) {
        tests.push(lower_condition(lo, condition));
    }
    (!tests.is_empty()).then(|| fold_and(lo, span, tests))
}
