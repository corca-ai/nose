//! Which names a Go function assigns and which it declares.

use super::*;
use crate::lower::{NameRules, NameUse, PatternUses, Scope};

/// Lower `function` with the names that it assigns but does not declare kept as outer places.
pub(super) fn with_outer_names<T>(
    lo: &mut Lowering,
    function: TsNode,
    lower: impl FnOnce(&mut Lowering) -> T,
) -> T {
    let source = lo.src;
    let patterns = PatternUses::default();
    let name_use = |node: TsNode, child: TsNode, field: Option<&str>| {
        // A store to `_` goes nowhere.
        let is_name = child.kind() == "identifier" && child.utf8_text(source) != Ok("_");
        patterns.of(node, child, is_name, || binding(node, field))
    };
    let rules = NameRules {
        may_bind: Some(may_bind),
        name_use,
        scope_of: declared_scope,
    };
    crate::lower::with_scoped_names(lo, function, &rules, lower)
}

/// Whether [`binding`] may find a use for the children of a node of this `kind`.
fn may_bind(kind: &str) -> bool {
    matches!(
        kind,
        "short_var_declaration"
            | "var_spec"
            | "const_spec"
            | "parameter_declaration"
            | "variadic_parameter_declaration"
            | "type_switch_statement"
            | "range_clause"
            | "receive_statement"
            | "assignment_statement"
            | "inc_statement"
            | "dec_statement"
            | "expression_list"
            | "parenthesized_expression"
    )
}

/// What `node` does with the names in `field`; `None` leaves them to the list around `node`.
fn binding(node: TsNode, field: Option<&str>) -> Option<NameUse> {
    Some(match (node.kind(), field) {
        ("short_var_declaration", Some("left"))
        | ("var_spec" | "const_spec", Some("name"))
        | ("parameter_declaration" | "variadic_parameter_declaration", Some("name"))
        | ("type_switch_statement", Some("alias")) => NameUse::Declared,
        ("range_clause" | "receive_statement", Some("left")) => {
            match crate::lower::has_direct_token(node, ":=") {
                true => NameUse::Declared,
                false => NameUse::Assigned,
            }
        }
        ("assignment_statement", Some("left")) | ("inc_statement" | "dec_statement", _) => {
            NameUse::Assigned
        }
        ("expression_list" | "parenthesized_expression", _) => return None,
        _ => NameUse::Other,
    })
}

/// Where a declared name is visible. `path` holds the nodes around it.
fn declared_scope(path: &[TsNode], _: TsNode) -> Option<Scope> {
    let (index, declaration) =
        path.iter().enumerate().rev().find(|(_, node)| {
            !matches!(node.kind(), "expression_list" | "parenthesized_expression")
        })?;
    let start = match declaration.kind() {
        "short_var_declaration"
        | "var_spec"
        | "const_spec"
        | "range_clause"
        | "receive_statement" => declaration.end_byte(),
        // `switch v := v.(type) { … }`
        "type_switch_statement" => {
            let value = declaration.child_by_field_name("value")?;
            return Some(value.end_byte()..declaration.end_byte());
        }
        _ => return None,
    };
    let around = path[..index].iter().rev().find(|node| {
        matches!(
            node.kind(),
            "block"
                | "expression_case"
                | "default_case"
                | "type_case"
                | "communication_case"
                | "if_statement"
                | "for_statement"
                | "expression_switch_statement"
                | "type_switch_statement"
        )
    })?;
    Some(start..around.end_byte())
}
