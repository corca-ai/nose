use super::*;

/// A block's trailing expression (no semicolon, not a statement/item/comment).
pub(super) fn is_tail_expr(k: &str) -> bool {
    !matches!(
        k,
        "expression_statement"
            | "let_declaration"
            | "empty_statement"
            | "line_comment"
            | "block_comment"
    ) && !is_item(k)
}
pub(super) fn lower_block(lo: &mut Lowering, node: TsNode) -> NodeId {
    crate::lower::collect_into(lo, node, NodeKind::Block, lower_item)
}
pub(super) fn lower_stmt(lo: &mut Lowering, node: TsNode) -> Option<NodeId> {
    let span = lo.span(node);
    match node.kind() {
        "let_declaration" => Some(lower_let(lo, node)),
        "expression_statement" => {
            let inner = first_named_non_comment(node)?;
            match inner.kind() {
                // assignments and control flow are statements, not expr-statements —
                // lower directly so they converge with other languages' forms.
                "assignment_expression" | "compound_assignment_expr" => Some(lower_expr(lo, inner)),
                k if is_control_expr(k) => Some(lower_expr(lo, inner)),
                _ => {
                    let e = lower_expr(lo, inner);
                    if inner.kind() == "break_expression" && lo.b.kind(e) == NodeKind::Block {
                        return Some(e); // `break value`
                    }
                    Some(lo.add(NodeKind::ExprStmt, Payload::None, span, &[e]))
                }
            }
        }
        "empty_statement" => None,
        // an item appearing in a block (nested fn, etc.)
        k if is_item(k) => lower_item(lo, node),
        // a bare expression as the block's tail
        _ => Some(lower_expr(lo, node)),
    }
}
/// `let PAT = v;`, and `let PAT = v else { … };` as `if !(v matches PAT) { … }` before the
/// bindings.
fn lower_let(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let pattern = node.child_by_field_name("pattern");
    let rhs = node
        .child_by_field_name("value")
        .map(|v| lower_expr(lo, v))
        .unwrap_or_else(|| lo.add(NodeKind::Lit, Payload::Lit(LitClass::Null), span, &[]));
    if let Some(local) = pattern.and_then(|pattern| ident_of(lo, pattern)) {
        let type_domain = node
            .child_by_field_name("type")
            .and_then(|ty| lo.type_domain_from_text_with_dependencies(lo.text(ty)));
        if let Some(domain) = type_domain {
            let local = lo.interner.resolve(local).to_string();
            lo.record_binding_domain_resolution(span, &local, domain);
        }
        let lhs = lo.add(NodeKind::Var, Payload::Name(local), span, &[]);
        return lo.add(NodeKind::Assign, Payload::None, span, &[lhs, rhs]);
    }
    let mut stmts = Vec::new();
    if let Some(pattern) = pattern {
        let mut value = rhs;
        if let Some(diverge) = node.child_by_field_name("alternative") {
            if lo.b.kind(rhs) != NodeKind::Var {
                value = bind_temporary(lo, pattern, rhs, span, &mut stmts);
            }
            if let Some(test) = lower_match_pattern_condition(lo, value, pattern, span) {
                let missed = lo.add(NodeKind::UnOp, Payload::Op(Op::Not), span, &[test]);
                let diverge = lower_block(lo, diverge);
                stmts.push(lo.add(NodeKind::If, Payload::None, span, &[missed, diverge]));
            }
        }
        stmts.extend(rust_bind_pattern(lo, pattern, value, span));
    }
    match stmts.as_slice() {
        [] => {
            // `let _ = v;` binds nothing but still evaluates `v`.
            let nothing = lo.empty_block(span);
            lo.add(NodeKind::Assign, Payload::None, span, &[nothing, rhs])
        }
        [only] => *only,
        _ => lo.add(NodeKind::Block, Payload::None, span, &stmts),
    }
}
pub(super) fn is_item(k: &str) -> bool {
    matches!(
        k,
        "function_item" | "impl_item" | "trait_item" | "struct_item" | "enum_item" | "mod_item"
    )
}
pub(super) fn is_control_expr(k: &str) -> bool {
    matches!(
        k,
        "if_expression"
            | "match_expression"
            | "for_expression"
            | "while_expression"
            | "loop_expression"
    )
}
pub(super) fn lower_if(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let mut binds = Vec::new();
    let cond = node
        .child_by_field_name("condition")
        .map(|c| lower_cond(lo, c, &mut binds))
        .unwrap_or_else(|| lo.empty_block(span));
    let then = node
        .child_by_field_name("consequence")
        .map(|c| lower_block(lo, c))
        .unwrap_or_else(|| lo.empty_block(span));
    let then = block_after(lo, binds, then);
    let mut kids = vec![cond, then];
    if let Some(alt) = node.child_by_field_name("alternative") {
        // `else` wraps a block or another if_expression
        let e = first_named_non_comment(alt)
            .map(|c| lower_expr(lo, c))
            .unwrap_or_else(|| lower_expr(lo, alt));
        kids.push(e);
    }
    lo.add(NodeKind::If, Payload::None, span, &kids)
}
/// `block` with the assignments that bind the names of a pattern in front.
pub(super) fn block_after(lo: &mut Lowering, mut binds: Vec<NodeId>, block: NodeId) -> NodeId {
    if binds.is_empty() {
        return block;
    }
    let span = lo.b.node(block).span;
    binds.push(block);
    lo.add(NodeKind::Block, Payload::None, span, &binds)
}
/// `if let PAT = expr` / `let PAT = expr` condition → preserve the pattern test
/// as `expr == PAT`. Rust enum-variant/const pattern resolution is still carried
/// by post-lower occurrence evidence on the lowered pattern nodes. The assignments for the names
/// that the pattern binds go to `binds`; they belong in front of the body.
fn lower_cond(lo: &mut Lowering, node: TsNode, binds: &mut Vec<NodeId>) -> NodeId {
    let parts = match node.kind() {
        "let_chain" => Lowering::named_children(node),
        _ => vec![node],
    };
    let span = lo.span(node);
    let mut places = Vec::new();
    let mut acc = None;
    for part in parts {
        if is_type_level(part.kind()) {
            continue;
        }
        let test = match part.kind() {
            "let_condition" => lower_let_condition(lo, part, &mut places, binds),
            _ => lower_condition_with(lo, part, &places),
        };
        acc = crate::lower::combine_optional_conditions(lo, span, acc, Some(test));
    }
    acc.unwrap_or_else(|| lo.empty_block(span))
}
/// A `let` outside of an `if` or `while` condition, for example in the guard of an arm. The names
/// that it binds do not reach their readers, so it stays opaque if there are any.
pub(super) fn lower_detached_cond(lo: &mut Lowering, node: TsNode) -> NodeId {
    let mut binds = Vec::new();
    let cond = lower_cond(lo, node, &mut binds);
    if binds.is_empty() {
        return cond;
    }
    lo.raw(node.kind(), lo.span(node), &[cond])
}
fn lower_let_condition(
    lo: &mut Lowering,
    node: TsNode,
    places: &mut Vec<(Symbol, NodeId)>,
    binds: &mut Vec<NodeId>,
) -> NodeId {
    let span = lo.span(node);
    let Some(value_node) = node
        .child_by_field_name("value")
        .or_else(|| crate::lower::last_named_non_comment(node))
    else {
        return lo.raw(node.kind(), span, &[]);
    };
    let value = lower_condition_with(lo, value_node, places);
    let Some(pattern) = node.child_by_field_name("pattern") else {
        return value;
    };
    // The assignments run in order, so a later value reads the names that are already assigned.
    let assigned = match places.is_empty() {
        true => value,
        false => {
            crate::lower::operand_copy_boundary(lo, value_node, lower_expr).unwrap_or_else(|| {
                crate::lower::copied_operand(lo, 2, |lo| lower_expr(lo, value_node))
            })
        }
    };
    binds.extend(rust_bind_pattern(lo, pattern, assigned, span));
    let test = lower_match_pattern_condition(lo, value, pattern, span);
    places.extend(pattern_places(lo, pattern, value, span));
    test.unwrap_or(value)
}
#[cfg(test)]
pub(super) fn rust_item_declares_name(src: &str, name: &str) -> bool {
    const ITEM_PREFIXES: &[&str] = &[
        "const", "static", "fn", "struct", "enum", "union", "type", "mod", "trait",
    ];
    src.lines()
        .map(strip_rust_line_comment)
        .map(rust_identifier_tokens)
        .any(|tokens| rust_tokens_declare_name(&tokens, ITEM_PREFIXES, name))
}
#[cfg(test)]
pub(super) fn strip_rust_line_comment(line: &str) -> &str {
    line.split_once("//").map(|(code, _)| code).unwrap_or(line)
}
#[cfg(test)]
pub(super) fn rust_identifier_tokens(line: &str) -> Vec<&str> {
    line.split(|ch: char| !(ch == '_' || ch.is_ascii_alphanumeric()))
        .filter(|token| !token.is_empty())
        .collect()
}
#[cfg(test)]
pub(super) fn rust_tokens_declare_name(
    tokens: &[&str],
    item_prefixes: &[&str],
    name: &str,
) -> bool {
    tokens.iter().enumerate().any(|(idx, token)| {
        if !item_prefixes.contains(token) {
            return false;
        }
        tokens
            .get(idx + 1)
            .is_some_and(|candidate| !rust_item_qualifier_token(candidate) && *candidate == name)
    })
}
#[cfg(test)]
pub(super) fn rust_item_qualifier_token(token: &str) -> bool {
    matches!(
        token,
        "pub" | "crate" | "super" | "self" | "unsafe" | "async" | "extern" | "const" | "fn"
    )
}
pub(super) fn lower_for(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let pattern = node.child_by_field_name("pattern");
    let iter = node
        .child_by_field_name("value")
        .map(|v| lower_expr(lo, v))
        .unwrap_or_else(|| lo.empty_block(span));
    let local = pattern.and_then(|pattern| ident_of(lo, pattern));
    let mut binds = Vec::new();
    let pat = match (local, pattern) {
        (Some(local), _) => lo.add(NodeKind::Var, Payload::Name(local), span, &[]),
        // `for (i, x) in xs` is `for item in xs { i = item.0; x = item.1; … }`.
        (None, Some(pattern)) => {
            let item = lo.matched_var(pattern, span);
            binds = rust_bind_pattern(lo, pattern, item, span);
            item
        }
        (None, None) => lo.empty_block(span),
    };
    let mut body = node
        .child_by_field_name("body")
        .map(|b| lower_block(lo, b))
        .unwrap_or_else(|| lo.empty_block(span));
    if !binds.is_empty() {
        binds.push(body);
        body = lo.add(NodeKind::Block, Payload::None, span, &binds);
    }
    lo.add(
        NodeKind::Loop,
        Payload::Loop(LoopKind::ForEach),
        span,
        &[pat, iter, body],
    )
}
pub(super) fn lower_while(lo: &mut Lowering, node: TsNode) -> NodeId {
    let binds = std::cell::RefCell::new(Vec::new());
    crate::lower::while_loop(
        lo,
        node,
        |lo, cond| lower_cond(lo, cond, &mut binds.borrow_mut()),
        |lo, body| {
            let body = lower_block(lo, body);
            block_after(lo, binds.take(), body)
        },
    )
}
pub(super) fn lower_loop(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let cond = lo.add(NodeKind::Lit, Payload::LitBool(true), span, &[]); // `loop` ≡ while true
    let body = node
        .child_by_field_name("body")
        .map(|b| lower_block(lo, b))
        .unwrap_or_else(|| lo.empty_block(span));
    lo.add(
        NodeKind::Loop,
        Payload::Loop(LoopKind::While),
        span,
        &[cond, body],
    )
}
