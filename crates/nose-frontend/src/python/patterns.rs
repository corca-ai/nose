//! `match` statements and their patterns.

use super::*;

pub(super) fn lower_match(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let subject = semantic_named_children(node)
        .into_iter()
        .find(|child| child.kind() != "block")
        .map(|child| lower_expr(lo, child))
        .unwrap_or_else(|| lo.empty_block(span));
    let clauses: Vec<TsNode> = semantic_named_children(node)
        .into_iter()
        .flat_map(|child| semantic_named_children(child).into_iter())
        .filter(|child| child.kind() == "case_clause")
        .collect();

    let mut acc = lo.empty_block(span);
    for &clause in clauses.iter().rev() {
        let chain_span = crate::lower::arm_chain_span(lo, span, &clauses, clause);
        acc = lower_case(lo, clause, subject, chain_span, acc);
    }
    acc
}

/// One `case` clause. `rest` holds the clauses after it.
fn lower_case(
    lo: &mut Lowering,
    clause: TsNode,
    subject: NodeId,
    chain_span: Span,
    rest: NodeId,
) -> NodeId {
    let span = lo.span(clause);
    let parts = semantic_named_children(clause);
    let body = parts
        .iter()
        .rfind(|child| child.kind() == "block")
        .map(|&body| lower_block(lo, body, false))
        .unwrap_or_else(|| lo.empty_block(span));
    let guard = parts
        .iter()
        .find(|child| child.kind() == "if_clause")
        .and_then(|&guard| first_semantic_named_child(guard));
    let patterns = parts.iter().filter(|child| child.kind() == "case_pattern");
    let patterns: Vec<TsNode> = patterns.copied().collect();
    let Some(&pattern) = patterns.first() else {
        return body;
    };
    let (test, capture) = if crate::lower::node_has_child_kind(clause, ",") {
        // `case 1, 2:` is `case (1, 2):`.
        let kids: Vec<NodeId> = patterns.iter().map(|&part| lower_expr(lo, part)).collect();
        let elements = lo.add(NodeKind::Seq, Payload::None, span, &kids);
        let operands = [subject, elements];
        let test = lo.add(NodeKind::BinOp, Payload::Op(Op::Eq), span, &operands);
        (Some(test), None)
    } else {
        let test = lower_match_pattern_condition(lo, subject, pattern, span);
        (test, captured_name(lo, pattern))
    };
    let parts = captured_parts(lo, &patterns, capture, subject);
    let body = prepend(lo, &parts, body);
    let Some(name) = capture else {
        let guard = guard.map(|guard| lower_expr(lo, guard));
        return match crate::lower::combine_optional_conditions(lo, span, test, guard) {
            Some(cond) => lo.add(NodeKind::If, Payload::None, chain_span, &[cond, body, rest]),
            None => body,
        };
    };
    let target = crate::lower::name_place(lo, name, lo.span(pattern));
    let bind = lo.add(NodeKind::Assign, Payload::None, span, &[target, subject]);
    let Some(test) = test else {
        // `case x if g:` binds `x` before the guard, and `x` keeps its value when the guard fails.
        let arm = match guard.map(|guard| lower_expr(lo, guard)) {
            Some(guard) => lo.add(
                NodeKind::If,
                Payload::None,
                chain_span,
                &[guard, body, rest],
            ),
            None => body,
        };
        return lo.add(NodeKind::Block, Payload::None, chain_span, &[bind, arm]);
    };
    let places = vec![(lo.sym(name), subject)];
    let guard =
        guard.map(|guard| crate::lower::with_bound_places(lo, places, |lo| lower_expr(lo, guard)));
    let cond = crate::lower::combine_optional_conditions(lo, span, Some(test), guard);
    let cond = cond.unwrap_or(test);
    let body = lo.add(NodeKind::Block, Payload::None, span, &[bind, body]);
    lo.add(NodeKind::If, Payload::None, chain_span, &[cond, body, rest])
}

