use super::*;

pub(super) fn lower_assignment(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    if let Some(left) = node.child_by_field_name("left") {
        clear_assigned_param_alias(lo, left);
    }
    let lhs = match node.child_by_field_name("left") {
        Some(l) => lower_expr(lo, l),
        None => lo.empty_block(span),
    };
    let rhs = match node.child_by_field_name("right") {
        Some(r) => lower_expr(lo, r),
        None => lo.empty_block(span),
    };
    lo.add(NodeKind::Assign, Payload::None, span, &[lhs, rhs])
}
pub(super) fn lower_aug_assignment(lo: &mut Lowering, node: TsNode) -> NodeId {
    if let Some(l) = node.child_by_field_name("left") {
        clear_assigned_param_alias(lo, l);
    }
    crate::lower::compound_assignment(
        lo,
        node,
        crate::lower::by_operator(py_bin_op),
        lower_expr,
        lower_expr,
    )
}
pub(super) fn clear_assigned_param_alias(lo: &mut Lowering, node: TsNode) {
    if node.kind() == "identifier" {
        let name = lo.text(node).to_string();
        lo.clear_type_domain_alias(&name);
    }
}
pub(super) fn clear_defined_param_alias(lo: &mut Lowering, node: TsNode) {
    if let Some(name) = node.child_by_field_name("name") {
        let name = lo.text(name).to_string();
        lo.clear_type_domain_alias(&name);
    }
}
pub(super) fn lower_if(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let cond = node
        .child_by_field_name("condition")
        .map(|c| lower_expr(lo, c))
        .unwrap_or_else(|| lo.empty_block(span));
    let then = node
        .child_by_field_name("consequence")
        .map(|c| lower_block(lo, c, false))
        .unwrap_or_else(|| lo.empty_block(span));

    // Collect elif/else alternatives in source order.
    let mut else_node: Option<NodeId> = None;
    let alternatives: Vec<TsNode> = {
        let mut cur = node.walk();
        node.children_by_field_name("alternative", &mut cur)
            .collect()
    };
    // Fold from the end so elifs nest into the else slot.
    for alt in alternatives.into_iter().rev() {
        match alt.kind() {
            "else_clause" => {
                let b = alt
                    .child_by_field_name("body")
                    .or_else(|| first_semantic_named_child(alt))
                    .map(|b| lower_block(lo, b, false))
                    .unwrap_or_else(|| lo.empty_block(lo.span(alt)));
                else_node = Some(b);
            }
            "elif_clause" => {
                let aspan = lo.span(alt);
                let ec = alt
                    .child_by_field_name("condition")
                    .map(|c| lower_expr(lo, c))
                    .unwrap_or_else(|| lo.empty_block(aspan));
                let eb = alt
                    .child_by_field_name("consequence")
                    .map(|c| lower_block(lo, c, false))
                    .unwrap_or_else(|| lo.empty_block(aspan));
                let mut kids = vec![ec, eb];
                if let Some(e) = else_node {
                    kids.push(e);
                }
                else_node = Some(lo.add(NodeKind::If, Payload::None, aspan, &kids));
            }
            _ => {}
        }
    }

    let mut kids = vec![cond, then];
    if let Some(e) = else_node {
        kids.push(e);
    }
    lo.add(NodeKind::If, Payload::None, span, &kids)
}
pub(super) fn lower_for(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let pat = node
        .child_by_field_name("left")
        .map(|l| lower_expr(lo, l))
        .unwrap_or_else(|| lo.empty_block(span));
    let iter = node
        .child_by_field_name("right")
        .map(|r| lower_expr(lo, r))
        .unwrap_or_else(|| lo.empty_block(span));
    let body = node
        .child_by_field_name("body")
        .map(|b| lower_block(lo, b, false))
        .unwrap_or_else(|| lo.empty_block(span));
    let loop_id = lo.add(
        NodeKind::Loop,
        Payload::Loop(LoopKind::ForEach),
        span,
        &[pat, iter, body],
    );
    let loop_id = preserve_loop_else(lo, node, loop_id);
    if crate::lower::node_has_child_kind(node, "async") {
        lo.protocol_boundary(
            span,
            nose_il::SourceProtocolKind::AsyncIteration,
            "async_for",
            &[loop_id],
        )
    } else {
        loop_id
    }
}
pub(super) fn lower_while(lo: &mut Lowering, node: TsNode) -> NodeId {
    let loop_id = crate::lower::while_loop(lo, node, lower_expr, |lo, b| lower_block(lo, b, false));
    preserve_loop_else(lo, node, loop_id)
}

