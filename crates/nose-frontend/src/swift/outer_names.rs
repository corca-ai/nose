use super::*;
use crate::lower::{NameUse, Scope};

/// Whether `child` of `node` is a plain name that is assigned or declared there. What a function
/// assigns but does not declare is a property or a global.
pub(super) fn name_use(source: &[u8], node: TsNode, child: TsNode, field: Option<&str>) -> NameUse {
    // A store to `_` goes nowhere.
    if child.kind() != "simple_identifier" || child.utf8_text(source) == Ok("_") {
        return NameUse::Other;
    }
    match node.kind() {
        "directly_assignable_expression" => NameUse::Assigned,
        // `a &+= b` has the same node kind as `a &+ b` and every custom operator.
        "infix_expression" if field == Some("lhs") && is_compound_assignment(source, node) => {
            NameUse::Assigned
        }
        "pattern" if field.is_none() && names_case_or_label(node, child) => NameUse::Other,
        "pattern"
        | "parameter"
        | "lambda_parameter"
        | "capture_list_item"
        | "function_declaration"
        | "computed_setter" => NameUse::Declared,
        // `if let x = …`, `guard var x = …` and the like.
        _ if field == Some("bound_identifier") => NameUse::Declared,
        _ => NameUse::Other,
    }
}

/// The `name` and `label` of the pattern `.name(label: x)`.
fn names_case_or_label(pattern: TsNode, name: TsNode) -> bool {
    let mut cursor = pattern.walk();
    let mut before = "";
    let mut children = pattern.children(&mut cursor);
    while let Some(child) = children.next() {
        if child.id() == name.id() {
            return before == "." || children.next().is_some_and(|next| next.kind() == ":");
        }
        before = child.kind();
    }
    false
}

fn is_compound_assignment(source: &[u8], infix: TsNode) -> bool {
    infix
        .child_by_field_name("op")
        .and_then(|op| op.utf8_text(source).ok())
        .is_some_and(|op| swift_compound_assignment_base(op.trim()).is_some())
}

/// Where a declared name is visible. `path` holds the nodes around it.
pub(super) fn declared_scope(path: &[TsNode], name: TsNode) -> Option<Scope> {
    let (index, node) = path.iter().enumerate().rev().find(|(_, node)| {
        !matches!(
            node.kind(),
            "pattern" | "value_binding_pattern" | "switch_pattern"
        )
    })?;
    let around = path[..index].last();
    match node.kind() {
        // `let a = 1, b = a`: a name is visible after its own value.
        "property_declaration" => Some(clause_end(*node, name)..around?.end_byte()),
        "guard_statement" => Some(clause_end(*node, name)..around?.end_byte()),
        "if_statement" => {
            let children = Lowering::named_children(*node);
            let then = children.iter().find(|child| {
                child.kind() == "statements" && child.start_byte() > name.start_byte()
            });
            let start = clause_end(*node, name);
            Some(start..then.map_or(start, |then| then.end_byte()))
        }
        "while_statement" => Some(clause_end(*node, name)..node.end_byte()),
        "for_statement" => {
            let collection = node.child_by_field_name("collection")?;
            Some(collection.end_byte()..node.end_byte())
        }
        "switch_entry" | "catch_block" => Some(node.byte_range()),
        _ => None,
    }
}

/// The end of the comma-separated part of `node` that holds `name`.
fn clause_end(node: TsNode, name: TsNode) -> usize {
    let mut cursor = node.walk();
    let end = node
        .children(&mut cursor)
        .find(|child| {
            child.start_byte() > name.start_byte() && matches!(child.kind(), "," | "{" | "else")
        })
        .map(|child| child.start_byte());
    end.unwrap_or(node.end_byte())
}
