//! Decorators that nose does not know. They run where the function is defined, so two of them do the
//! same if they are spelled the same in one scope and nothing gives their names another value.
use super::*;
use nose_il::{is_builtin_decoration, scoped_decoration};
use rustc_hash::{FxHashMap, FxHashSet};

/// Record them for each function whose decorators are not in `found` yet.
pub(super) fn record_scoped(tree: &FlatTree, src: &[u8], found: &mut Vec<UnreadSource>) {
    let known = found.iter().filter(|piece| is_builtin_decoration(piece));
    let known: FxHashSet<u32> = known.map(|piece| piece.start_byte).collect();
    let mut bindings = None;
    for at in tree.of_kind("decorated_definition") {
        let function = tree.nodes[at].child_by_field_name("definition");
        let Some(function) = function.filter(|it| it.kind() == "function_definition") else {
            continue;
        };
        let start_byte = function.start_byte() as u32;
        if known.contains(&start_byte) {
            continue;
        }
        let bindings = bindings.get_or_insert_with(|| Bindings::of(tree, src));
        let mut spelling = String::new();
        let inside = tree.named_in(at);
        let mut decorators = inside.filter(|&it| tree.nodes[it].kind() == "decorator");
        if decorators.all(|it| bindings.are_stable(tree, it, src, &mut spelling)) {
            found.push(UnreadSource {
                start_byte,
                kind: UnreadKind::Binding,
                text: scoped_decoration(&spelling),
            });
        }
    }
}

pub(super) fn text<'s>(tree: &FlatTree, at: usize, src: &'s [u8]) -> &'s str {
    let item = tree.items[at];
    std::str::from_utf8(&src[item.start_byte as usize..item.end_byte as usize]).unwrap_or("")
}

/// The field of the parent that holds the node.
fn field<'t>(tree: &FlatTree<'t>, at: usize) -> &'t str {
    let grammar = tree.nodes[at].language();
    let name = grammar.field_name_for_id(tree.items[at].field);
    name.unwrap_or("")
}

/// How many values the code gives to the name or the place at `at` there: none, one, or any number
/// when it says `global` or deletes it.
pub(super) fn bound_times(tree: &FlatTree, mut at: usize) -> usize {
    let is_name = tree.nodes[at].kind() == "identifier";
    loop {
        let above = tree.items[at].parent as usize;
        let field = field(tree, at);
        return match tree.nodes[above].kind() {
            "pattern_list" | "tuple_pattern" | "list_pattern" | "list_splat_pattern"
            | "as_pattern_target" => {
                at = above;
                continue;
            }
            "assignment" | "augmented_assignment" | "for_statement" => usize::from(field == "left"),
            "as_pattern" => usize::from(field == "alias"),
            "function_definition" | "class_definition" | "named_expression" => {
                usize::from(field == "name")
            }
            "aliased_import" => usize::from(field == "alias"),
            // `import a.b` binds `a`.
            "dotted_name" => {
                let import = tree.nodes[tree.items[above].parent as usize].kind();
                let binds = match import {
                    "import_statement" => tree.items[above].start_byte == tree.items[at].start_byte,
                    "import_from_statement" => self::field(tree, above) == "name",
                    _ => false,
                };
                usize::from(is_name && binds)
            }
            "global_statement" | "nonlocal_statement" | "delete_statement" => 2,
            _ => 0,
        };
    }
}

/// How often a file gives a value to a name or to a place such as `a.b`.
struct Bindings<'s> {
    times: FxHashMap<&'s str, usize>,
    /// `from a import *` may bind any name.
    wildcards: usize,
}

impl<'s> Bindings<'s> {
    fn of(tree: &FlatTree, src: &'s [u8]) -> Self {
        let wildcards = tree.of_kind("wildcard_import").count();
        let mut times: FxHashMap<&str, usize> = FxHashMap::default();
        for at in tree.of_kinds(["identifier", "attribute", "subscript"]) {
            *times.entry(text(tree, at, src)).or_default() += bound_times(tree, at);
        }
        Self { times, wildcards }
    }

    /// Whether every name in the decorator at `root` has one value; also append its `spelling`.
    fn are_stable(&self, tree: &FlatTree, root: usize, src: &[u8], spelling: &mut String) -> bool {
        let mut at = root;
        while at < tree.items[root].end as usize {
            let (item, kind) = (tree.items[at], tree.nodes[at].kind());
            let word = text(tree, at, src);
            let is_name = matches!(kind, "identifier" | "attribute" | "subscript");
            let times = self
                .times
                .get(word)
                .map_or(0, |times| times + self.wildcards);
            // The second binding of `b` in `a.b` or `f(b=1)` says nothing about these.
            let names_part = matches!(field(tree, at), "attribute" | "name");
            let refused = item.is_error() || kind == "interpolation";
            if refused || is_name && !names_part && times > 1 {
                return false;
            }
            // Escapes are nodes of their own in a string, but the text between them is not.
            let is_leaf = kind == "string_content" || item.end as usize == at + 1;
            if is_leaf && !item.is_extra() {
                spelling.push_str(word);
                spelling.push(' ');
            }
            at = if is_leaf { item.end as usize } else { at + 1 };
        }
        true
    }
}
