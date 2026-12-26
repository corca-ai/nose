//! Rust: `self.a` is a field of the `struct` or a function in one of its `impl` blocks, as far as
//! they are in the same module of the file.
use super::*;

const ITEMS: [&str; 13] = [
    "mod_item",
    "extern_crate_declaration",
    "use_declaration",
    "macro_definition",
    "struct_item",
    "union_item",
    "enum_item",
    "type_item",
    "trait_item",
    "impl_item",
    "const_item",
    "static_item",
    "function_item",
];

pub(super) fn scan(scan: &mut Scan) {
    let tree = scan.tree;
    // The members of each type by its module and name.
    let mut fields: FxHashMap<(usize, u64), Vec<(u64, TsNode)>> = FxHashMap::default();
    let mut globs = Vec::new();
    for at in tree.of_kinds(ITEMS) {
        let node = tree.nodes[at];
        let around = scan.scope_around(node);
        let name = node.child_by_field_name("name").map(|name| scan.name(name));
        // An item in a function is known there alone.
        let is_local = node
            .parent()
            .is_some_and(|it| !matches!(it.kind(), "source_file" | "declaration_list"));
        let whole = |scan: &Scan| unread_hash(scan.hash(node), attributes(scan, node));
        let kind = match node.kind() {
            "use_declaration" => {
                if let Some(argument) = node.child_by_field_name("argument") {
                    import(scan, around, argument, String::new(), &mut globs);
                }
                continue;
            }
            // `mod a;` is in another file, so `a::go` is not of a crate `a`.
            "mod_item" | "extern_crate_declaration" => {
                let name = node
                    .child_by_field_name("alias")
                    .or(node.child_by_field_name("name"));
                if let Some(name) = name {
                    scan.define(around, name, DefinitionKind::Unknown);
                }
                if let Some(body) = node.child_by_field_name("body").filter(|_| !is_local) {
                    scan.open(body, around);
                }
                continue;
            }
            "impl_item" | "trait_item" if !is_local => {
                let Some(body) = node.child_by_field_name("body") else {
                    continue;
                };
                let scope = scan.open(body, around);
                open_type(scan, node, scope);
                match node.kind() {
                    "trait_item" => DefinitionKind::Type(whole(scan)),
                    _ => continue,
                }
            }
            _ if is_local => DefinitionKind::Unknown,
            "struct_item" | "union_item" => {
                if let (Some(name), Some(body)) = (name, node.child_by_field_name("body")) {
                    let members = fields.entry((around, name)).or_default();
                    let mut place = 0;
                    let is_tuple = body.kind() == "ordered_field_declaration_list";
                    for field in Lowering::named_children(body) {
                        if is_tuple
                            && !matches!(field.kind(), "visibility_modifier" | "attribute_item")
                        {
                            members.push((stable_symbol_hash(&place.to_string()), field));
                            place += 1;
                        }
                        let parts = (
                            field.child_by_field_name("name"),
                            field.child_by_field_name("type"),
                        );
                        if let (Some(name), Some(of_type)) = parts {
                            members.push((scan.name(name), of_type));
                        }
                    }
                }
                DefinitionKind::Type(whole(scan))
            }
            "enum_item" | "type_item" => DefinitionKind::Type(whole(scan)),
            "const_item" | "static_item" => match node.child_by_field_name("value") {
                Some(value)
                    if is_literal(value)
                        && child_of_kind(node, &["mutable_specifier"]).is_none() =>
                {
                    DefinitionKind::Constant(whole(scan))
                }
                _ => DefinitionKind::Unknown,
            },
            "function_item" => DefinitionKind::Function(node.start_byte() as u32),
            _ => DefinitionKind::Unknown,
        };
        if let Some(name) = name {
            if let DefinitionKind::Type(whole) = kind {
                scan.types.insert((around, name), whole);
            }
            scan.scopes[around].define(name, kind);
        }
    }
    for (scope, glob) in globs {
        let beyond = &mut scan.scopes[scope].beyond;
        *beyond = match (*beyond, glob) {
            (Beyond::Unknown, _) | (_, None) => Beyond::Unknown,
            (Beyond::From(before), Some(path)) => Beyond::From(unread_hash(before, path)),
            (_, Some(path)) => Beyond::From(path),
        };
    }
    share_members(scan, fields);
}

