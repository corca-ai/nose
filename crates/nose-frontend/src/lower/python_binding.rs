//! What Python source says about how names get their values, and the IL does not.
use super::flat_tree::FlatTree;
mod decorators;
mod defaults;
use super::*;
use nose_il::{builtin_decoration, UnreadKind, UnreadSource};

/// These only say how a function gets its first argument and how it is called. Two functions that
/// carry the same of them compare by their bodies.
const DECORATORS: &[&str] = &["classmethod", "staticmethod", "property"];

pub(super) fn record_python_binding(il: &mut Il, tree: &FlatTree, src: &[u8]) {
    if il.meta.lang != Lang::Python {
        return;
    }
    let mut found = Vec::new();
    let mut decorated = Vec::new();
    for at in tree.of_kinds(["for_statement", "for_in_clause", "decorated_definition"]) {
        let node = tree.nodes[at];
        if node.kind() == "decorated_definition" {
            decorated.extend(builtin_decorators(node, src));
        } else {
            found.extend(unpacked_elements(node, src));
        }
    }
    if !decorated.is_empty() && !defines_decorator(tree, src) {
        found.append(&mut decorated);
    }
    decorators::record_scoped(tree, src, &mut found);
    defaults::record(tree, src, &mut found);
    if !found.is_empty() {
        let unread = &mut il.edit().unread;
        unread.append(&mut found);
        unread.sort_by_key(|piece| piece.start_byte);
    }
}

/// The parts that `for x, (y, *z) in xs` takes each element apart into. A loop that uses only `x`
/// has the same value as `for x, y in xs`, which fails for other elements.
fn unpacked_elements(node: TsNode, src: &[u8]) -> Option<UnreadSource> {
    let left = node.child_by_field_name("left")?;
    let mut shape = String::new();
    pattern_shape(left, &mut shape);
    if shape == "_" {
        return None;
    }
    let source = &src[node.child_by_field_name("right")?.byte_range()];
    // These always give pairs.
    let pairs = source.starts_with(b"enumerate(") || source.ends_with(b".items()");
    if shape == "(__)" && pairs {
        return None;
    }
    Some(UnreadSource {
        start_byte: node.start_byte() as u32,
        kind: UnreadKind::Binding,
        text: stable_symbol_hash(&shape),
    })
}

fn pattern_shape(pattern: TsNode, shape: &mut String) {
    let kind = pattern.kind();
    if !matches!(
        kind,
        "pattern_list" | "tuple_pattern" | "list_pattern" | "list_splat_pattern"
    ) {
        shape.push('_');
        return;
    }
    shape.push_str(if kind == "list_splat_pattern" {
        "*("
    } else {
        "("
    });
    for part in Lowering::named_children(pattern) {
        pattern_shape(part, shape);
    }
    shape.push(')');
}

/// The decorators of a function that has only known ones, at the start of the function.
fn builtin_decorators(node: TsNode, src: &[u8]) -> Option<UnreadSource> {
    let function = node.child_by_field_name("definition")?;
    let parts = Lowering::named_children(node).into_iter();
    let decorators = parts.filter(|part| part.kind() == "decorator");
    let words: Vec<&[u8]> = decorators.map(|it| &src[it.byte_range()]).collect();
    let known = |word: &&[u8]| DECORATORS.iter().any(|name| is_decorator(word, name));
    words.iter().all(known).then(|| UnreadSource {
        start_byte: function.start_byte() as u32,
        kind: UnreadKind::Binding,
        text: builtin_decoration(words.concat().as_slice()),
    })
}

fn is_decorator(text: &[u8], name: &str) -> bool {
    text.strip_prefix(b"@") == Some(name.as_bytes())
}

/// Whether the file uses one of the names for anything but a decorator or a call.
fn defines_decorator(tree: &FlatTree, src: &[u8]) -> bool {
    tree.of_kind("identifier").any(|at| {
        let item = tree.items[at];
        let name = &src[item.start_byte as usize..item.end_byte as usize];
        if !DECORATORS.iter().any(|known| known.as_bytes() == name) {
            return false;
        }
        let node = tree.nodes[at];
        let above = tree.nodes[item.parent as usize];
        let is_use = above.kind() == "decorator"
            || above.kind() == "call" && above.child_by_field_name("function") == Some(node)
            || above.kind() == "attribute" && above.child_by_field_name("attribute") == Some(node);
        !is_use
    })
}
