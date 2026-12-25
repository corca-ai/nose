//! JavaScript and TypeScript: a function or an import at the top of the file. Types are compared
//! as they are written, like those of parameters.
use super::*;

const FUNCTIONS: [&str; 6] = [
    "function_declaration",
    "function_expression",
    "arrow_function",
    "method_definition",
    "generator_function_declaration",
    "generator_function",
];

pub(super) fn scan(scan: &mut Scan) {
    let tree = scan.tree;
    scan.scopes[0].beyond = Beyond::Nowhere;
    let kinds = [
        "import_statement",
        "function_declaration",
        "generator_function_declaration",
        "class_declaration",
        "abstract_class_declaration",
        "enum_declaration",
        "internal_module",
        "variable_declarator",
        "assignment_expression",
        "augmented_assignment_expression",
        "update_expression",
    ];
    for at in tree.of_kinds(kinds) {
        let node = tree.nodes[at];
        let name = node.child_by_field_name("name");
        let mut around = tree.parents(node);
        let is_change = name.is_none() && node.kind() != "import_statement";
        // An assignment in a function may be one to a variable of the file.
        if !is_change && around.any(|it| FUNCTIONS.contains(&it.kind())) {
            continue;
        }
        match node.kind() {
            "import_statement" => import(scan, node),
            "function_declaration" => {
                let around = node.parent().map_or("", |it| it.kind());
                let kind = match matches!(around, "program" | "export_statement") {
                    true => DefinitionKind::Function(node.start_byte() as u32),
                    false => DefinitionKind::Unknown,
                };
                name.into_iter().for_each(|name| scan.define(0, name, kind));
            }
            "variable_declarator" => {
                let is_constant = node
                    .parent()
                    .and_then(|it| it.child(0))
                    .is_some_and(|word| word.kind() == "const");
                let value = node.child_by_field_name("value");
                let value = value.filter(|it| {
                    is_constant && matches!(it.kind(), "arrow_function" | "function_expression")
                });
                match (name, value) {
                    (Some(name), Some(value)) if name.kind() == "identifier" => {
                        let start = value.start_byte() as u32;
                        scan.define(0, name, DefinitionKind::Function(start));
                    }
                    (Some(name), _) => forget(scan, name),
                    _ => {}
                }
            }
            "assignment_expression" | "augmented_assignment_expression" => {
                let left = node.child_by_field_name("left");
                left.into_iter().for_each(|left| forget(scan, left));
            }
            "update_expression" => {
                let of = node.child_by_field_name("argument");
                of.into_iter().for_each(|of| forget(scan, of));
            }
            _ => name.into_iter().for_each(|name| forget(scan, name)),
        }
    }
}

/// Mark every name in the pattern `node` as one that the file gives some value.
fn forget(scan: &mut Scan, node: TsNode) {
    match node.kind() {
        "identifier" | "type_identifier" | "shorthand_property_identifier_pattern" => {
            scan.define(0, node, DefinitionKind::Unknown);
        }
        "member_expression" | "subscript_expression" => {}
        _ => {
            for part in Lowering::named_children(node) {
                forget(scan, part);
            }
        }
    }
}

/// The place that a relative import starts from is part of the unread source.
fn import(scan: &mut Scan, node: TsNode) {
    let Some(source) = node.child_by_field_name("source") else {
        return;
    };
    let source = stable_symbol_hash(scan.text(source).trim_matches(['"', '\'']));
    let Some(clause) = child_of_kind(node, &["import_clause"]) else {
        return;
    };
    for part in Lowering::named_children(clause) {
        match part.kind() {
            "identifier" => {
                let whole = unread_hash(source, stable_symbol_hash("default"));
                scan.define(0, part, DefinitionKind::Import(whole));
            }
            "namespace_import" => {
                if let Some(name) = child_of_kind(part, &["identifier"]) {
                    scan.define(0, name, DefinitionKind::Import(source));
                }
            }
            _ => {
                for part in Lowering::named_children(part) {
                    let Some(name) = part.child_by_field_name("name") else {
                        continue;
                    };
                    let alias = part.child_by_field_name("alias").unwrap_or(name);
                    let whole = unread_hash(source, scan.hash(name));
                    scan.define(0, alias, DefinitionKind::Import(whole));
                }
            }
        }
    }
}