fn preserve_loop_else(lo: &mut Lowering, node: TsNode, loop_id: NodeId) -> NodeId {
    let clause = semantic_named_children(node)
        .into_iter()
        .find(|child| child.kind() == "else_clause");
    let Some(clause) = clause else { return loop_id };
    let body = clause
        .child_by_field_name("body")
        .or_else(|| first_semantic_named_child(clause))
        .map(|body| lower_block(lo, body, false))
        .unwrap_or_else(|| lo.empty_block(lo.span(clause)));
    // The loop ends where its body ends; with the span of the whole statement, a region that
    // shows the `else` would match a loop without one.
    let mut loop_span = lo.span(node);
    if let Some(end) = node.child_by_field_name("body").map(|body| lo.span(body)) {
        loop_span.end_byte = end.end_byte;
        loop_span.end_line = end.end_line;
    }
    let (kind, payload) = (lo.b.kind(loop_id), lo.b.payload(loop_id));
    let children = lo.b.children(loop_id).to_vec();
    let loop_id = lo.add(kind, payload, loop_span, &children);
    // Loop completion versus break is not yet modeled by the shared loop IL.
    opaque_statement(lo, node, &[loop_id, body])
}
pub(super) fn lower_try(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    // Body statements, with the `else` clause's statements appended: Python's
    // `else` runs exactly when the body completes without raising, so under the
    // IL's `(body, handler[, finally])` try model the else IS the tail of the
    // success path. (Accepted nuance: an exception raised inside `else` is
    // modeled as catchable, where real Python would not catch it, so the
    // unread source keeps `else` for exact claims — far closer
    // than dropping the clause, which erased the success path from the value
    // fingerprint and merged try/import/else wrappers with their bare except
    // arm, #210.)
    let mut body_stmts = Vec::new();
    if let Some(b) = node.child_by_field_name("body") {
        for s in semantic_named_children(b) {
            if let Some(id) = lower_stmt(lo, s, false) {
                body_stmts.push(id);
            }
        }
    }

    let mut clauses = Vec::new();
    let mut finally_block = None;
    for child in semantic_named_children(node) {
        let block = semantic_named_children(child)
            .into_iter()
            .rev()
            .find(|part| part.kind() == "block");
        match (child.kind(), block) {
            ("else_clause", Some(block)) => {
                for s in semantic_named_children(block) {
                    if let Some(id) = lower_stmt(lo, s, false) {
                        body_stmts.push(id);
                    }
                }
            }
            ("except_clause", block) => {
                let block = block
                    .map(|block| lower_block(lo, block, false))
                    .unwrap_or_else(|| lo.empty_block(lo.span(child)));
                let (types, value) = caught_types(lo, child);
                clauses.push(crate::lower::HandlerClause {
                    span: lo.span(child),
                    types,
                    value,
                    binding: child
                        .child_by_field_name("alias")
                        .or_else(|| first_semantic_named_child(child).and_then(alias_target))
                        .map(|name| lower_expr(lo, name)),
                    block,
                });
            }
            ("finally_clause", Some(block)) => finally_block = Some(lower_block(lo, block, false)),
            _ => {}
        }
    }

    let body = lo.add(NodeKind::Block, Payload::None, span, &body_stmts);
    let mut kids = vec![body];
    kids.push(crate::lower::exception_handler(lo, span, clauses));
    if let Some(f) = finally_block {
        kids.push(f);
    }
    lo.add(NodeKind::Try, Payload::None, span, &kids)
}
/// The target in `value as target`.
pub(super) fn alias_target(node: TsNode) -> Option<TsNode> {
    let target = node.child_by_field_name("alias")?;
    first_semantic_named_child(target).or(Some(target))
}
/// The types an `except` clause names, without the variable it binds: as written, or with a value if
/// a variable stands for them. `except Exception` counts as catching everything, like a bare
/// `except`.
fn caught_types(lo: &mut Lowering, clause: TsNode) -> (Option<String>, Option<NodeId>) {
    let mut cursor = clause.walk();
    let caught: Vec<TsNode> = clause
        .children_by_field_name("value", &mut cursor)
        .map(|caught| match caught.kind() {
            "as_pattern" => first_semantic_named_child(caught).unwrap_or(caught),
            _ => caught,
        })
        .collect();
    if caught.is_empty() {
        return (None, None);
    }
    // `except*` runs for the matching part of an exception group and lets the rest go on.
    let group = match crate::lower::has_direct_token(clause, "*") {
        true => "* ",
        false => "",
    };
    if caught.iter().any(|&it| reads_file_variable(lo, it)) {
        let values: Vec<NodeId> = caught.into_iter().map(|it| lower_expr(lo, it)).collect();
        let value = match values.as_slice() {
            [value] => *value,
            _ => lo.add(NodeKind::Seq, Payload::None, lo.span(clause), &values),
        };
        return (Some(group.to_string()), Some(value));
    }
    let types: Vec<String> = caught.iter().map(|&it| lo.type_spelling(it)).collect();
    let types = types.join(", ");
    let everything = group.is_empty() && matches!(types.as_str(), "Exception" | "BaseException");
    ((!everything).then(|| format!("{group}{types}")), None)
}

