//! Python: a function or an import at the top of the file, unless something defines it again.
//! Classes have no scope for the names in their methods.
use super::*;

pub(super) fn scan(scan: &mut Scan) {
    let tree = scan.tree;
    scan.scopes[0].beyond = Beyond::Nowhere;
    if tree.of_kind("wildcard_import").next().is_some() {
        scan.scopes[0].beyond = Beyond::Unknown;
        return;
    }
    let kinds = [
        "import_statement",
        "import_from_statement",
        "function_definition",
        "class_definition",
        "assignment",
        "augmented_assignment",
        "named_expression",
        "for_statement",
        "as_pattern_target",
        "global_statement",
        "delete_statement",
    ];
    for at in tree.of_kinds(kinds) {
        let node = tree.nodes[at];
        let is_global = node.kind() == "global_statement";
        if !is_global
            && is_in(
                tree,
                node,
                &["function_definition", "class_definition", "lambda"],
            )
        {
            continue;
        }
        match node.kind() {
            "import_statement" | "import_from_statement" => import(scan, node),
            "function_definition" => {
                // A decorator, a condition or a second definition says more than the body.
                let is_plain = node.parent().is_some_and(|it| it.kind() == "module");
                let kind = match is_plain {
                    true => DefinitionKind::Function(node.start_byte() as u32),
                    false => DefinitionKind::Unknown,
                };
                if let Some(name) = node.child_by_field_name("name") {
                    scan.define(0, name, kind);
                }
            }
            "class_definition" => {
                if let Some(name) = node.child_by_field_name("name") {
                    scan.define(0, name, DefinitionKind::Unknown);
                }
            }
            "assignment" | "augmented_assignment" | "for_statement" => {
                let left = node.child_by_field_name("left");
                left.into_iter().for_each(|left| forget(scan, left));
            }
            "named_expression" => {
                let name = node.child_by_field_name("name");
                name.into_iter().for_each(|name| forget(scan, name));
            }
            _ => forget(scan, node),
        }
    }
}

fn is_in(tree: &FlatTree, node: TsNode, kinds: &[&str]) -> bool {
    tree.parents(node).any(|it| kinds.contains(&it.kind()))
}

/// Mark every name in `node` as one that the file gives some value.
fn forget(scan: &mut Scan, node: TsNode) {
    if node.kind() == "identifier" {
        scan.define(0, node, DefinitionKind::Unknown);
        return;
    }
    // `a.b = 1` and `a[b] = 1` leave `a` what it is.
    if matches!(node.kind(), "attribute" | "subscript") {
        return;
    }
    for part in Lowering::named_children(node) {
        forget(scan, part);
    }
}

/// The place that a relative import starts from is part of the unread source.
fn import(scan: &mut Scan, node: TsNode) {
    let module = node.child_by_field_name("module_name");
    let module = module.map_or(0, |module| scan.hash(module));
    let mut cursor = node.walk();
    for part in node.children_by_field_name("name", &mut cursor) {
        let path = part.child_by_field_name("name").unwrap_or(part);
        let meaning = DefinitionKind::Import(unread_hash(module, scan.hash(path)));
        let name = match part.child_by_field_name("alias") {
            Some(alias) => scan.text(alias),
            None => scan.text(part).split('.').next().unwrap_or(""),
        };
        // `import a.b` and `import a.c` both give `a`, with what other files have loaded.
        scan.scopes[0].define(stable_symbol_hash(name), meaning);
    }
}
