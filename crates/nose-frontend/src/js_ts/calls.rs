use super::expressions::lower_expr;
use super::globals::{lower_callee_expr, lower_constructor_expr, lower_own_property_guard_call};
use crate::lower::{first_named_non_comment, Lowering};
use crate::tree_sitter_ext::child_at;
use nose_il::{NodeId, NodeKind, Payload, SourceCallKind, SourceFactKind, Span};
use tree_sitter::Node as TsNode;

pub(super) fn lower_call(lo: &mut Lowering, node: TsNode) -> NodeId {
    if let Some(guard) = lower_own_property_guard_call(lo, node) {
        return guard;
    }
    let span = lo.span(node);
    let mut kids = Vec::new();
    match node.child_by_field_name("function") {
        Some(f) => {
            let callee = lower_callee_expr(lo, f);
            kids.push(lower_chain_base(lo, node, f, callee));
        }
        None => {
            let e = lo.empty_block(span);
            kids.push(e);
        }
    }
    if let Some(args) = node.child_by_field_name("arguments") {
        if args.kind() == "template_string" {
            lower_template_arguments(lo, args, &mut kids);
        } else {
            kids.extend(lower_arguments(lo, args));
        }
    }
    lo.add(NodeKind::Call, Payload::None, span, &kids)
}

pub(super) fn lower_new(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let mut kids = Vec::new();
    match node.child_by_field_name("constructor") {
        Some(c) => kids.push(lower_constructor_expr(lo, c)),
        None => {
            let e = lo.empty_block(span);
            kids.push(e);
        }
    }
    if let Some(args) = node.child_by_field_name("arguments") {
        kids.extend(lower_arguments(lo, args));
    }
    lo.record_source_fact(span, SourceFactKind::Call(SourceCallKind::Construct));
    lo.add(NodeKind::Call, Payload::None, span, &kids)
}

fn lower_arguments(lo: &mut Lowering, args: TsNode) -> Vec<NodeId> {
    Lowering::named_children(args)
        .into_iter()
        .map(|arg| {
            let value = lower_expr(lo, arg);
            if arg.kind() == "spread_element" {
                // `f(...xs)` passes the elements, `f(xs)` the array.
                lo.tagged_operand("spread", lo.span(arg), value)
            } else {
                value
            }
        })
        .collect()
}

/// `` tag`a${x}b` `` calls `tag` with the string parts and each substitution, so it equals
/// neither `` tag(`a${x}b`) `` nor `tag("a", x, "b")`.
fn lower_template_arguments(lo: &mut Lowering, template: TsNode, kids: &mut Vec<NodeId>) {
    let span = lo.span(template);
    let mut start = span.start_byte as usize + 1;
    for part in Lowering::named_children(template) {
        if part.kind() != "template_substitution" {
            continue;
        }
        push_template_part(lo, start, part.start_byte(), span, kids);
        start = part.end_byte();
        if let Some(value) = first_named_non_comment(part) {
            kids.push(lower_expr(lo, value));
        }
    }
    push_template_part(lo, start, template.end_byte() - 1, span, kids);
}

fn push_template_part(
    lo: &mut Lowering,
    start: usize,
    end: usize,
    span: Span,
    kids: &mut Vec<NodeId>,
) {
    let source = lo.src.get(start..end).unwrap_or_default();
    let text = String::from_utf8_lossy(source).into_owned();
    let text = lo.str_content(&text, span);
    kids.push(lo.tagged_operand("template", span, text));
}

/// Mark the base of a member, index or call access that `?.` may skip. In `a?.b.c` a nullish `a`
/// skips the whole chain; parentheses end the chain, so `(a?.b).c` still reads `.c`.
pub(super) fn lower_chain_base(
    lo: &mut Lowering,
    access: TsNode,
    base: TsNode,
    lowered: NodeId,
) -> NodeId {
    let optional = (0..access.child_count())
        .filter_map(|index| child_at(access, index))
        .find(|child| child.kind() == "optional_chain" || child.kind() == "?.");
    if let Some(optional) = optional {
        let mut span = lo.span(base);
        let end = lo.span(optional);
        (span.end_byte, span.end_line) = (end.end_byte, end.end_line);
        return lo.tagged_operand("?.", span, lowered);
    }
    if base.kind() == "parenthesized_expression" && ends_optional_chain(base) {
        return lo.tagged_operand("(?.)", lo.span(base), lowered);
    }
    lowered
}

/// Whether the parentheses `node` hold an optional chain, and so cut it off.
fn ends_optional_chain(node: TsNode) -> bool {
    let mut current = node;
    loop {
        let next = match current.kind() {
            "parenthesized_expression" | "non_null_expression" => first_named_non_comment(current),
            "member_expression" | "subscript_expression" | "call_expression" => {
                if crate::lower::node_has_child_kind(current, "optional_chain")
                    || crate::lower::node_has_child_kind(current, "?.")
                {
                    return true;
                }
                current
                    .child_by_field_name("object")
                    .or_else(|| current.child_by_field_name("function"))
            }
            _ => None,
        };
        let Some(next) = next else { return false };
        // An inner pair of parentheses already ended whatever chain it holds.
        if next.kind() == "parenthesized_expression" && current.kind() != next.kind() {
            return false;
        }
        current = next;
    }
}
