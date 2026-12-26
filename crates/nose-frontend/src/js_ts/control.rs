use super::declarations::lower_var_decl;
use super::expressions::lower_expr;
use super::operators::js_bin_op;
use super::{lower_block, lower_stmt};
use crate::lower::{first_named_non_comment, Lowering, SwitchArm};
use nose_il::{
    Builtin, LitClass, LoopKind, NodeId, NodeKind, Op, Payload, SourceFactKind, SourceOperatorKind,
    Span,
};
use tree_sitter::Node as TsNode;

pub(super) fn lower_aug_assignment(lo: &mut Lowering, node: TsNode) -> NodeId {
    if node
        .child_by_field_name("operator")
        .is_some_and(|o| lo.text(o) == "??=")
    {
        if let Some(raw) = crate::lower::operand_copy_boundary(lo, node, lower_expr) {
            return raw;
        }
        let span = lo.span(node);
        let left = node.child_by_field_name("left");
        let lhs1 = left
            .map(|l| crate::lower::copied_operand(lo, 3, |lo| lower_expr(lo, l)))
            .unwrap_or_else(|| lo.empty_block(span));
        let lhs2 = left
            .map(|l| crate::lower::copied_operand(lo, 3, |lo| lower_expr(lo, l)))
            .unwrap_or_else(|| lo.empty_block(span));
        let rhs = node
            .child_by_field_name("right")
            .map(|r| lower_expr(lo, r))
            .unwrap_or_else(|| lo.empty_block(span));
        let null_lit = lo.add(NodeKind::Lit, Payload::Lit(LitClass::Null), span, &[]);
        let cond = lo.add(
            NodeKind::BinOp,
            Payload::Op(Op::Eq),
            span,
            &[lhs2, null_lit],
        );
        let lhs3 = left
            .map(|l| crate::lower::copied_operand(lo, 3, |lo| lower_expr(lo, l)))
            .unwrap_or_else(|| lo.empty_block(span));
        let value = lo.add(NodeKind::If, Payload::None, span, &[cond, rhs, lhs3]);
        return lo.add(NodeKind::Assign, Payload::None, span, &[lhs1, value]);
    }
    crate::lower::compound_assignment(
        lo,
        node,
        crate::lower::by_operator(js_bin_op),
        lower_expr,
        lower_expr,
    )
}

/// `x++` where its value is used: the stored value is the new one, the result the old one.
pub(super) fn lower_update_value(lo: &mut Lowering, node: TsNode) -> NodeId {
    let update = lower_update(lo, node);
    crate::lower::update_result(lo, node, update)
}

/// Lower an expression whose value is dropped, where `x++` and `++x` are the same.
pub(super) fn lower_discarded_expr(lo: &mut Lowering, node: TsNode) -> NodeId {
    match node.kind() {
        "update_expression" => lower_update(lo, node),
        "sequence_expression" => {
            let kids: Vec<NodeId> = Lowering::named_children(node)
                .into_iter()
                .map(|c| lower_discarded_expr(lo, c))
                .collect();
            lo.add(NodeKind::Seq, Payload::None, lo.span(node), &kids)
        }
        _ => lower_expr(lo, node),
    }
}

/// `x++` / `++x` / `x--`  →  `x = x +/- 1`.
pub(super) fn lower_update(lo: &mut Lowering, node: TsNode) -> NodeId {
    if let Some(raw) = crate::lower::operand_copy_boundary(lo, node, lower_expr) {
        return raw;
    }
    let span = lo.span(node);
    let op = match node.child_by_field_name("operator").map(|o| lo.text(o)) {
        Some("--") => Op::Sub,
        _ => Op::Add,
    };
    let arg = node.child_by_field_name("argument");
    let target1 = arg
        .map(|a| crate::lower::copied_operand(lo, 2, |lo| lower_expr(lo, a)))
        .unwrap_or_else(|| lo.empty_block(span));
    let target2 = arg
        .map(|a| crate::lower::copied_operand(lo, 2, |lo| lower_expr(lo, a)))
        .unwrap_or_else(|| lo.empty_block(span));
    // `++`/`--` step by exactly 1 — emit a *concrete* `LitInt(1)` (like C does), not an
    // abstracted `Lit(Int)`, so `x++` converges with `x = x + 1` and the +1 step is
    // legible to induction-stride analysis in the value graph.
    let one = lo.int_lit("1", span);
    let binop = lo.add(NodeKind::BinOp, Payload::Op(op), span, &[target2, one]);
    lo.add(NodeKind::Assign, Payload::None, span, &[target1, binop])
}

