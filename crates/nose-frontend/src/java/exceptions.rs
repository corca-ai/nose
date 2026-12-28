use super::*;

/// `try`, `catch`, `finally` and try-with-resources → `Try[body, handler, finally?]`.
pub(super) fn lower_try(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let mut body = node
        .child_by_field_name("body")
        .map(|b| lower_block(lo, b))
        .unwrap_or_else(|| lo.empty_block(span));
    let mut catches = Vec::new();
    let mut finalizer = None;
    for child in Lowering::named_children(node) {
        match child.kind() {
            "catch_clause" => catches.push(child),
            "finally_clause" => finalizer = Some(child),
            _ => {}
        }
    }
    if let Some(resources) = node.child_by_field_name("resources") {
        for resource in Lowering::named_children(resources).into_iter().rev() {
            body = lower_resource(lo, resource, body);
        }
        if catches.is_empty() && finalizer.is_none() {
            return body;
        }
    }

    let clauses = catches
        .into_iter()
        .map(|clause| {
            let span = lo.span(clause);
            crate::lower::HandlerClause {
                span,
                types: Some(catch_types(lo, clause)),
                value: None,
                binding: Lowering::named_children(clause)
                    .into_iter()
                    .find_map(|child| child.child_by_field_name("name"))
                    .map(|name| lo.var(lo.text(name), lo.span(name))),
                block: clause
                    .child_by_field_name("body")
                    .map(|b| lower_block(lo, b))
                    .unwrap_or_else(|| lo.empty_block(span)),
            }
        })
        .collect();
    let handler = crate::lower::exception_handler(lo, span, clauses);
    let mut kids = vec![body, handler];
    if let Some(finalizer) = finalizer {
        kids.push(
            first_named_non_comment(finalizer)
                .map(|b| lower_block(lo, b))
                .unwrap_or_else(|| lo.empty_block(span)),
        );
    }
    lo.add(NodeKind::Try, Payload::None, span, &kids)
}

/// The types that `clause` names, as written.
fn catch_types(lo: &Lowering, clause: TsNode) -> String {
    Lowering::named_children(clause)
        .into_iter()
        .filter(|child| child.kind() == "catch_formal_parameter")
        .flat_map(Lowering::named_children)
        .find(|child| child.kind() == "catch_type")
        .map(|types| lo.type_spelling(types))
        .unwrap_or_default()
}

/// `try (R r = init) { body }` → `r = init; try { body } finally { close r }`.
fn lower_resource(lo: &mut Lowering, resource: TsNode, body: NodeId) -> NodeId {
    let span = lo.span(resource);
    let mut stmts = Vec::new();
    let target = |lo: &mut Lowering| match resource.child_by_field_name("name") {
        Some(name) => lo.var(lo.text(name), lo.span(name)),
        // `try (existing)` closes a variable or field declared elsewhere.
        None => first_named_non_comment(resource)
            .map(|place| lower_expr(lo, place))
            .unwrap_or_else(|| lo.empty_block(span)),
    };
    if let Some(value) = resource.child_by_field_name("value") {
        let place = target(lo);
        let value = lower_expr(lo, value);
        stmts.push(lo.add(NodeKind::Assign, Payload::None, span, &[place, value]));
    }
    let place = target(lo);
    let close = lower_marker_stmt(lo, "close", span, place);
    let close = lo.add(NodeKind::Block, Payload::None, span, &[close]);
    let rethrow = crate::lower::rethrow_block(lo, span);
    let end = lo.b.node(body).span;
    let whole = Span {
        end_byte: end.end_byte,
        end_line: end.end_line,
        ..span
    };
    stmts.push(lo.add(NodeKind::Try, Payload::None, whole, &[body, rethrow, close]));
    lo.add(NodeKind::Block, Payload::None, whole, &stmts)
}

/// `synchronized (lock) { body }` → the body between taking and releasing `lock`.
pub(super) fn lower_synchronized(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let mut stmts = Vec::new();
    let mut release = None;
    for child in Lowering::named_children(node) {
        if child.kind() == "block" {
            stmts.push(lower_block(lo, child));
        } else {
            let lock_span = lo.span(child);
            let lock = lower_expr(lo, child);
            stmts.push(lower_marker_stmt(lo, "monitorenter", lock_span, lock));
            release = Some(lower_marker_stmt(lo, "monitorexit", span, lock));
        }
    }
    stmts.extend(release);
    lo.add(NodeKind::Block, Payload::None, span, &stmts)
}

/// An implicit runtime operation on `operand`, as an ordered effect.
fn lower_marker_stmt(lo: &mut Lowering, tag: &str, span: Span, operand: NodeId) -> NodeId {
    let marker = lo.tagged_operand(tag, span, operand);
    lo.add(NodeKind::ExprStmt, Payload::None, span, &[marker])
}
