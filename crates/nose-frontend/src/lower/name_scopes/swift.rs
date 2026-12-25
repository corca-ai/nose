//! Swift: a member is a property or a function of the type or of one of its extensions, as far as
//! they are in the file. Other files can extend a type too, so nothing is said about the rest.
use super::*;

pub(super) fn scan(scan: &mut Scan) {
    let tree = scan.tree;
    scan.scopes[0].beyond = Beyond::Nowhere;
    let kinds = [
        "class_declaration",
        "protocol_declaration",
        "property_declaration",
        "protocol_property_declaration",
        "function_declaration",
        "init_declaration",
        "protocol_function_declaration",
        "typealias_declaration",
        "enum_entry",
    ];
    let mut properties = Vec::new();
    for at in tree.of_kinds(kinds) {
        let node = tree.nodes[at];
        let around = scan.scope_around(node);
        let Some(name) = node.child_by_field_name("name") else {
            continue;
        };
        let is_local = node.parent().is_some_and(|it| {
            it.kind() != "source_file" && !it.kind().ends_with("_body")
                || matches!(it.kind(), "function_body")
        });
        match node.kind() {
            "class_declaration" | "protocol_declaration" => {
                let text = scan.text(name);
                let text = stable_symbol_hash(text.split('<').next().unwrap_or("").trim());
                let is_extension = node
                    .child_by_field_name("declaration_kind")
                    .is_some_and(|kind| scan.text(kind) == "extension");
                if !is_extension {
                    scan.types.insert((around, text), scan.hash(node));
                }
                scan.scopes[around].define(text, DefinitionKind::Unknown);
                if let Some(body) = node.child_by_field_name("body") {
                    let scope = scan.open(body, around);
                    let mut terms = 0;
                    for part in Lowering::named_children(node) {
                        if matches!(part.kind(), "type_parameters" | "type_constraints") {
                            terms = unread_hash(terms, scan.hash(part));
                        }
                    }
                    scan.scopes[scope].terms = terms;
                    scan.scopes[scope].beyond = Beyond::Unknown;
                    scan.scopes[scope].owner = match is_local {
                        true => at as u64,
                        false => text,
                    };
                }
            }
            "property_declaration" | "protocol_property_declaration" => {
                let bound = name.child_by_field_name("bound_identifier");
                match (is_local, around) {
                    (true, _) => {}
                    (_, 0) => scan.define(0, bound.unwrap_or(name), DefinitionKind::Unknown),
                    _ => properties.push((around, bound.unwrap_or(name), node)),
                }
            }
            "function_declaration" | "init_declaration" if !is_local => {
                let start = node.start_byte() as u32;
                scan.define(around, name, DefinitionKind::Function(start));
            }
            "protocol_function_declaration" => {
                let kind = DefinitionKind::Constant(scan.hash(node));
                scan.define(around, name, kind);
            }
            _ => scan.define(around, name, DefinitionKind::Unknown),
        }
    }
    for (around, name, node) in properties {
        let kind = property(scan, around, node);
        scan.define(around, name, kind);
    }
    share_members(scan);
}

/// A stored property is known by its type, which is written out or follows from a plain value.
fn property(scan: &Scan, around: usize, node: TsNode) -> DefinitionKind {
    let is_plain = node.child_by_field_name("computed_value").is_none()
        && child_of_kind(node, &["willset_didset_block", "attribute"]).is_none()
        && !has_modifier(scan, node, &["static", "class", "lazy"])
        && node.kind() == "property_declaration";
    if !is_plain {
        return DefinitionKind::Unknown;
    }
    let annotation = child_of_kind(node, &["type_annotation"]);
    let value = node.child_by_field_name("value");
    match (annotation, value) {
        (Some(annotation), _) => DefinitionKind::Field(scan.type_hash(around, annotation)),
        (None, Some(value)) if is_literal(value) => {
            DefinitionKind::Field(stable_symbol_hash(value.kind()))
        }
        _ => DefinitionKind::Unknown,
    }
}

/// Give each part of a type all members that the file shows.
fn share_members(scan: &mut Scan) {
    let mut members: FxHashMap<(u32, u64), Vec<Definition>> = FxHashMap::default();
    for scope in scan.scopes.iter().filter(|scope| scope.owner != 0) {
        let of_type = (scope.parent, scope.owner);
        members.entry(of_type).or_default().extend(&scope.names);
    }
    for scope in scan.scopes.iter_mut().filter(|scope| scope.owner != 0) {
        scope.names = members[&(scope.parent, scope.owner)].clone();
    }
}
