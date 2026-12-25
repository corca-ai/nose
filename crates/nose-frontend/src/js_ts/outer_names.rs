//! Which names a JavaScript function assigns and which it declares.

use crate::lower::{Lowering, NameRules, NameUse, PatternUses, Scope};
use tree_sitter::Node as TsNode;

/// Lower `function` with the names that it assigns but does not declare kept as outer places.
pub(super) fn with_outer_names<T>(
    lo: &mut Lowering,
    function: TsNode,
    lower: impl FnOnce(&mut Lowering) -> T,
) -> T {
    let patterns = PatternUses::default();
    let name_use = |node: TsNode, child: TsNode, field: Option<&str>| {
        let is_name = matches!(
            child.kind(),
            "identifier" | "shorthand_property_identifier_pattern"
        );
        patterns.of(node, child, is_name, || binding(node, child, field))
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
        "variable_declarator"
            | "function_declaration"
            | "generator_function_declaration"
            | "class_declaration"
            | "abstract_class_declaration"
            | "required_parameter"
            | "optional_parameter"
            | "arrow_function"
            | "catch_clause"
            | "formal_parameters"
            | "for_in_statement"
            | "assignment_expression"
            | "augmented_assignment_expression"
            | "update_expression"
            | "object_pattern"
            | "array_pattern"
            | "rest_pattern"
            | "pair_pattern"
            | "assignment_pattern"
            | "object_assignment_pattern"
            | "parenthesized_expression"
            | "non_null_expression"
            | "as_expression"
            | "satisfies_expression"
    )
}

/// What `node` does with the names in `child`; `None` leaves them to the pattern around `node`.
fn binding(node: TsNode, child: TsNode, field: Option<&str>) -> Option<NameUse> {
    Some(match (node.kind(), field) {
        ("variable_declarator", Some("name"))
        | ("function_declaration" | "generator_function_declaration", Some("name"))
        | ("class_declaration" | "abstract_class_declaration", Some("name"))
        | ("required_parameter" | "optional_parameter", Some("pattern"))
        | ("arrow_function" | "catch_clause", Some("parameter"))
        | ("formal_parameters", _) => NameUse::Declared,
        ("for_in_statement", Some("left")) if node.child_by_field_name("kind").is_some() => {
            NameUse::Declared
        }
        ("assignment_expression" | "augmented_assignment_expression", Some("left"))
        | ("for_in_statement", Some("left"))
        | ("update_expression", Some("argument")) => NameUse::Assigned,
        ("object_pattern" | "array_pattern" | "rest_pattern", _)
        | ("pair_pattern", Some("value"))
        | ("assignment_pattern" | "object_assignment_pattern", Some("left"))
        | ("parenthesized_expression" | "non_null_expression", _) => return None,
        ("as_expression" | "satisfies_expression", _) if child.kind() == "identifier" => {
            return None
        }
        _ => NameUse::Other,
    })
}

/// Where a declared name is visible. `path` holds the nodes around it. `let` and `const` hold in
/// their whole block, `var` and parameters in the whole function.
fn declared_scope(path: &[TsNode], _: TsNode) -> Option<Scope> {
    let (index, declaration) = path.iter().enumerate().rev().find(|(_, node)| {
        !matches!(
            node.kind(),
            "variable_declarator"
                | "object_pattern"
                | "array_pattern"
                | "rest_pattern"
                | "pair_pattern"
                | "assignment_pattern"
                | "object_assignment_pattern"
        )
    })?;
    match declaration.kind() {
        "lexical_declaration" => {
            let around = path[..index].iter().rev();
            let mut blocks =
                around.filter(|it| !matches!(it.kind(), "switch_case" | "switch_default"));
            Some(blocks.next()?.byte_range())
        }
        "for_in_statement" => {
            let kind = declaration.child_by_field_name("kind")?;
            (kind.kind() != "var").then(|| declaration.byte_range())
        }
        "catch_clause" => Some(declaration.byte_range()),
        _ => None,
    }
}
