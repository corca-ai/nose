//! Java: a type is known by its package, and a member by its type or its own declaration.
use super::*;

const TYPES: [&str; 5] = [
    "class_declaration",
    "interface_declaration",
    "enum_declaration",
    "record_declaration",
    "annotation_type_declaration",
];

pub(super) fn scan(scan: &mut Scan) {
    let tree = scan.tree;
    let mut package = None;
    let (mut every, mut every_member) = (Vec::new(), Vec::new());
    for at in tree.of_kinds(["package_declaration", "import_declaration"]) {
        let node = tree.nodes[at];
        let Some(path) = child_of_kind(node, &["scoped_identifier", "identifier"]) else {
            continue;
        };
        let path: String = scan.text(path).split_whitespace().collect();
        if node.kind() == "package_declaration" {
            package = Some(stable_symbol_hash(&path));
            continue;
        }
        let is_static = child_of_kind(node, &["static"]).is_some();
        let meaning = unread_hash(u64::from(is_static), stable_symbol_hash(&path));
        if child_of_kind(node, &["asterisk"]).is_some() {
            if is_static {
                every_member.push(meaning);
            }
            every.push(meaning);
            continue;
        }
        let name = stable_symbol_hash(path.rsplit('.').next().unwrap_or(""));
        let kind = match (is_static, path.rsplit_once('.')) {
            (true, _) => DefinitionKind::Import(meaning),
            (false, Some((package, _))) => {
                DefinitionKind::Type(unread_hash(stable_symbol_hash(package), name))
            }
            (false, None) => DefinitionKind::Unknown,
        };
        scan.types.insert((0, name), meaning);
        scan.scopes[0].define(name, kind);
    }
    every.sort_unstable();
    every_member.sort_unstable();
    scan.scopes[0].terms = every_member.into_iter().fold(1, unread_hash);
    // Without a package, nothing tells the types of two directories apart.
    scan.scopes[0].beyond = package.map_or(Beyond::Unknown, |package| {
        Beyond::From(every.into_iter().fold(package, unread_hash))
    });
    let (mut parents, mut records) = (Vec::new(), Vec::new());
    let mut fields = Vec::new();
    let of_types = [
        TYPES[0],
        TYPES[1],
        TYPES[2],
        TYPES[3],
        TYPES[4],
        "object_creation_expression",
        "enum_constant",
        "field_declaration",
        "constant_declaration",
        "method_declaration",
    ];
    for at in tree.of_kinds(of_types) {
        let node = tree.nodes[at];
        match node.kind() {
            "field_declaration" | "constant_declaration" => fields.push(node),
            "method_declaration" => define_method(scan, node),
            _ => define_type(scan, node, package, &mut parents, &mut records),
        }
    }
    for node in fields {
        define_fields(scan, node);
    }
    for (scope, name, of_type) in records {
        let of_type = field_type(scan, scope, of_type);
        scan.define(scope, name, DefinitionKind::Field(of_type));
    }
    for (scope, types) in parents {
        scan.scopes[scope].beyond = inherited(scan, scope, &types);
    }
}

fn define_type<'t>(
    scan: &mut Scan<'_, 't>,
    node: TsNode<'t>,
    package: Option<u64>,
    parents: &mut Vec<(usize, Vec<TsNode<'t>>)>,
    records: &mut Vec<(usize, TsNode<'t>, TsNode<'t>)>,
) {
    let around = scan.scope_around(node);
    let name = node.child_by_field_name("name");
    let mut identity = 0;
    if let Some(name) = name {
        // A type in a method is known there alone.
        let is_member = node.parent().is_some_and(|it| {
            it.kind() == "program"
                || it.kind().ends_with("_body")
                || it.kind().contains("enum_body")
        });
        let outer = match around {
            0 => package.unwrap_or(0),
            around => scan.scopes[around].identity,
        };
        let name = scan.name(name);
        if is_member && outer != 0 {
            identity = unread_hash(outer, name);
        }
        let kind = match (identity, node.kind()) {
            (0, _) => DefinitionKind::Unknown,
            (_, "enum_constant") => DefinitionKind::Constant(identity),
            _ => DefinitionKind::Type(identity),
        };
        if identity != 0 {
            scan.types.insert((around, name), identity);
        }
        scan.scopes[around].define(name, kind);
    }
    let body = node.child_by_field_name("body");
    let Some(body) = body.or_else(|| child_of_kind(node, &["class_body"])) else {
        return;
    };
    let scope = scan.open(body, around);
    scan.scopes[scope].identity = identity;
    scan.scopes[scope].owner = name.map_or(0, |name| scan.name(name));
    if let Some(terms) = node.child_by_field_name("type_parameters") {
        scan.scopes[scope].terms = scan.hash(terms);
        for term in Lowering::named_children(terms) {
            let name = child_of_kind(term, &["type_identifier", "identifier"]);
            let name = name.map_or(0, |name| scan.name(name));
            scan.types.insert((scope, name), scan.hash(term));
        }
    }
    let mut types = Vec::new();
    match node.kind() {
        "object_creation_expression" => types.extend(node.child_by_field_name("type")),
        "enum_constant" => scan.scopes[scope].beyond = Beyond::Unknown,
        _ => {
            for part in Lowering::named_children(node) {
                match part.kind() {
                    "superclass" => types.extend(Lowering::named_children(part)),
                    "super_interfaces" | "extends_interfaces" => {
                        types.extend(
                            child_of_kind(part, &["type_list"])
                                .map(Lowering::named_children)
                                .into_iter()
                                .flatten(),
                        );
                    }
                    _ => {}
                }
            }
        }
    }
    if let Some(fields) = node.child_by_field_name("parameters") {
        for field in Lowering::named_children(fields) {
            let parts = (
                field.child_by_field_name("name"),
                field.child_by_field_name("type"),
            );
            if let (Some(name), Some(of_type)) = parts {
                records.push((scope, name, of_type));
            }
        }
    }
    if !types.is_empty() || node.kind() == "enum_declaration" {
        parents.push((scope, types));
    }
}