pub(super) fn lower_if(lo: &mut Lowering, node: TsNode) -> NodeId {
    crate::lower::if_stmt(
        lo,
        node,
        |lo, c| lower_expr(lo, unwrap_paren(c)),
        lower_stmt_as_block,
        |lo, alt| {
            // else_clause wraps either a block/statement or another if (else-if).
            let inner = first_named_non_comment(alt).unwrap_or(alt);
            if inner.kind() == "if_statement" {
                lower_if(lo, inner)
            } else {
                lower_stmt_as_block(lo, inner)
            }
        },
    )
}

/// Lower a statement that may or may not be a block into a `Block`.
pub(super) fn lower_stmt_as_block(lo: &mut Lowering, node: TsNode) -> NodeId {
    crate::lower::stmt_as_block(lo, node, "statement_block", lower_block, |lo, n| {
        lower_stmt(lo, n, false)
    })
}

pub(super) fn lower_for_c(lo: &mut Lowering, node: TsNode) -> NodeId {
    crate::lower::c_style_for(
        lo,
        node,
        "initializer",
        "increment",
        |lo, n| Some(lower_for_clause_stmt(lo, n)),
        |lo, c| lower_expr(lo, strip_expr_stmt(c)),
        lower_for_clause_stmt,
        lower_stmt_as_block,
    )
}

/// The init/update slots of a C-style for may be declarations, assignments, or
/// update expressions; normalize them to a single statement node.
fn lower_for_clause_stmt(lo: &mut Lowering, node: TsNode) -> NodeId {
    match node.kind() {
        "lexical_declaration" | "variable_declaration" => lower_var_decl(lo, node),
        "assignment_expression" => crate::lower::assignment(lo, node, lower_expr, lower_expr),
        "augmented_assignment_expression" => lower_aug_assignment(lo, node),
        "update_expression" => lower_update(lo, node),
        "expression_statement" => {
            if let Some(c) = first_named_non_comment(node) {
                lower_for_clause_stmt(lo, c)
            } else {
                lo.empty_block(lo.span(node))
            }
        }
        _ => {
            let span = lo.span(node);
            let e = lower_discarded_expr(lo, node);
            lo.add(NodeKind::ExprStmt, Payload::None, span, &[e])
        }
    }
}

fn strip_expr_stmt(node: TsNode) -> TsNode {
    if node.kind() == "expression_statement" {
        first_named_non_comment(node).unwrap_or(node)
    } else {
        node
    }
}

pub(super) fn lower_for_in(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let pat = node
        .child_by_field_name("left")
        .map(|l| lower_expr(lo, l))
        .unwrap_or_else(|| lo.empty_block(span));
    let mut iter = node
        .child_by_field_name("right")
        .map(|r| lower_expr(lo, r))
        .unwrap_or_else(|| lo.empty_block(span));
    // `for (x of it)` iterates VALUES; `for (x in it)` iterates KEYS/indices. Both are
    // tree-sitter `for_in_statement`, distinguished by the `of` keyword. They are
    // behaviorally different, so for-in iterates `Keys(it)` — without this, a for-in
    // (keys) and a for-of (values) over the same collection collapse to one fingerprint.
    let is_of = crate::lower::has_direct_token(node, "of");
    if crate::lower::has_direct_token(node, "await") {
        iter = lo.tagged_operand("js_for_await", span, iter); // `x` is the awaited value.
    }
    if !is_of {
        iter = lo.add(
            NodeKind::Call,
            Payload::Builtin(Builtin::Keys),
            span,
            &[iter],
        );
    }
    let body = node
        .child_by_field_name("body")
        .map(|b| lower_stmt_as_block(lo, b))
        .unwrap_or_else(|| lo.empty_block(span));
    lo.add(
        NodeKind::Loop,
        Payload::Loop(LoopKind::ForEach),
        span,
        &[pat, iter, body],
    )
}

pub(super) fn lower_while(lo: &mut Lowering, node: TsNode) -> NodeId {
    crate::lower::while_loop(
        lo,
        node,
        |lo, c| lower_expr(lo, unwrap_paren(c)),
        lower_stmt_as_block,
    )
}

pub(super) fn lower_do_while(lo: &mut Lowering, node: TsNode) -> NodeId {
    crate::lower::do_while_loop(
        lo,
        node,
        |lo, c| lower_expr(lo, unwrap_paren(c)),
        lower_stmt_as_block,
    )
}

/// `break` / `continue`. A label on the innermost loop changes nothing; any other label jumps
/// further than the IL's `Break` and `Continue` can say, so it stays closed.
pub(super) fn lower_jump(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let is_break = node.kind() == "break_statement";
    let levels = node
        .child_by_field_name("label")
        .map_or(0, |label| levels_to_label(lo, node, label, is_break));
    let (kind, tag) = if is_break {
        (NodeKind::Break, "js_labeled_break")
    } else {
        (NodeKind::Continue, "js_labeled_continue")
    };
    if levels == 0 {
        return lo.add(kind, Payload::None, span, &[]);
    }
    let levels = lo.int_lit(&levels.to_string(), span);
    lo.add(NodeKind::Seq, Payload::Name(lo.sym(tag)), span, &[levels])
}

