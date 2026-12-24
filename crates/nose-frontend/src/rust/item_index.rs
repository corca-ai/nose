//! Facts about the items of a file that lowering needs at every function or `self.field`.
//! tree-sitter finds parents and siblings by scanning, so each fact is collected once per file.

use super::*;
use memchr::memmem;
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::OnceCell;

#[derive(Default)]
pub(crate) struct ItemIndex {
    test_functions: OnceCell<FxHashSet<usize>>,
    tokio: OnceCell<bool>,
    unsafe_code: OnceCell<bool>,
    /// Field types by scope, struct name and field name, as byte ranges. A field that several
    /// structs of that name declare has none.
    struct_fields: OnceCell<FxHashMap<usize, FxHashMap<String, FieldTypes>>>,
}

type FieldTypes = FxHashMap<String, Option<(usize, usize)>>;

/// Whether `function` is a test or stands in a test-only item.
/// Only unconditional test attributes establish test-only context here. They are read from CST
/// items, never from strings or comments inside a body.
pub(super) fn in_test_context(lo: &Lowering, function: TsNode) -> bool {
    lo.rust_items
        .test_functions
        .get_or_init(|| {
            if memmem::find(lo.src, b"test").is_some() {
                collect_test_functions(lo, root_of(function))
            } else {
                FxHashSet::default()
            }
        })
        .contains(&function.id())
}

/// The type of `field_name` in the one struct called `struct_name` directly in `scope`.
pub(super) fn struct_field_type<'tree>(
    lo: &Lowering,
    scope: TsNode<'tree>,
    struct_name: &str,
    field_name: &str,
) -> Option<TsNode<'tree>> {
    let structs = lo
        .rust_items
        .struct_fields
        .get_or_init(|| collect_struct_fields(lo, root_of(scope)));
    let (start, end) = (*structs
        .get(&scope.id())?
        .get(struct_name)?
        .get(field_name)?)?;
    scope.named_descendant_for_byte_range(start, end)
}

/// Whether the file can name a `tokio` type at all.
pub(super) fn mentions_tokio(lo: &Lowering) -> bool {
    *lo.rust_items
        .tokio
        .get_or_init(|| memmem::find(lo.src, b"tokio").is_some())
}

/// Whether the file can contain unsafe code.
pub(super) fn mentions_unsafe(lo: &Lowering) -> bool {
    *lo.rust_items
        .unsafe_code
        .get_or_init(|| memmem::find(lo.src, b"unsafe").is_some())
}

fn root_of(mut node: TsNode) -> TsNode {
    while let Some(parent) = node.parent() {
        node = parent;
    }
    node
}

fn collect_test_functions(lo: &Lowering, root: TsNode) -> FxHashSet<usize> {
    let mut functions = FxHashSet::default();
    let mut pending = vec![(root, false)];
    while let Some((node, inherited)) = pending.pop() {
        if inherited && node.kind() == "function_item" {
            functions.insert(node.id());
        }
        let mut cursor = node.walk();
        let children: Vec<TsNode> = node.named_children(&mut cursor).collect();
        let in_test = inherited
            || matches!(node.kind(), "source_file" | "declaration_list")
                && children.iter().any(|child| {
                    child.kind() == "inner_attribute_item" && is_test_attribute(lo.text(*child))
                });
        let mut attributed = false;
        for child in children {
            pending.push((child, in_test || attributed));
            match child.kind() {
                "attribute_item" => attributed |= is_test_attribute(lo.text(child)),
                "line_comment" | "block_comment" => {}
                _ => attributed = false,
            }
        }
    }
    functions
}

fn is_test_attribute(text: &str) -> bool {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    matches!(
        compact.as_str(),
        "#[test]" | "#[cfg(test)]" | "#![cfg(test)]"
    )
}

fn collect_struct_fields(
    lo: &Lowering,
    root: TsNode,
) -> FxHashMap<usize, FxHashMap<String, FieldTypes>> {
    let mut scopes: FxHashMap<usize, FxHashMap<String, FieldTypes>> = FxHashMap::default();
    let mut pending = vec![root];
    while let Some(scope) = pending.pop() {
        for item in Lowering::named_children(scope) {
            pending.push(item);
            if item.kind() != "struct_item" {
                continue;
            }
            let Some(name) = item.child_by_field_name("name") else {
                continue;
            };
            let known = scopes
                .entry(scope.id())
                .or_default()
                .entry(lo.text(name).to_string())
                .or_default();
            for (field, range) in declared_fields(lo, item) {
                if range.is_some() {
                    known
                        .entry(field)
                        .and_modify(|known| *known = None)
                        .or_insert(range);
                }
            }
        }
    }
    scopes
}

/// The fields of one struct. A field that it declares twice has no type.
fn declared_fields(lo: &Lowering, struct_item: TsNode) -> FieldTypes {
    let mut fields = FieldTypes::default();
    let Some(body) = struct_item.child_by_field_name("body") else {
        return fields;
    };
    for field in Lowering::named_children(body) {
        let Some(name) = field
            .child_by_field_name("name")
            .filter(|_| field.kind() == "field_declaration")
        else {
            continue;
        };
        let range = field
            .child_by_field_name("type")
            .map(|ty| (ty.start_byte(), ty.end_byte()));
        fields
            .entry(lo.text(name).to_string())
            .and_modify(|known| *known = None)
            .or_insert(range);
    }
    fields
}
