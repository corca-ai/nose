use super::*;
use crate::lower::{group_operators, OperatorPart, Precedence};

/// Lowers binary operators, prefix operators in front of them and `? :`. The grammar groups
/// many of them differently from Swift: it reads `w & mask == 0` as `w & (mask == 0)` and
/// `-a + b` as `-(a + b)`.
pub(super) fn lower_operators(lo: &mut Lowering, node: TsNode) -> NodeId {
    let mut parts = Vec::new();
    collect_parts(lo, node, &mut parts);
    bind_generic_arguments(lo, &mut parts);
    if let [OperatorPart::Operand(target), OperatorPart::Infix { node: operator, .. }, value @ ..] =
        parts.as_slice()
    {
        // `a &+= b` is an ordinary infix operator for the grammar.
        if let Some(base_op) = swift_compound_assignment_base(operator_text(lo, *operator)) {
            if let Some(raw) = crate::lower::operand_copy_boundary(lo, node, lower_expr) {
                return raw;
            }
            let span = lo.span(node);
            let left = crate::lower::copied_operand(lo, 2, |lo| lower_expr(lo, *target));
            let right = lower_parts(lo, span, value);
            let read_left = crate::lower::copied_operand(lo, 2, |lo| lower_expr(lo, *target));
            let value = lower_infix(lo, span, base_op, &[read_left, right]);
            let assign = lo.add(NodeKind::Assign, Payload::None, span, &[left, value]);
            return crate::lower::mark_outer_store(lo, assign);
        }
    }
    if let [OperatorPart::Operand(_)] = parts.as_slice() {
        return match node.kind() {
            "prefix_expression" => lower_prefix(lo, node),
            kind if is_chain_kind(kind) => lower_operand(lo, node),
            _ => lower_incomplete_operator(lo, node),
        };
    }
    lower_parts(lo, lo.span(node), &parts)
}

fn lower_parts(lo: &mut Lowering, span: Span, parts: &[OperatorPart]) -> NodeId {
    let mut op_texts = Vec::new();
    let mut middles = Vec::new();
    let mut known = true;
    for part in parts {
        if let OperatorPart::Infix {
            node,
            precedence,
            middle,
        } = part
        {
            let op_text = operator_text(lo, *node);
            known &= precedence.level == GENERIC_LEVEL || swift_precedence(op_text).is_some();
            op_texts.push(op_text);
            middles.extend(*middle);
        }
    }
    if op_texts.len() < 2 || known {
        return group(lo, span, parts);
    }
    // The precedence of a custom operator is declared elsewhere, so the grouping is unknown.
    // A chain of one operator stays flat, which no explicit grouping of it equals.
    let mut operands: Vec<NodeId> = parts
        .split(|part| matches!(part, OperatorPart::Infix { .. }))
        .map(|operand| group(lo, span, operand))
        .collect();
    if op_texts.iter().all(|op| *op == op_texts[0]) {
        return lower_infix(lo, span, op_texts[0], &operands);
    }
    operands.extend(middles.into_iter().map(|middle| lower_expr(lo, middle)));
    operands.push(lo.str_content(&op_texts.join(" "), span));
    lo.raw("swift_custom_operator_order", span, &operands)
}

fn group(lo: &mut Lowering, span: Span, parts: &[OperatorPart]) -> NodeId {
    group_operators(lo, parts, lower_operand, apply_operator)
        .unwrap_or_else(|| lo.empty_block(span))
}

/// Lowers a postfix chain such as `a.b(c)` without the operators that `collect_parts` took out.
fn lower_operand(lo: &mut Lowering, node: TsNode) -> NodeId {
    if !is_chain_kind(node.kind()) {
        return lower_expr(lo, node);
    }
    let hoisted = chain_operator(node).map(|base| base.id());
    let outer = lo.postfix_chain.replace((node.start_byte(), hoisted));
    let operand = lower_expr(lo, node);
    lo.postfix_chain = outer;
    operand
}

fn is_chain_kind(kind: &str) -> bool {
    matches!(
        kind,
        "call_expression" | "navigation_expression" | "postfix_expression"
    )
}

/// The inner nodes of a chain start where the chain does and are lowered as they are.
pub(super) fn starts_postfix_chain(lo: &Lowering, node: TsNode) -> bool {
    let start = node.start_byte();
    is_chain_kind(node.kind()) && lo.postfix_chain.is_none_or(|(chain, _)| chain != start)
}

