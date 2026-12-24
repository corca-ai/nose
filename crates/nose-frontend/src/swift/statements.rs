use super::*;

pub(super) fn is_tail_expr(kind: &str) -> bool {
    is_expr_kind(kind)
        && !matches!(
            kind,
            "assignment"
                | "if_statement"
                | "switch_statement"
                | "for_statement"
                | "while_statement"
        )
}
pub(super) fn lower_block(lo: &mut Lowering, node: TsNode) -> NodeId {
    let block = Lowering::named_children(node)
        .into_iter()
        .find(|child| child.kind() == "statements")
        .unwrap_or(node);
    let stmts: Vec<NodeId> = value_children(block)
        .into_iter()
        .filter_map(|child| lower_stmt(lo, child))
        .collect();
    lo.add(NodeKind::Block, Payload::None, lo.span(block), &stmts)
}
pub(super) fn lower_stmt(lo: &mut Lowering, node: TsNode) -> Option<NodeId> {
    let span = lo.span(node);
    match node.kind() {
        "statements" | "function_body" => Some(lower_block(lo, node)),
        "function_declaration" => Some(lower_function(lo, node, false)),
        "protocol_function_declaration" => Some(lower_function(lo, node, true)),
        "class_declaration"
        | "struct_declaration"
        | "enum_declaration"
        | "protocol_declaration" => Some(lower_type(lo, node)),
        "extension_declaration" => Some(lower_extension(lo, node)),
        "property_declaration"
        | "protocol_property_declaration"
        | "protocol_property_requirements" => Some(lower_property(lo, node)),
        "assignment" => Some(lower_assignment(lo, node)),
        "control_transfer_statement" => lower_control_transfer(lo, node),
        "if_statement" | "guard_statement" => Some(lower_if(lo, node)),
        "switch_statement" => Some(lower_switch(lo, node)),
        "for_statement" => Some(lower_for(lo, node)),
        "while_statement" => Some(lower_while(lo, node)),
        "repeat_while_statement" => Some(lower_repeat_while(lo, node)),
        "do_statement" => Some(lower_do(lo, node)),
        "directive" => Some(lower_directive(lo, node)),
        "statement_label" => Some(lower_statement_label(lo, node)),
        "typealias_declaration" => {
            record_typealias_shadow(lo, node);
            None
        }
        "discard_statement" | "associatedtype_declaration" => None,
        "line_comment" | "multiline_comment" => None,
        k if is_expr_kind(k) => {
            let expr = lower_expr(lo, node);
            Some(lo.add(NodeKind::ExprStmt, Payload::None, span, &[expr]))
        }
        _ => {
            // Tree-sitter can recover some valid compact Swift declarations as
            // an ERROR/Raw subtree. Preserve the same fail-closed dispatch fact
            // that structured type/extension/property lowering would emit.
            record_all_satisfy_dispatch_barrier(lo, node);
            record_compact_map_dispatch_barrier(lo, node);
            record_flat_map_dispatch_barrier(lo, node);
            record_dictionary_default_subscript_proof_barrier(lo, span);
            let kids: Vec<NodeId> = Lowering::named_children(node)
                .into_iter()
                .map(|child| lower_expr(lo, child))
                .collect();
            Some(lo.raw(node.kind(), span, &kids))
        }
    }
}
pub(super) fn lower_directive(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    // Conditional-compilation branches can contain imports, aliases, macros,
    // or Dictionary extensions, but directive children are expression-lowered
    // rather than item-lowered. Close the controlled dispatch slice instead of
    // losing declarations hidden under #if/#elseif.
    record_dictionary_default_subscript_proof_barrier(lo, span);
    let tag = swift_directive_tag(lo.text(node));
    let kids: Vec<NodeId> = Lowering::named_children(node)
        .into_iter()
        .filter(|child| !matches!(child.kind(), "line_comment" | "multiline_comment"))
        .map(|child| lower_expr(lo, child))
        .collect();
    lo.add(NodeKind::Seq, Payload::Name(lo.sym(tag)), span, &kids)
}
fn swift_directive_tag(text: &str) -> &'static str {
    let trimmed = text.trim_start();
    if trimmed.starts_with("#elseif") {
        "swift_directive_elseif"
    } else if trimmed.starts_with("#else") {
        "swift_directive_else"
    } else if trimmed.starts_with("#endif") {
        "swift_directive_endif"
    } else if trimmed.starts_with("#if") {
        "swift_directive_if"
    } else if trimmed.starts_with("#warning") {
        "swift_directive_warning"
    } else if trimmed.starts_with("#error") {
        "swift_directive_error"
    } else if trimmed.starts_with("#sourceLocation") {
        "swift_directive_source_location"
    } else {
        "swift_directive"
    }
}
pub(super) fn lower_control_transfer(lo: &mut Lowering, node: TsNode) -> Option<NodeId> {
    let span = lo.span(node);
    let text = lo.text(node).trim_start();
    if text.starts_with("return") {
        let kids: Vec<NodeId> = node
            .child_by_field_name("result")
            .into_iter()
            .map(|value| lower_expr(lo, value))
            .collect();
        return Some(lo.add(NodeKind::Return, Payload::None, span, &kids));
    }
    if text.starts_with("throw") {
        let kids: Vec<NodeId> = node
            .child_by_field_name("result")
            .into_iter()
            .map(|value| lower_expr(lo, value))
            .collect();
        return Some(lo.add(NodeKind::Throw, Payload::None, span, &kids));
    }
    if text.starts_with("break") {
        if let Some(label) = swift_control_transfer_label(text, "break") {
            return Some(lo.raw(&format!("swift_labeled_break {label}"), span, &[]));
        }
        return Some(lo.add(NodeKind::Break, Payload::None, span, &[]));
    }
    if text.starts_with("continue") {
        if let Some(label) = swift_control_transfer_label(text, "continue") {
            return Some(lo.raw(&format!("swift_labeled_continue {label}"), span, &[]));
        }
        return Some(lo.add(NodeKind::Continue, Payload::None, span, &[]));
    }
    None
}
pub(super) fn lower_statement_label(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let label = lo.text(node).trim().trim_end_matches(':').trim();
    if label.is_empty() {
        lo.raw("statement_label", span, &[])
    } else {
        lo.raw(&format!("swift_statement_label {label}"), span, &[])
    }
}
pub(super) fn swift_control_transfer_label<'a>(text: &'a str, keyword: &str) -> Option<&'a str> {
    let rest = text.trim_start().strip_prefix(keyword)?.trim_start();
    if rest.is_empty() {
        return None;
    }
    let label = rest
        .split(|ch: char| ch.is_whitespace() || ch == ';')
        .next()
        .unwrap_or("")
        .trim_end_matches(':');
    (!label.is_empty()).then_some(label)
}
pub(super) fn lower_assignment(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let lhs_node = node.child_by_field_name("target");
    let rhs_node = node.child_by_field_name("result");
    let op = node
        .child_by_field_name("operator")
        .map(|op| lo.text(op).trim().to_string())
        .unwrap_or_else(|| "=".to_string());
    if op != "=" {
        if let Some(raw) = crate::lower::operand_copy_boundary(lo, node, lower_expr) {
            return raw;
        }
    }
    let lhs = lhs_node
        .map(|target| match op == "=" {
            true => lower_store_target(lo, target),
            false => crate::lower::copied_operand(lo, 2, |lo| lower_store_target(lo, target)),
        })
        .unwrap_or_else(|| lo.empty_block(span));
    let rhs = rhs_node
        .map(|value| lower_expr(lo, value))
        .unwrap_or_else(|| lo.empty_block(span));
    if op == "=" {
        let assign = lo.add(NodeKind::Assign, Payload::None, span, &[lhs, rhs]);
        return crate::lower::mark_outer_store(lo, assign);
    }
    let read_lhs = lhs_node
        .map(|target| crate::lower::copied_operand(lo, 2, |lo| lower_expr(lo, target)))
        .unwrap_or_else(|| lo.empty_block(span));
    let compound_base = swift_compound_assignment_base(&op).or_else(|| {
        op.strip_suffix('=')
            .filter(|base| common_bin_op(base).is_some())
    });
    let value = compound_base
        .map(|base| lower_infix(lo, span, base, &[read_lhs, rhs]))
        .unwrap_or_else(|| lo.raw(&format!("assignment {op}"), span, &[read_lhs, rhs]));
    let assign = lo.add(NodeKind::Assign, Payload::None, span, &[lhs, value]);
    crate::lower::mark_outer_store(lo, assign)
}
pub(super) fn lower_do(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let body = first_statements_child(node)
        .map(|body| lower_block(lo, body))
        .unwrap_or_else(|| lo.empty_block(span));
    let mut clauses = Vec::new();
    for catch in Lowering::named_children(node)
        .into_iter()
        .filter(|child| child.kind() == "catch_block")
    {
        clauses.push(crate::lower::HandlerClause {
            span: lo.span(catch),
            types: caught_pattern(lo, catch),
            value: None,
            binding: caught_name(lo, catch).map(|name| lo.var(&name, lo.span(catch))),
            block: lower_catch_block(lo, catch),
        });
    }
    if clauses.is_empty() {
        return body;
    }
    let handler = crate::lower::exception_handler(lo, span, clauses);
    lo.add(NodeKind::Try, Payload::None, span, &[body, handler])
}
/// The variable that a `catch` binds. Without a pattern it is called `error`.
fn caught_name(lo: &Lowering, catch: TsNode) -> Option<String> {
    let Some(pattern) = catch.child_by_field_name("error") else {
        return Some("error".to_string());
    };
    let text = lo.text(pattern);
    let binds = text.starts_with("let ") || text.starts_with("var ");
    binds.then(|| binding_name(lo, pattern)).flatten()
}
/// What a `catch` accepts, without the variable it binds: a bare `catch` and `catch let error`
/// accept everything.
fn caught_pattern(lo: &Lowering, catch: TsNode) -> Option<String> {
    let mut parts = Vec::new();
    for part in Lowering::named_children(catch) {
        match part.kind() {
            "catch_keyword" | "statements" => {}
            "pattern" => {
                // `let error as T`
                let cast = part.child_by_field_name("name");
                let binds_all = part.child_by_field_name("bound_identifier").is_some();
                if cast.is_some() || !binds_all {
                    parts.push(lo.type_spelling(cast.unwrap_or(part)));
                }
            }
            _ => parts.push(lo.type_spelling(part)),
        }
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}
pub(super) fn lower_catch_block(lo: &mut Lowering, node: TsNode) -> NodeId {
    if let Some(body) = first_statements_child(node) {
        return lower_block(lo, body);
    }
    let span = lo.span(node);
    let stmts: Vec<NodeId> = Lowering::named_children(node)
        .into_iter()
        .filter(|child| child.kind() != "catch_keyword")
        .filter_map(|child| lower_stmt(lo, child))
        .collect();
    lo.add(NodeKind::Block, Payload::None, span, &stmts)
}