/// The name that takes the whole subject: `case x:`, `case P() as x:`.
fn captured_name<'a>(lo: &Lowering<'a>, pattern: TsNode) -> Option<&'a str> {
    match pattern.kind() {
        "identifier" => Some(lo.text(pattern)),
        "dotted_name" => Some(lo.text(pattern)).filter(|name| !name.contains('.')),
        "as_pattern" => semantic_named_children(pattern)
            .last()
            .map(|&name| lo.text(name)),
        _ => captured_name(lo, grouped_pattern(pattern)?),
    }
}

/// Assignments of the names that take a part of the subject: `case [x, *rest]:`.
fn captured_parts(
    lo: &mut Lowering,
    patterns: &[TsNode],
    whole: Option<&str>,
    subject: NodeId,
) -> Vec<NodeId> {
    let mut captures = Vec::new();
    let mut pending: Vec<TsNode> = patterns.iter().rev().copied().collect();
    while let Some(node) = pending.pop() {
        for child in semantic_named_children(node).into_iter().rev() {
            let name = lo.text(child);
            let binds = match child.kind() {
                "dotted_name" => node.kind() == "case_pattern" && !name.contains('.'),
                "identifier" => matches!(node.kind(), "as_pattern" | "splat_pattern"),
                _ => false,
            };
            if !binds {
                pending.push(child);
            } else if name != "_" && whole != Some(name) {
                let span = lo.span(child);
                let tag = format!("captured{}", captures.len());
                let part = lo.tagged_operand(&tag, span, subject);
                let name = crate::lower::name_place(lo, name, span);
                captures.push(lo.add(NodeKind::Assign, Payload::None, span, &[name, part]));
            }
        }
    }
    captures
}

/// The pattern inside a wrapper or in parentheses. `(x,)` is a sequence, not a group.
fn grouped_pattern(pattern: TsNode) -> Option<TsNode> {
    let is_group = match pattern.kind() {
        "case_pattern" => true,
        "tuple_pattern" => {
            !crate::lower::node_has_child_kind(pattern, ",")
                && semantic_named_children(pattern).len() == 1
        }
        _ => false,
    };
    is_group.then(|| first_semantic_named_child(pattern))?
}

fn lower_match_pattern_condition(
    lo: &mut Lowering,
    subject: NodeId,
    pattern: TsNode,
    span: Span,
) -> Option<NodeId> {
    if pattern.kind() == "case_pattern" && first_semantic_named_child(pattern).is_none() {
        return None;
    }
    if let Some(inner) = grouped_pattern(pattern) {
        return lower_match_pattern_condition(lo, subject, inner, span);
    }
    // In Python structural pattern matching, a bare identifier is a capture pattern
    // (including `_`, the wildcard) rather than a value comparison. tree-sitter wraps
    // bare captures as either `identifier` or a one-segment `dotted_name`; qualified
    // dotted names like `Color.RED` remain value patterns.
    if pattern.kind() == "identifier"
        || (pattern.kind() == "dotted_name" && !lo.text(pattern).contains('.'))
    {
        return None;
    }
    if pattern.kind() == "union_pattern" {
        let mut conditions = Vec::new();
        for child in semantic_named_children(pattern) {
            let cond = lower_match_pattern_condition(lo, subject, child, span)?;
            conditions.push(cond);
        }
        return crate::lower::fold_or_conditions(lo, span, conditions);
    }
    if pattern.kind() == "as_pattern" {
        return first_semantic_named_child(pattern)
            .and_then(|child| lower_match_pattern_condition(lo, subject, child, span));
    }
    let pat = lower_literal_pattern(lo, pattern);
    Some(lo.add(NodeKind::BinOp, Payload::Op(Op::Eq), span, &[subject, pat]))
}

/// A pattern that is compared by value. The grammar leaves the `-` of `case -1:` outside of the
/// number, as an anonymous token.
pub(super) fn lower_literal_pattern(lo: &mut Lowering, pattern: TsNode) -> NodeId {
    let value = lower_expr(lo, pattern);
    let before = lo.src[..pattern.start_byte()].trim_ascii_end();
    if matches!(pattern.kind(), "integer" | "float") && before.ends_with(b"-") {
        let span = lo.span(pattern);
        return lo.add(NodeKind::UnOp, Payload::Op(Op::Neg), span, &[value]);
    }
    value
}