/// A prefix operator applies to the whole chain after it: `!a.b(c)` is `!(a.b(c))`. The grammar
/// puts it on the first name, or reads `-(a)` as a call of `-` and `b + -(a)` as a call of
/// `b + -`. This is the node in the chain that holds such an operator.
fn chain_operator(chain: TsNode) -> Option<TsNode> {
    let mut node = chain;
    while is_chain_kind(node.kind()) {
        let first = node.child(0)?;
        if ends_with_operator(first) {
            return parenthesized_argument(node).map(|_| node);
        }
        node = first;
    }
    if node.kind() != "prefix_expression" {
        return None;
    }
    // The sign of a number belongs to the literal, and `.a` is a name.
    let target = node.child_by_field_name("target")?;
    let literal = matches!(target.kind(), "integer_literal" | "real_literal");
    (!literal && !crate::lower::has_direct_token(node, ".")).then_some(node)
}

fn ends_with_operator(mut node: TsNode) -> bool {
    loop {
        let last = match node.kind() {
            "prefix_expression" => node.child_by_field_name("target"),
            kind if is_operator_kind(kind) => right_operand(node),
            kind => return kind == "bang" || is_swift_operator_token_kind(kind),
        };
        match last {
            Some(last) => node = last,
            None => return false,
        }
    }
}

/// The `a` of a call suffix `(a)`.
pub(super) fn parenthesized_argument(call: TsNode) -> Option<TsNode> {
    let suffix = call
        .child(1)
        .filter(|suffix| suffix.kind() == "call_suffix")?;
    let arguments = suffix.child(0)?;
    match value_children(arguments).as_slice() {
        [only] if arguments.child(0)?.kind() == "(" => only.child_by_field_name("value"),
        _ => None,
    }
}

fn right_operand(node: TsNode) -> Option<TsNode> {
    ["rhs", "if_nil", "end", "if_false"]
        .iter()
        .find_map(|name| node.child_by_field_name(name))
}

fn collect_parts<'t>(lo: &Lowering, node: TsNode<'t>, parts: &mut Vec<OperatorPart<'t>>) {
    let field = |names: &[&str]| names.iter().find_map(|name| node.child_by_field_name(name));
    let (left, middle, right) = match node.kind() {
        "prefix_expression" => {
            let target = field(&["target"]).filter(|target| is_operator_kind(target.kind()));
            match target {
                Some(target) if prefix_text(lo, node) != "." => {
                    parts.push(OperatorPart::Prefix(node));
                    collect_parts(lo, target, parts);
                }
                _ => parts.push(OperatorPart::Operand(node)),
            }
            return;
        }
        kind if is_operator_kind(kind) => (
            field(&["lhs", "value", "start", "condition"]),
            field(&["if_true"]),
            right_operand(node),
        ),
        kind if is_chain_kind(kind) => {
            if let Some(base) = chain_operator(node) {
                if base.kind() == "prefix_expression" {
                    parts.push(OperatorPart::Prefix(base));
                } else if let Some(callee) = base.child(0) {
                    collect_parts(lo, callee, parts);
                    if let Some(OperatorPart::Operand(operator)) = parts.pop() {
                        parts.push(OperatorPart::Prefix(operator));
                    }
                }
            }
            return parts.push(OperatorPart::Operand(node));
        }
        _ => return parts.push(OperatorPart::Operand(node)),
    };
    let complete = node.kind() != "ternary_expression" || middle.is_some();
    let (Some(left), Some(right), true) = (left, right, complete) else {
        return parts.push(OperatorPart::Operand(node));
    };
    collect_parts(lo, left, parts);
    parts.push(OperatorPart::Infix {
        node,
        // `lower_parts` groups an operator without a known precedence only when it is alone.
        precedence: swift_precedence(operator_text(lo, node)).unwrap_or(Precedence {
            level: 0,
            right_associative: false,
        }),
        middle,
    });
    collect_parts(lo, right, parts);
}

/// Binds tighter than every operator.
const GENERIC_LEVEL: u8 = 9;

