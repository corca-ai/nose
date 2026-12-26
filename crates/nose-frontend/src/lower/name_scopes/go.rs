//! Go: a name that is not imported belongs to the package, which is one directory.
use super::*;

pub(super) fn scan(scan: &mut Scan) {
    let tree = scan.tree;
    let mut package = 0;
    for at in tree.of_kinds(["package_clause", "import_spec"]) {
        let node = tree.nodes[at];
        if node.kind() == "package_clause" {
            package = unread_hash(package, scan.hash(node));
            continue;
        }
        let Some(path) = node.child_by_field_name("path") else {
            continue;
        };
        let path = scan.text(path).trim_matches(['"', '`']);
        let meaning = stable_symbol_hash(path);
        let last = path.rsplit('/').next().unwrap_or("");
        let is_version = |name: &str| {
            name.strip_prefix('v')
                .is_some_and(|it| it.bytes().all(|c| c.is_ascii_digit()))
        };
        let name = match node.child_by_field_name("name") {
            Some(name) => scan.text(name),
            // A package can have another name than its directory, and then no name shows it.
            None if is_version(last) || !scan.has_text(&format!("{last}.")) => ".",
            None => last,
        };
        match name {
            // The name may be any.
            "." => package = unread_hash(package, meaning),
            "_" => {}
            name => {
                scan.scopes[0].define(stable_symbol_hash(name), DefinitionKind::Import(meaning))
            }
        }
    }
    scan.scopes[0].beyond = Beyond::Directory(package);
    if has_twins(scan) {
        define_own_names(scan);
    }
}

/// Whether another file of the directory may define the same names: a program of its own, or a
/// file for some systems only.
fn has_twins(scan: &Scan) -> bool {
    const SYSTEMS: [&str; 24] = [
        "aix",
        "android",
        "darwin",
        "dragonfly",
        "freebsd",
        "illumos",
        "ios",
        "js",
        "linux",
        "netbsd",
        "openbsd",
        "plan9",
        "solaris",
        "wasip1",
        "windows",
        "386",
        "amd64",
        "arm",
        "arm64",
        "loong64",
        "ppc64le",
        "riscv64",
        "s390x",
        "wasm",
    ];
    let file = scan.path.rsplit('/').next().unwrap_or("");
    let file = file.trim_end_matches(".go").trim_end_matches("_test");
    let is_for_system = file
        .rsplit_once('_')
        .is_some_and(|it| SYSTEMS.contains(&it.1));
    let mut comments = scan.tree.of_kinds(["comment"]);
    let has_condition =
        |text: &str| text.starts_with("//go:build") || text.starts_with("// +build");
    is_for_system
        || comments.any(|at| has_condition(scan.text(scan.tree.nodes[at])))
        || scan.tree.of_kinds(["function_declaration"]).any(|at| {
            let name = scan.tree.nodes[at].child_by_field_name("name");
            name.is_some_and(|name| scan.text(name) == "main")
        })
}

fn define_own_names(scan: &mut Scan) {
    let tree = scan.tree;
    let file = stable_symbol_hash(scan.path);
    for at in tree.of_kinds([
        "function_declaration",
        "var_spec",
        "const_spec",
        "type_spec",
        "type_alias",
    ]) {
        let node = tree.nodes[at];
        let mut around = tree.parents(node);
        if around.any(|it| matches!(it.kind(), "block" | "func_literal")) {
            continue;
        }
        let mut cursor = node.walk();
        let names: Vec<_> = node.children_by_field_name("name", &mut cursor).collect();
        for name in names {
            let own = unread_hash(file, scan.hash(name));
            let kind = match node.kind() {
                "function_declaration" => DefinitionKind::Function(node.start_byte() as u32),
                "var_spec" => DefinitionKind::Field(own),
                _ => DefinitionKind::Constant(own),
            };
            scan.define(0, name, kind);
        }
    }
}