/// The outer attributes of an item, such as `#[repr(C)]`.
fn attributes(scan: &Scan, node: TsNode) -> u64 {
    let mut hash = 0;
    let mut before = node.prev_named_sibling();
    while let Some(attribute) = before.filter(|it| it.kind() == "attribute_item") {
        hash = unread_hash(hash, scan.hash(attribute));
        before = attribute.prev_named_sibling();
    }
    hash
}

/// Note which type a block belongs to, and what is said about its parameters.
fn open_type(scan: &mut Scan, node: TsNode, scope: usize) {
    let of_type = match node.kind() {
        "impl_item" => node.child_by_field_name("type"),
        _ => node.child_by_field_name("name"),
    };
    let Some(of_type) = of_type else {
        return;
    };
    let text = scan.text(of_type);
    let (name, arguments) = text.split_at(text.find('<').unwrap_or(text.len()));
    let mut terms = hash_words(arguments);
    let parts = [
        node.child_by_field_name("type_parameters"),
        child_of_kind(node, &["where_clause"]),
    ];
    for part in parts.into_iter().flatten() {
        terms = unread_hash(terms, scan.hash(part));
    }
    scan.scopes[scope].owner = stable_symbol_hash(name.trim());
    scan.scopes[scope].terms = terms;
}

/// Give each block of a type all members of the type that the module shows.
fn share_members(scan: &mut Scan, fields: FxHashMap<(usize, u64), Vec<(u64, TsNode)>>) {
    let mut members: FxHashMap<(usize, u64), Vec<Definition>> = FxHashMap::default();
    for ((around, name), fields) in fields {
        let fields = fields.into_iter().map(|(name, of_type)| Definition {
            name,
            kind: DefinitionKind::Field(scan.type_hash(around, of_type)),
        });
        members.entry((around, name)).or_default().extend(fields);
    }
    for scope in scan.scopes.iter().filter(|scope| scope.owner != 0) {
        let of_type = (scope.parent as usize, scope.owner);
        members.entry(of_type).or_default().extend(&scope.names);
    }
    for scope in scan.scopes.iter_mut().filter(|scope| scope.owner != 0) {
        scope.names = members[&(scope.parent as usize, scope.owner)].clone();
    }
}

/// Note the names that `node`, a part of a `use`, brings into the scope.
fn import(
    scan: &mut Scan,
    scope: usize,
    node: TsNode,
    before: String,
    globs: &mut Vec<(usize, Option<u64>)>,
) {
    let join = |path: &str| match before.is_empty() {
        true => path.to_string(),
        false => format!("{before}::{path}"),
    };
    let text = scan.text(node);
    let (name, path) = match node.kind() {
        "use_list" => {
            for part in Lowering::named_children(node) {
                import(scan, scope, part, before.clone(), globs);
            }
            return;
        }
        "scoped_use_list" => {
            let path = node.child_by_field_name("path");
            let path = path.map_or(before.clone(), |path| join(scan.text(path)));
            if let Some(list) = node.child_by_field_name("list") {
                import(scan, scope, list, path, globs);
            }
            return;
        }
        "use_wildcard" => {
            let path = join(text.trim_end_matches('*').trim_end_matches("::"));
            // `use super::*` in a module of the file shows what is around the module.
            if path != "super" || scope == 0 {
                globs.push((scope, absolute(&path)));
            }
            return;
        }
        "use_as_clause" => {
            let part = |field| node.child_by_field_name(field).map(|it| scan.text(it));
            (
                part("alias").unwrap_or(""),
                join(part("path").unwrap_or("")),
            )
        }
        _ => (text.rsplit("::").next().unwrap_or(""), join(text)),
    };
    let name = match name {
        "self" => before.rsplit("::").next().unwrap_or("").to_string(),
        name => name.to_string(),
    };
    // The place that a path such as `crate::a` starts from is part of the unread source.
    let kind = DefinitionKind::Import(hash_words(&path));
    let name = stable_symbol_hash(&name);
    // The path of a type tells it apart, even if it starts in this crate.
    scan.types.insert((scope, name), hash_words(&path));
    scan.scopes[scope].define(name, kind);
}

/// A hash of a path that means the same in every crate.
fn absolute(path: &str) -> Option<u64> {
    let first = path.split("::").next().unwrap_or("").trim();
    let is_std = matches!(first, "std" | "core" | "alloc") || path.starts_with("::");
    is_std.then(|| hash_words(path))
}
