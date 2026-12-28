use super::*;

pub(super) fn lower_switch(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let scrutinee = node
        .child_by_field_name("expr")
        .map(|expr| lower_expr(lo, expr));
    let entries: Vec<TsNode> = Lowering::named_children(node)
        .into_iter()
        .filter(|child| child.kind() == "switch_entry")
        .collect();
    let mut arms = Vec::new();
    for &entry in &entries {
        let (test, body) = lower_switch_entry(lo, entry, scrutinee, span);
        let chain_span = crate::lower::arm_chain_span(lo, span, &entries, entry);
        arms.push((chain_span, test, body));
    }
    let mut acc: Option<NodeId> = None;
    for (chain_span, test, body) in arms.into_iter().rev() {
        match test {
            None => acc = Some(body),
            Some(test) => {
                let mut kids = vec![test, body];
                if let Some(else_node) = acc {
                    kids.push(else_node);
                }
                acc = Some(lo.add(NodeKind::If, Payload::None, chain_span, &kids));
            }
        }
    }
    acc.unwrap_or_else(|| lo.empty_block(span))
}
fn lower_switch_entry(
    lo: &mut Lowering,
    entry: TsNode,
    scrutinee: Option<NodeId>,
    switch_span: Span,
) -> (Option<NodeId>, NodeId) {
    let span = lo.span(entry);
    let default_entry = is_default_switch_entry(lo, entry);
    let mut labels = Vec::new();
    let mut stmts = Vec::new();
    let mut in_where = false;
    for child in Lowering::named_children(entry) {
        match child.kind() {
            "where_keyword" => in_where = true,
            // `case a, b where c` guards the last pattern only.
            kind if in_where && is_expr_kind(kind) => {
                in_where = false;
                let guard = lower_condition(lo, child);
                let tests = labels.pop().into_iter().chain([guard]).collect();
                labels.push(fold_and(lo, span, tests));
            }
            "switch_pattern" | "pattern" if !default_entry => {
                labels.push(lower_switch_label(lo, child, scrutinee, span));
            }
            "statements" => {
                for stmt in value_children(child) {
                    let is_jump = lo.text(stmt) == "fallthrough";
                    if let Some(id) = (!is_jump).then(|| lower_stmt(lo, stmt)).flatten() {
                        stmts.push(id);
                    }
                }
            }
            _ if is_expr_kind(child.kind()) && !default_entry => {
                labels.push(lower_switch_label(lo, child, scrutinee, span));
            }
            _ => {}
        }
    }
    consume_switch_breaks(lo, &mut stmts);
    if falls_through(lo, entry) {
        // The IL has no edge into the next entry, so stay closed.
        let jump = lo.raw("fallthrough_statement", span, &[]);
        stmts.push(lo.add(NodeKind::ExprStmt, Payload::None, span, &[jump]));
    }
    let body = lo.add(NodeKind::Block, Payload::None, span, &stmts);
    if default_entry {
        return (None, body);
    }
    let test = if labels.is_empty() {
        Some(lo.raw("switch_case", switch_span, &[]))
    } else {
        crate::lower::fold_or_conditions(lo, span, labels)
    };
    (test, body)
}
/// `fallthrough` is a token after the statements of an entry, or their only identifier.
fn falls_through(lo: &Lowering, entry: TsNode) -> bool {
    crate::lower::has_direct_token(entry, "fallthrough")
        || first_statements_child(entry).is_some_and(|body| {
            Lowering::named_children(body)
                .last()
                .is_some_and(|stmt| lo.text(*stmt) == "fallthrough")
        })
}
/// A `break` leaves the switch, not the loop around it. At the end of an entry it does nothing;
/// anywhere else the IL has no edge past the rest of the entry, so the statement stays closed.
fn consume_switch_breaks(lo: &mut Lowering, stmts: &mut Vec<NodeId>) {
    if stmts
        .last()
        .is_some_and(|&stmt| lo.b.kind(stmt) == NodeKind::Break)
    {
        stmts.pop();
    }
    for stmt in stmts {
        if crate::lower::contains_unowned(lo, *stmt, NodeKind::Break) {
            let span = lo.b.node(*stmt).span;
            *stmt = lo.raw("switch_break", span, &[*stmt]);
        }
    }
}
fn is_default_switch_entry(lo: &Lowering, entry: TsNode) -> bool {
    let text = lo.text(entry).trim_start();
    text.starts_with("default")
        || text.starts_with("@unknown default")
        || Lowering::named_children(entry)
            .into_iter()
            .any(|child| child.kind() == "default_keyword")
}
fn lower_switch_label(
    lo: &mut Lowering,
    label: TsNode,
    scrutinee: Option<NodeId>,
    span: Span,
) -> NodeId {
    let value = match label.kind() {
        "switch_pattern" | "pattern" => lower_pattern_value(lo, label),
        _ => lower_expr(lo, label),
    };
    match scrutinee {
        Some(subject) => lo.add(
            NodeKind::BinOp,
            Payload::Op(Op::Eq),
            span,
            &[subject, value],
        ),
        None => value,
    }
}
