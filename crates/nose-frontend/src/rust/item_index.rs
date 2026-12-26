//! Facts about the items of a file that lowering needs at every function or `self.field`.
//! tree-sitter finds parents and siblings by scanning, so each fact is collected once per file.

use super::*;
use crate::lower::flat_tree::FlatTree;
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
                with_tree(lo, function, |tree| collect_test_functions(lo, tree))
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
        .get_or_init(|| with_tree(lo, scope, |tree| collect_struct_fields(lo, tree)));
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

/// Read the tree of the file that `node` stands in.
fn with_tree<T>(lo: &Lowering, mut node: TsNode, read: impl FnOnce(&FlatTree) -> T) -> T {
    if let Some(tree) = lo.tree {
        return read(tree);
    }
    while let Some(parent) = node.parent() {
        node = parent;
    }
    read(&FlatTree::new(node))
}

fn collect_test_functions(lo: &Lowering, tree: &FlatTree) -> FxHashSet<usize> {
    let mut functions = FxHashSet::default();
    let text = |at: usize| lo.text(tree.nodes[at]);
    // For each attribute the place it speaks for: what stands around it, or the item after it.
    let mut test_spans = Vec::new();
    for at in tree.of_kind("inner_attribute_item") {
        let around = tree.items[at].parent as usize;
        if matches!(
            tree.nodes[around].kind(),
            "source_file" | "declaration_list"
        ) && is_test_attribute(text(at))
        {
            test_spans.push((around, tree.items[around].end as usize));
        }
    }
    for at in tree.of_kind("attribute_item") {
        if !is_test_attribute(text(at)) {
            continue;
        }
        // Nothing has to follow in a file that is cut off here.
        let end_of = |at: usize| tree.items.get(at).map(|item| item.end as usize);
        let siblings = std::iter::successors(end_of(at), |&next| end_of(next));
        let end = tree.items[tree.items[at].parent as usize].end as usize;
        for next in siblings.take_while(|&next| next < end) {
            if !tree.items[next].is_named() {
                continue;
            }
            match tree.nodes[next].kind() {
                "attribute_item" | "line_comment" | "block_comment" => {}
                _ => {
                    test_spans.push((next, tree.items[next].end as usize));
                    break;
                }
            }
        }
    }
    if !test_spans.is_empty() {
        test_spans.sort_unstable();
        let mut spans = test_spans.into_iter().peekable();
        let mut end = 0;
        for at in tree.of_kind("function_item") {
            while let Some((_, next)) = spans.next_if(|span| span.0 <= at) {
                end = end.max(next);
            }
            if at < end {
                functions.insert(tree.nodes[at].id());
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
    tree: &FlatTree,
) -> FxHashMap<usize, FxHashMap<String, FieldTypes>> {
    let mut scopes: FxHashMap<usize, FxHashMap<String, FieldTypes>> = FxHashMap::default();
    for at in tree.of_kind("struct_item") {
        let (item, scope) = (tree.nodes[at], tree.items[at].parent as usize);
        let Some(name) = item.child_by_field_name("name") else {
            continue;
        };
        let known = scopes
            .entry(tree.nodes[scope].id())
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