/// How many enclosing jump targets a labeled jump skips.
fn levels_to_label(lo: &Lowering, jump: TsNode, label: TsNode, is_break: bool) -> usize {
    let mut levels = 0;
    let mut current = jump;
    while let Some(parent) = current.parent() {
        if parent.kind() == "labeled_statement"
            && parent
                .child_by_field_name("label")
                .is_some_and(|l| lo.text(l) == lo.text(label))
        {
            // An unlabeled jump never reaches the end of a labeled block.
            return match is_jump_target(current, is_break) {
                true => levels - 1,
                false => levels + 1,
            };
        }
        levels += usize::from(is_jump_target(parent, is_break));
        current = parent;
    }
    levels + 1
}

fn is_jump_target(node: TsNode, is_break: bool) -> bool {
    match node.kind() {
        "while_statement" | "do_statement" | "for_statement" | "for_in_statement" => true,
        "switch_statement" => is_break,
        _ => false,
    }
}

/// `switch (v) { case t: ...; default: ... }`  →  nested `if (v == t) {...} else
/// ...`; see [`crate::lower::switch_arms_to_if_chain`] for grouped labels, `break` and
/// fallthrough.
pub(super) fn lower_switch(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let scrutinee = node
        .child_by_field_name("value")
        .map(|v| lower_expr(lo, unwrap_paren(v)))
        .unwrap_or_else(|| lo.empty_block(span));
    let cases = node
        .child_by_field_name("body")
        .map(Lowering::named_children)
        .unwrap_or_default();
    let mut arms = Vec::new();
    for case in cases {
        let case_span = lo.span(case);
        let test = case.child_by_field_name("value").map(|value| {
            let label = lower_expr(lo, value);
            lower_case_test(lo, case_span, scrutinee, label, value)
        });
        arms.push(SwitchArm {
            tests: test.into_iter().collect(),
            is_default: case.kind() == "switch_default",
            body: lower_case_body_stmts(lo, case),
            span: case_span,
            falls_through: true,
        });
    }
    crate::lower::switch_arms_to_if_chain(lo, span, arms)
}

/// `case` compares with `===`. Only for the nullish labels does that differ from the
/// source-neutral `Eq`, which reads as the loose `x == null`.
fn lower_case_test(
    lo: &mut Lowering,
    case_span: Span,
    scrutinee: NodeId,
    label: NodeId,
    source: TsNode,
) -> NodeId {
    let nullish = matches!(source.kind(), "null" | "undefined");
    let span = if nullish { lo.span(source) } else { case_span };
    let test = lo.add(
        NodeKind::BinOp,
        Payload::Op(Op::Eq),
        span,
        &[scrutinee, label],
    );
    if nullish {
        lo.record_source_fact(
            span,
            SourceFactKind::Operator(SourceOperatorKind::StrictEquality),
        );
    }
    test
}

fn lower_case_body_stmts(lo: &mut Lowering, case: TsNode) -> Vec<NodeId> {
    // The `value` field is the case test, not part of the body.
    let value_id = case.child_by_field_name("value").map(|v| v.id());
    Lowering::named_children(case)
        .into_iter()
        .filter(|c| Some(c.id()) != value_id)
        .filter_map(|c| lower_stmt(lo, c, false))
        .collect()
}

pub(super) fn lower_try(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let body = node
        .child_by_field_name("body")
        .map(|b| lower_block(lo, b))
        .unwrap_or_else(|| lo.empty_block(span));
    let mut kids = vec![body];
    let handler = node.child_by_field_name("handler").and_then(|h| {
        let block = h.child_by_field_name("body").map(|b| lower_block(lo, b))?;
        let binding = h
            .child_by_field_name("parameter")
            .map(|name| lower_expr(lo, name));
        Some(crate::lower::bind_exception(lo, binding, block))
    });
    // `try … finally` without a handler passes the exception on; `catch {}` swallows it.
    kids.push(handler.unwrap_or_else(|| crate::lower::rethrow_block(lo, span)));
    if let Some(fin) = node.child_by_field_name("finalizer") {
        let f = fin
            .child_by_field_name("body")
            .map(|b| lower_block(lo, b))
            .unwrap_or_else(|| lo.empty_block(span));
        kids.push(f);
    }
    lo.add(NodeKind::Try, Payload::None, span, &kids)
}

fn unwrap_paren(node: TsNode) -> TsNode {
    if node.kind() == "parenthesized_expression" {
        first_named_non_comment(node).unwrap_or(node)
    } else {
        node
    }
}
