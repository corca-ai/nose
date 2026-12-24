use super::*;
use crate::lower::Scope;

/// Where the names of the pattern at the end of `path` are visible.
pub(super) fn pattern_scope(path: &[TsNode], _: TsNode) -> Option<Scope> {
    let body = |node: &TsNode, field| Some(node.child_by_field_name(field)?.byte_range());
    path.iter().enumerate().rev().find_map(|(index, node)| {
        let around = &path[..index];
        match node.kind() {
            "let_declaration" => Some(node.end_byte()..around.last()?.end_byte()),
            "let_condition" => {
                let end = around.iter().rev().find_map(|user| match user.kind() {
                    "if_expression" => Some(body(user, "consequence")?.end),
                    "while_expression" | "match_arm" => Some(user.end_byte()),
                    _ => None,
                });
                Some(node.end_byte()..end?)
            }
            "match_arm" => Some(node.byte_range()),
            "for_expression" | "closure_expression" | "function_item" => body(node, "body"),
            _ => None,
        }
    })
}
