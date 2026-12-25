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
}