/// What a type gets from its parents. Each is known by its import, its own file or the package.
fn inherited(scan: &Scan, scope: usize, types: &[TsNode]) -> Beyond {
    let mut hash = 0;
    for &node in types {
        let text = scan.text(node);
        let first = text.split(['<', '.', ' ']).next().unwrap_or("").trim();
        let Some(meaning) = type_named(scan, scope, first) else {
            return Beyond::Unknown;
        };
        hash = unread_hash(unread_hash(hash, meaning), hash_words(text));
    }
    Beyond::From(hash)
}

fn type_named(scan: &Scan, scope: usize, name: &str) -> Option<u64> {
    let hash = stable_symbol_hash(name);
    let mut at = scan.scopes[scope].parent as usize;
    loop {
        // The names are not sorted yet.
        let mut found = scan.scopes[at].names.iter().filter(|it| it.name == hash);
        match found.next().map(|it| it.kind) {
            Some(DefinitionKind::Type(meaning)) => return Some(meaning),
            Some(DefinitionKind::Unknown) => return None,
            _ if at == 0 => break,
            _ => at = scan.scopes[at].parent as usize,
        }
    }
    if nose_il::is_language_name(Lang::Java, name) {
        return Some(hash);
    }
    match scan.scopes[0].beyond {
        Beyond::From(package) => Some(unread_hash(package, hash)),
        _ => None,
    }
}

/// A hash of the type of a field. A name that the file does not explain is one of the package.
fn field_type(scan: &Scan, scope: usize, node: TsNode) -> u64 {
    let words = scan
        .text(node)
        .split(|c: char| !c.is_alphanumeric() && c != '_');
    let is_of_package = |word: &str| {
        word.starts_with(|c: char| c.is_uppercase())
            && !nose_il::is_language_name(Lang::Java, word)
            && scan.type_named(scope, stable_symbol_hash(word)) == 0
    };
    let package = match scan.scopes[0].beyond {
        Beyond::From(package) if words.into_iter().any(is_of_package) => package,
        _ => 0,
    };
    unread_hash(package, scan.type_hash(scope, node))
}

fn define_fields(scan: &mut Scan, node: TsNode) {
    let around = scan.scope_around(node);
    let Some(of_type) = node.child_by_field_name("type") else {
        return;
    };
    let of_type = field_type(scan, around, of_type);
    let is_interface = node.kind() == "constant_declaration"
        || node
            .parent()
            .is_some_and(|it| it.kind() == "interface_body");
    let is_static = is_interface || has_modifier(scan, node, &["static"]);
    let is_final = is_interface || has_modifier(scan, node, &["final"]);
    let identity = scan.scopes[around].identity;
    for part in Lowering::named_children(node) {
        let Some(name) = part.child_by_field_name("name") else {
            continue;
        };
        let name = scan.name(name);
        // `int a[]`
        let dimensions = part.child_by_field_name("dimensions");
        let of_type = dimensions.map_or(of_type, |it| unread_hash(of_type, scan.hash(it)));
        let kind = match (is_static, identity) {
            (false, _) => DefinitionKind::Field(of_type),
            (true, 0) => DefinitionKind::Unknown,
            (true, _) if is_final => {
                DefinitionKind::Member(node.start_byte() as u32, node.end_byte() as u32)
            }
            (true, _) => DefinitionKind::Field(unread_hash(identity, name)),
        };
        scan.scopes[around].define(name, kind);
    }
}

fn define_method(scan: &mut Scan, node: TsNode) {
    let around = scan.scope_around(node);
    let Some(name) = node.child_by_field_name("name") else {
        return;
    };
    let kind = match node.child_by_field_name("body") {
        Some(_) => DefinitionKind::Function(node.start_byte() as u32),
        // Its code is in another language.
        None if has_modifier(scan, node, &["native"]) => DefinitionKind::Unknown,
        None => DefinitionKind::Constant(scan.hash(node)),
    };
    scan.define(around, name, kind);
}