/// Whether `expression` reads a name that is a parameter or is assigned somewhere in the file. Any
/// other name is a builtin, an import or a class, which its spelling identifies.
fn reads_file_variable(lo: &Lowering, expression: TsNode) -> bool {
    let variables = lo.python_variables.get_or_init(|| {
        let own;
        let tree = match lo.tree {
            Some(tree) => tree,
            None => {
                let mut root = expression;
                while let Some(parent) = root.parent() {
                    root = parent;
                }
                own = crate::lower::flat_tree::FlatTree::new(root);
                &own
            }
        };
        let grammar = expression.language();
        let names = tree.of_kind("identifier").filter(|&at| {
            let item = tree.items[at];
            let parent = tree.nodes[item.parent as usize];
            binds_name(parent.kind(), grammar.field_name_for_id(item.field))
        });
        names.map(|at| lo.sym(lo.text(tree.nodes[at]))).collect()
    });
    let mut pending = vec![expression];
    while let Some(node) = pending.pop() {
        match node.kind() {
            "identifier" if variables.contains(&lo.sym(lo.text(node))) => return true,
            "attribute" => pending.extend(node.child_by_field_name("object")),
            _ => pending.extend(semantic_named_children(node)),
        }
    }
    false
}

/// Whether a name in `field` of a `parent` node is a parameter or the target of an assignment.
fn binds_name(parent: &str, field: Option<&str>) -> bool {
    match parent {
        "assignment" | "for_statement" | "for_in_clause" => field == Some("left"),
        "default_parameter" | "typed_default_parameter" | "named_expression" => {
            field == Some("name")
        }
        "parameters"
        | "lambda_parameters"
        | "typed_parameter"
        | "pattern_list"
        | "tuple_pattern"
        | "list_pattern"
        | "list_splat_pattern"
        | "dictionary_splat_pattern"
        | "as_pattern_target" => true,
        _ => false,
    }
}

/// `block` with `stmts` before its own statements.
pub(super) fn prepend(lo: &mut Lowering, stmts: &[NodeId], block: NodeId) -> NodeId {
    if stmts.is_empty() {
        return block;
    }
    let stmts = [stmts, lo.b.children(block)].concat();
    let whole = lo.b.node(block).span;
    lo.add(NodeKind::Block, Payload::None, whole, &stmts)
}
