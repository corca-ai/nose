//! Ruby: the constants of each class and module, what it is called in full, and its parents.
use super::*;

pub(super) fn scan(scan: &mut Scan) {
    let tree = scan.tree;
    let is_program = tree.node(0).kind() == "program";
    for at in tree.of_kinds([
        "class",
        "module",
        "method",
        "assignment",
        "operator_assignment",
        "call",
    ]) {
        let node = tree.node(at);
        match node.kind() {
            "class" | "module" => open(scan, node, scan.scope_around(node)),
            "method" => {
                // A method of the file is one of every object in the program.
                let is_of_file = is_program && tree.items[at].parent == 0;
                let name = node.child_by_field_name("name").filter(|_| is_of_file);
                let kind = DefinitionKind::Function(node.start_byte() as u32);
                name.into_iter().for_each(|name| scan.define(0, name, kind));
            }
            "assignment" | "operator_assignment" => {
                if let Some(left) = node.child_by_field_name("left") {
                    let value = node.child_by_field_name("right");
                    let is_first = node.kind() == "assignment";
                    let value = value.filter(|&value| is_first && is_fixed(scan, value));
                    define_constants(scan, scan.scope_around(node), left, value);
                }
            }
            _ if node.child_by_field_name("receiver").is_none() => {
                let method = node.child_by_field_name("method");
                let method = method.map_or("", |method| scan.text(method));
                call(scan, node, method);
            }
            _ => {}
        }
    }
}

fn open(scan: &mut Scan, node: TsNode, around: usize) {
    let Some(name) = node.child_by_field_name("name") else {
        return;
    };
    let identity = unread_hash(scan.scopes[around].identity, scan.hash(name));
    scan.define(around, name, DefinitionKind::Type(identity));
    let Some(body) = node.child_by_field_name("body") else {
        return;
    };
    let scope = scan.open(body, around);
    let parent = node.child_by_field_name("superclass");
    let parent = parent.map_or(1, |parent| scan.hash(parent));
    scan.scopes[scope].identity = identity;
    scan.scopes[scope].owner = scan.name(name);
    scan.scopes[scope].beyond = Beyond::From(parent);
}

/// `include A` gives a class the constants of `A`, and `using A` changes any method.
fn call(scan: &mut Scan, node: TsNode, method: &str) {
    match method {
        "include" | "prepend" => {
            let around = scan.scope_around(node);
            let modules = node.child_by_field_name("arguments");
            let modules = modules.map_or(0, |modules| scan.hash(modules));
            if let Beyond::From(before) = scan.scopes[around].beyond {
                scan.scopes[around].beyond = Beyond::From(unread_hash(before, modules));
            }
        }
        "using" => scan.scopes[0].beyond = Beyond::Unknown,
        _ => {}
    }
}

fn define_constants(scan: &mut Scan, scope: usize, left: TsNode, value: Option<TsNode>) {
    match left.kind() {
        "constant" => {
            let kind = value.map_or(DefinitionKind::Unknown, |value| {
                DefinitionKind::Constant(scan.hash(value))
            });
            scan.define(scope, left, kind);
        }
        "left_assignment_list" => {
            for part in Lowering::named_children(left) {
                define_constants(scan, scope, part, None);
            }
        }
        _ => {}
    }
}

/// Whether nobody can change the value: `1`, `:a` or `'a'.freeze`.
fn is_fixed(scan: &Scan, value: TsNode) -> bool {
    match value.kind() {
        "integer" | "float" | "simple_symbol" | "true" | "false" | "nil" => true,
        "call" => {
            let receiver = value.child_by_field_name("receiver");
            let method = value.child_by_field_name("method");
            method.is_some_and(|method| scan.text(method) == "freeze")
                && receiver.is_some_and(|it| {
                    it.kind() == "string" && !scan.text(it).contains("#{") || is_fixed(scan, it)
                })
        }
        _ => false,
    }
}
