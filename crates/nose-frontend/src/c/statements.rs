use super::*;

pub(super) fn lower_block(lo: &mut Lowering, node: TsNode) -> NodeId {
    crate::lower::collect_into(lo, node, NodeKind::Block, lower_stmt)
}
pub(super) fn lower_stmt(lo: &mut Lowering, node: TsNode) -> Option<NodeId> {
    let span = lo.span(node);
    match node.kind() {
        "compound_statement" => Some(lower_block(lo, node)),
        "declaration" => Some(lower_decl(lo, node)),
        "expression_statement" => {
            let c = first_named_non_comment(node)?;
            Some(match c.kind() {
                "assignment_expression" | "update_expression" => lower_discarded_expr(lo, c),
                _ => {
                    let e = lower_discarded_expr(lo, c);
                    lo.add(NodeKind::ExprStmt, Payload::None, span, &[e])
                }
            })
        }
        "if_statement" => Some(lower_if(lo, node)),
        "for_statement" => Some(lower_for(lo, node)),
        "while_statement" => Some(lower_while(lo, node)),
        "do_statement" => Some(lower_do_while(lo, node)),
        "switch_statement" => Some(lower_switch(lo, node)),
        "return_statement" => {
            let mut kids = Vec::new();
            if let Some(v) = first_named_non_comment(node) {
                kids.push(lower_expr(lo, v));
            }
            Some(lo.add(NodeKind::Return, Payload::None, span, &kids))
        }
        "break_statement" => Some(lo.add(NodeKind::Break, Payload::None, span, &[])),
        "continue_statement" => Some(lo.add(NodeKind::Continue, Payload::None, span, &[])),
        // `label: stmt` (goto target) — lower the inner statement, drop the label: every jump to
        // it stays closed.
        "labeled_statement" => Lowering::named_children(node)
            .into_iter()
            .next_back()
            .and_then(|s| lower_stmt(lo, s)),
        // `goto label` — the IL has no edge to the label, so keep the jump closed.
        "goto_statement" => {
            let label = first_named_non_comment(node)
                .map(|label| lo.str_content(lo.text(label), lo.span(label)));
            let tag = lo.sym("c_goto");
            Some(lo.add(NodeKind::Seq, Payload::Name(tag), span, label.as_slice()))
        }
        // `#if`/`#ifdef`/… conditional compilation: lower the guarded statements as a
        // Block (skip the condition), so the code inside doesn't fall through to Raw.
        "preproc_if" | "preproc_ifdef" | "preproc_else" | "preproc_elif" | "preproc_elifdef" => {
            Some(lower_preproc(lo, node))
        }
        ";"
        | "comment"
        | "preproc_call"
        | "preproc_def"
        | "preproc_function_def"
        | "preproc_include" => None,
        _ => {
            let e = lower_expr(lo, node);
            Some(lo.add(NodeKind::ExprStmt, Payload::None, span, &[e]))
        }
    }
}
/// An expression whose value is dropped, where `x++` and `++x` are the same.
fn lower_discarded_expr(lo: &mut Lowering, node: TsNode) -> NodeId {
    match node.kind() {
        "update_expression" => lower_update(lo, node),
        "comma_expression" => {
            let kids: Vec<NodeId> = Lowering::named_children(node)
                .into_iter()
                .map(|c| lower_discarded_expr(lo, c))
                .collect();
            lo.add(NodeKind::Seq, Payload::None, lo.span(node), &kids)
        }
        _ => lower_expr(lo, node),
    }
}
/// `#if COND … #endif` and friends → a `Block` of the guarded statements, skipping the
/// condition/macro name (which carry no runtime behavior). With an `#else`, only one of the
/// arms is compiled: an `If` over the condition.
pub(super) fn lower_preproc(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let cond = node
        .child_by_field_name("condition")
        .or_else(|| node.child_by_field_name("name"));
    let alternative = node.child_by_field_name("alternative");
    let mut kids = Vec::new();
    for c in Lowering::named_children(node) {
        if Some(c) == cond || Some(c) == alternative {
            continue;
        }
        if let Some(s) = lower_stmt(lo, c) {
            kids.push(s);
        }
    }
    let (Some(cond), Some(alternative)) = (cond, alternative) else {
        return lo.add(NodeKind::Block, Payload::None, span, &kids);
    };
    // Two equal arms are reported at the lines of this block, so it must not span the others.
    let arm = kids.iter().map(|&kid| lo.b.node(kid).span);
    let arm = arm
        .reduce(|all, kid| all.merge(kid))
        .unwrap_or_else(|| lo.span(cond));
    let block = lo.add(NodeKind::Block, Payload::None, arm, &kids);
    let directive = node.child(0).map(|token| token.kind()).unwrap_or("#if");
    let directive = directive.trim_start_matches('#').replace("elif", "if");
    let spelling = lo.type_spelling(cond);
    let spelling = lo.str_content(&spelling, lo.span(cond));
    let test = lo.tagged_operand(&format!("c_{directive}"), lo.span(cond), spelling);
    let alternative = lower_preproc(lo, alternative);
    lo.add(
        NodeKind::If,
        Payload::None,
        span,
        &[test, block, alternative],
    )
}
pub(super) fn lower_if(lo: &mut Lowering, node: TsNode) -> NodeId {
    crate::lower::if_stmt(lo, node, lower_expr, stmt_as_block, |lo, alt| {
        // `else` clause wraps the alternative statement.
        let inner = first_named_non_comment(alt).unwrap_or(alt);
        stmt_as_block(lo, inner)
    })
}
pub(super) fn stmt_as_block(lo: &mut Lowering, node: TsNode) -> NodeId {
    crate::lower::stmt_as_block(lo, node, "compound_statement", lower_block, lower_stmt)
}
pub(super) fn lower_for(lo: &mut Lowering, node: TsNode) -> NodeId {
    crate::lower::c_style_for(
        lo,
        node,
        "initializer",
        "update",
        |lo, init| match init.kind() {
            "declaration" => lower_stmt(lo, init),
            _ => {
                let value = lower_discarded_expr(lo, init);
                Some(lo.add(NodeKind::ExprStmt, Payload::None, lo.span(init), &[value]))
            }
        },
        lower_expr,
        lower_discarded_expr,
        stmt_as_block,
    )
}
pub(super) fn lower_while(lo: &mut Lowering, node: TsNode) -> NodeId {
    crate::lower::while_loop(lo, node, lower_expr, stmt_as_block)
}
pub(super) fn lower_do_while(lo: &mut Lowering, node: TsNode) -> NodeId {
    crate::lower::do_while_loop(lo, node, lower_expr, stmt_as_block)
}
pub(super) fn lower_switch(lo: &mut Lowering, node: TsNode) -> NodeId {
    crate::lower::switch_to_if_chain(lo, node, |k| k == "case_statement", lower_expr, lower_stmt)
}
