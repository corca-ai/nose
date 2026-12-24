use super::*;

/// `a...`, `...b` and `..<b` have one bound. Without a tag they would equal that bound.
pub(super) fn lower_one_sided_range(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let tag = match (node.kind(), crate::lower::has_direct_token(node, "..<")) {
        ("open_end_range_expression", _) => "swift_range_from",
        (_, true) => "swift_range_up_to",
        (_, false) => "swift_range_through",
    };
    let bound = peel_value_child(lo, node);
    lo.tagged_operand(tag, span, bound)
}