/// The grammar reads `a != B<C>.self` as comparisons. Swift does not allow `a < b > c`, so the two
/// belong to a generic argument. In `B<C?>.self` the second one is `?>`.
fn bind_generic_arguments(lo: &Lowering, parts: &mut [OperatorPart]) {
    for start in 0..parts.len().saturating_sub(2) {
        let [OperatorPart::Infix {
            node: open,
            precedence: before,
            ..
        }, OperatorPart::Operand(_), OperatorPart::Infix {
            node: close,
            precedence: after,
            ..
        }] = &mut parts[start..start + 3]
        else {
            continue;
        };
        if operator_text(lo, *open) == "<" && matches!(operator_text(lo, *close), ">" | "?>") {
            before.level = GENERIC_LEVEL;
            after.level = GENERIC_LEVEL;
        }
    }
}

pub(super) fn is_operator_kind(kind: &str) -> bool {
    matches!(
        kind,
        "additive_expression"
            | "multiplicative_expression"
            | "comparison_expression"
            | "equality_expression"
            | "conjunction_expression"
            | "disjunction_expression"
            | "nil_coalescing_expression"
            | "infix_expression"
            | "range_expression"
            | "bitwise_operation"
            | "ternary_expression"
    )
}

/// The precedence groups of the standard library.
fn swift_precedence(op_text: &str) -> Option<Precedence> {
    let level = match op_text {
        "<<" | ">>" | "&<<" | "&>>" => 8,
        "*" | "/" | "%" | "&" | "&*" => 7,
        "+" | "-" | "|" | "^" | "&+" | "&-" => 6,
        "..<" | "..." => 5,
        "??" => 4,
        "==" | "!=" | "<" | ">" | "<=" | ">=" | "===" | "!==" | "~=" => 3,
        "&&" => 2,
        "||" => 1,
        "?" => 0,
        _ => return None,
    };
    Some(Precedence {
        level,
        right_associative: matches!(op_text, "??" | "?"),
    })
}

fn operator_text<'a>(lo: &Lowering<'a>, node: TsNode) -> &'a str {
    match node.kind() {
        "ternary_expression" => "?",
        "nil_coalescing_expression" => "??",
        _ => node
            .child_by_field_name("op")
            .map_or("", |op| lo.text(op).trim()),
    }
}

fn prefix_text(lo: &Lowering, node: TsNode) -> String {
    swift_prefix_operator_text(lo, node, node.child_by_field_name("target"))
}

fn apply_operator(lo: &mut Lowering, node: TsNode, span: Span, operands: &[NodeId]) -> NodeId {
    match *operands {
        [operand] => {
            let op_text = prefix_text(lo, node);
            lower_prefix_operator(lo, span, &op_text, operand)
        }
        [cond, yes, no] => {
            let then = lo.add(NodeKind::Block, Payload::None, span, &[yes]);
            let els = lo.add(NodeKind::Block, Payload::None, span, &[no]);
            lo.add(NodeKind::If, Payload::None, span, &[cond, then, els])
        }
        _ => {
            let op_text = operator_text(lo, node);
            lower_infix(lo, span, op_text, operands)
        }
    }
}

pub(super) fn lower_infix(
    lo: &mut Lowering,
    span: Span,
    op_text: &str,
    operands: &[NodeId],
) -> NodeId {
    let tag = match op_text {
        "??" => {
            let payload = Payload::Builtin(Builtin::ValueOrDefault);
            return lo.add(NodeKind::Call, payload, span, operands);
        }
        "..<" => "swift_range_half_open".to_string(),
        "..." => "swift_range_closed".to_string(),
        "===" => "swift_identity_eq".to_string(),
        "!==" => "swift_identity_ne".to_string(),
        "&+" => "swift_overflow_add".to_string(),
        "&-" => "swift_overflow_sub".to_string(),
        "&*" => "swift_overflow_mul".to_string(),
        "&<<" => "swift_overflow_shl".to_string(),
        "&>>" => "swift_overflow_shr".to_string(),
        other => match common_bin_op(other) {
            Some(op) => return lo.add(NodeKind::BinOp, Payload::Op(op), span, operands),
            None => format!("swift_infix_{other}"),
        },
    };
    lo.add(NodeKind::Seq, Payload::Name(lo.sym(&tag)), span, operands)
}

/// Error recovery can leave out an operand.
fn lower_incomplete_operator(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let kids: Vec<NodeId> = Lowering::named_children(node)
        .into_iter()
        .filter(|child| is_expr_kind(child.kind()))
        .map(|child| lower_expr(lo, child))
        .collect();
    match kids.as_slice() {
        [only] => *only,
        _ => lo.raw(node.kind(), span, &kids),
    }
}
