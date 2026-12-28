//! Default values. Python computes them where the function is defined, so `t=limit` in two functions
//! is two values if `limit` changes between them.
use super::decorators::{bound_times, text};
use super::*;
use rustc_hash::FxHashMap;

/// Record for each function which value the names in its default values have there.
pub(super) fn record(tree: &FlatTree, src: &[u8], found: &mut Vec<UnreadSource>) {
    let mut read: FxHashMap<u32, Vec<&str>> = FxHashMap::default();
    for at in tree.of_kinds(["default_parameter", "typed_default_parameter"]) {
        let value = tree.nodes[at].child_by_field_name("value");
        let Some(value) = value.and_then(|value| tree.position(value)) else {
            continue;
        };
        let is_name = |&at: &usize| tree.nodes[at].kind() == "identifier";
        let inside = value..tree.items[value].end as usize;
        let names = inside.filter(is_name).map(|at| text(tree, at, src));
        let names: Vec<&str> = names.collect();
        // A lambda gets its default values while the function around it runs.
        let mut around = tree.parents(tree.nodes[at]);
        let function = around.find(|it| matches!(it.kind(), "function_definition" | "lambda"));
        let function = function.filter(|it| it.kind() == "function_definition");
        if let Some(function) = function.filter(|_| !names.is_empty()) {
            let start = function.start_byte() as u32;
            read.entry(start).or_default().extend(names);
        }
    }
    if read.is_empty() {
        return;
    }
    let mut changes: FxHashMap<&str, Vec<Change>> = FxHashMap::default();
    for names in read.values() {
        for name in names {
            changes.entry(name).or_default();
        }
    }
    for at in tree.of_kind("identifier") {
        if let Some(changes) = changes.get_mut(text(tree, at, src)) {
            if bound_times(tree, at) > 0 {
                changes.push(Change::at(tree, at));
            }
        }
    }
    for (start_byte, names) in read {
        let later = |name: &&str| {
            let changes = &changes[name];
            // Any call in between may run a function that changes the name.
            if changes.iter().any(|it| it.is_at_any_time) {
                return u64::from(start_byte) + 1;
            }
            let later = changes.iter().filter(|it| it.is_after(start_byte));
            later.count() as u64
        };
        // The last value needs no word, so that it is equal in all files.
        if names.iter().any(|name| later(name) > 0) {
            let hash = names.iter().map(later).fold(0, nose_il::unread_hash);
            found.push(UnreadSource {
                start_byte,
                kind: UnreadKind::Binding,
                text: hash,
            });
        }
    }
}

/// A place that gives a name another value, and the function that has the name to itself.
struct Change {
    start_byte: u32,
    function: Option<(u32, u32)>,
    /// `global x` lets a function change the `x` of the others.
    is_at_any_time: bool,
}

impl Change {
    fn at(tree: &FlatTree, at: usize) -> Self {
        let node = tree.nodes[at];
        let around = tree.parents(node);
        let mut around = around.filter(|it| it.kind() == "function_definition");
        // The name of a function belongs to what is around it.
        let function = around.find(|it| it.child_by_field_name("name") != Some(node));
        let above = tree.nodes[tree.items[at].parent as usize].kind();
        let bytes = |it: TsNode| (it.start_byte() as u32, it.end_byte() as u32);
        Self {
            start_byte: node.start_byte() as u32,
            function: function.map(bytes),
            is_at_any_time: matches!(above, "global_statement" | "nonlocal_statement"),
        }
    }

    /// Whether code at `place` could see the value if it stood further down.
    fn is_after(&self, place: u32) -> bool {
        let sees = |(start, end): (u32, u32)| (start..end).contains(&place);
        self.start_byte > place && self.function.is_none_or(sees)
    }
}
