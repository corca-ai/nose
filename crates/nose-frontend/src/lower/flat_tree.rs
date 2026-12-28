//! The syntax tree of a file as one list, which is all that the lowering reads. A node of
//! tree-sitter finds its children, its fields and its parent by a walk each time, and spells the
//! name of its kind anew. So one walk fills the list, and tree-sitter's own tree is dropped.
use super::parse::GRAMMARS;
use std::ops::Range;
use std::sync::OnceLock;
use tree_sitter::{ffi::TSChildFields, Node};

#[derive(Clone, Copy)]
pub(crate) struct FlatNode {
    pub kind: u16,
    /// The number of the field that holds the node, or zero.
    pub field: u16,
    /// Another one. The Swift grammar gives a type the fields `name` and `type`.
    second_field: u16,
    flags: u8,
    /// The root is its own parent.
    pub parent: u32,
    /// The position after the last node inside.
    pub end: u32,
    pub start_byte: u32,
    pub end_byte: u32,
    start_row: u32,
    end_row: u32,
}

/// The kind of a syntax error is the largest number.
const ERROR_KIND: u16 = u16::MAX;

impl FlatNode {
    const NAMED: u8 = 1;
    const EXTRA: u8 = 1 << 1;
    /// Something inside is a syntax error, or the node is one.
    const HAS_ERROR: u8 = 1 << 2;
    const HOLDS_NAMED: u8 = 1 << 3;
    /// The text ends with a line break.
    const ENDS_LINE: u8 = 1 << 4;

    pub(crate) fn is_named(self) -> bool {
        self.flags & Self::NAMED != 0
    }

    pub(crate) fn is_extra(self) -> bool {
        self.flags & Self::EXTRA != 0
    }

    pub(crate) fn is_error(self) -> bool {
        self.kind == ERROR_KIND
    }

    /// Whether a child is named.
    pub(crate) fn holds_named(self) -> bool {
        self.flags & Self::HOLDS_NAMED != 0
    }

    pub(crate) fn span(self) -> (u32, u32) {
        (self.start_byte, self.end_byte)
    }
}

/// The names of the kinds and the fields of a grammar, by their numbers.
struct Names {
    kinds: Vec<&'static str>,
    fields: Vec<Option<&'static str>>,
}

impl Names {
    /// `key` stands for the language in [`super::grammar`].
    fn of(key: u16, language: &tree_sitter::Language) -> &'static Self {
        static NAMES: [OnceLock<Names>; GRAMMARS] = [const { OnceLock::new() }; GRAMMARS];
        NAMES[usize::from(key)].get_or_init(|| {
            let kinds = 0..language.node_kind_count() as u16;
            let fields = 0..=language.field_count() as u16;
            Self {
                kinds: kinds
                    .map(|id| language.node_kind_for_id(id).unwrap_or(""))
                    .collect(),
                fields: fields.map(|id| language.field_name_for_id(id)).collect(),
            }
        })
    }
}

/// The nodes in the order of the source, each before the nodes inside it.
pub(crate) struct FlatTree {
    pub items: Vec<FlatNode>,
    names: &'static Names,
}

/// A node of a [`FlatTree`].
#[derive(Clone, Copy)]
pub(crate) struct TsNode<'t> {
    tree: &'t FlatTree,
    at: u32,
}

impl PartialEq for TsNode<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.at == other.at && std::ptr::eq(self.tree, other.tree)
    }
}

impl<'t> TsNode<'t> {
    fn item(self) -> &'t FlatNode {
        &self.tree.items[self.at as usize]
    }

    pub(crate) fn tree(self) -> &'t FlatTree {
        self.tree
    }

    /// Where the node stands in [`FlatTree::items`], which no other node of the tree shares.
    pub(crate) fn id(self) -> usize {
        self.at as usize
    }

    pub(crate) fn kind(self) -> &'static str {
        self.tree.kind_name(self.item().kind)
    }

    pub(crate) fn kind_id(self) -> u16 {
        self.item().kind
    }

    pub(crate) fn is_named(self) -> bool {
        self.item().is_named()
    }

    pub(crate) fn is_extra(self) -> bool {
        self.item().is_extra()
    }

    pub(crate) fn has_error(self) -> bool {
        self.item().flags & FlatNode::HAS_ERROR != 0
    }

    pub(crate) fn start_byte(self) -> usize {
        self.item().start_byte as usize
    }

    pub(crate) fn end_byte(self) -> usize {
        self.item().end_byte as usize
    }

    pub(crate) fn byte_range(self) -> Range<usize> {
        self.start_byte()..self.end_byte()
    }

    pub(crate) fn utf8_text(self, src: &[u8]) -> Result<&str, std::str::Utf8Error> {
        std::str::from_utf8(&src[self.byte_range()])
    }

    /// Counted from zero, like [`Self::end_row`].
    pub(crate) fn start_row(self) -> usize {
        self.item().start_row as usize
    }

    /// The row after the last one if the text ends with a line break.
    pub(crate) fn end_row(self) -> usize {
        self.item().end_row as usize
    }

    /// The first and the last line with text of the node, counted from one.
    pub(crate) fn lines(self) -> (u32, u32) {
        let item = self.item();
        let is_over = item.flags & FlatNode::ENDS_LINE != 0 && item.end_row > item.start_row;
        (item.start_row + 1, item.end_row + 1 - u32::from(is_over))
    }

    pub(crate) fn parent(self) -> Option<Self> {
        (self.at != 0).then(|| self.tree.node(self.item().parent as usize))
    }

    /// The nodes around this one, from the inside outwards.
    pub(crate) fn parents(self) -> impl Iterator<Item = Self> {
        std::iter::successors(self.parent(), |node| node.parent())
    }

    pub(crate) fn children(self) -> impl Iterator<Item = Self> + Clone {
        let end = self.item().end;
        let mut at = self.at + 1;
        std::iter::from_fn(move || {
            let child = (at < end).then_some(Self { at, ..self })?;
            at = child.item().end;
            Some(child)
        })
    }

    /// The children with a name. One without a name gives those inside it.
    pub(crate) fn named_children(self) -> impl Iterator<Item = Self> + Clone {
        let end = self.item().end;
        let mut at = self.at + 1;
        std::iter::from_fn(move || {
            while at < end {
                let child = Self { at, ..self };
                let item = child.item();
                let is_named = item.is_named();
                at = match is_named || !item.holds_named() {
                    true => item.end,
                    false => at + 1,
                };
                if is_named {
                    return Some(child);
                }
            }
            None
        })
    }

    pub(crate) fn is_leaf(self) -> bool {
        self.item().end == self.at + 1
    }

    pub(crate) fn named_child_count(self) -> usize {
        self.named_children().count()
    }

    pub(crate) fn child(self, index: usize) -> Option<Self> {
        self.children().nth(index)
    }

    pub(crate) fn named_child(self, index: usize) -> Option<Self> {
        self.named_children().nth(index)
    }

    /// The field of the parent that holds the node.
    pub(crate) fn field_name(self) -> Option<&'static str> {
        self.tree.field_name(self.item().field)
    }

    pub(crate) fn child_by_field_name(self, name: &str) -> Option<Self> {
        let mut children = self.children();
        children.find(|child| {
            let item = child.item();
            // Most nodes have no field.
            item.field != 0
                && [item.field, item.second_field]
                    .into_iter()
                    .any(|field| self.tree.field_name(field) == Some(name))
        })
    }

    pub(crate) fn children_by_field_name<'n>(
        self,
        name: &'n str,
    ) -> impl Iterator<Item = Self> + use<'t, 'n> {
        let children = self.children();
        children.filter(move |child| child.field_name() == Some(name))
    }

    pub(crate) fn next_named_sibling(self) -> Option<Self> {
        let end = self.parent()?.item().end;
        let next = |node: Self| Some(node.item().end).filter(|&at| at < end);
        let next = |node: Self| next(node).map(|at| Self { at, ..self });
        std::iter::successors(next(self), |&node| next(node)).find(|node| node.is_named())
    }

    pub(crate) fn prev_named_sibling(self) -> Option<Self> {
        let parent = self.parent()?.at;
        // What stands before a node is the last one inside its sibling.
        let before = |node: Self| {
            let mut at = node.at - 1;
            while at > parent && self.tree.items[at as usize].parent != parent {
                at = self.tree.items[at as usize].parent;
            }
            (at > parent).then_some(Self { at, ..self })
        };
        std::iter::successors(before(self), |&node| before(node)).find(|node| node.is_named())
    }

    /// This node and all inside it, in the order of the source.
    pub(crate) fn all_inside(self) -> impl Iterator<Item = Self> {
        (self.at..self.item().end).map(move |at| Self { at, ..self })
    }

    /// The smallest node inside this one that covers the bytes, of which there is at least one, or
    /// this one.
    pub(crate) fn descendant_for_byte_range(self, start: usize, end: usize) -> Self {
        let covers = |child: &Self| {
            let (from, to) = (child.start_byte(), child.end_byte());
            to >= end && (to > start || from == to && to == start)
        };
        let mut node = self;
        while let Some(child) = node.children().find(covers) {
            if child.start_byte() > start {
                break;
            }
            node = child;
        }
        node
    }

    /// The smallest node with a name that covers the bytes.
    pub(crate) fn named_descendant_for_byte_range(self, start: usize, end: usize) -> Self {
        let mut node = self.descendant_for_byte_range(start, end);
        while node != self && !node.is_named() {
            node = self.tree.node(node.item().parent as usize);
        }
        node
    }
}

impl FlatTree {
    /// `key` stands for the grammar of `tree` in [`super::grammar`].
    pub(crate) fn new(key: u16, tree: &tree_sitter::Tree) -> Self {
        let root = tree.root_node();
        let mut flat = Self {
            items: Vec::with_capacity(root.descendant_count()),
            names: Names::of(key, &tree.language()),
        };
        // Only then a node has to be asked.
        let has_error = root.has_error();
        let no_fields = TSChildFields {
            first: 0,
            second: 0,
        };
        // The nodes that are still to come, the next one last, each with its field.
        let (mut nodes, mut fields) = (vec![root], vec![no_fields]);
        // The nodes around the next one, with how many are to come after each.
        let mut around: Vec<(usize, usize)> = Vec::new();
        while let Some((node, held)) = nodes.pop().zip(fields.pop()) {
            let at = flat.items.len();
            let parent = around.last().map_or(0, |open| open.0);
            flat.push(node, held, parent, has_error && node.has_error());
            let to_come = nodes.len();
            node.append_children(&mut nodes, &mut fields);
            nodes[to_come..].reverse();
            fields[to_come..].reverse();
            around.push((at, to_come));
            while let Some(&(done, _)) = around.last().filter(|open| open.1 == nodes.len()) {
                flat.items[done].end = flat.items.len() as u32;
                around.pop();
            }
        }
        flat
    }

    fn push(&mut self, node: Node, held: TSChildFields, parent: usize, has_error: bool) {
        let named = node.is_named();
        let flag = |holds: bool, flag: u8| if holds { flag } else { 0 };
        if named && !self.items.is_empty() {
            self.items[parent].flags |= FlatNode::HOLDS_NAMED;
        }
        let range = node.range();
        self.items.push(FlatNode {
            kind: node.kind_id(),
            field: held.first,
            second_field: held.second,
            flags: flag(named, FlatNode::NAMED)
                | flag(node.is_extra(), FlatNode::EXTRA)
                | flag(has_error, FlatNode::HAS_ERROR)
                | flag(range.end_point.column == 0, FlatNode::ENDS_LINE),
            parent: parent as u32,
            end: 0,
            start_byte: range.start_byte as u32,
            end_byte: range.end_byte as u32,
            start_row: range.start_point.row as u32,
            end_row: range.end_point.row as u32,
        });
    }

    pub(crate) fn root_node(&self) -> TsNode<'_> {
        self.node(0)
    }

    /// The node at a position in [`Self::items`].
    pub(crate) fn node(&self, at: usize) -> TsNode<'_> {
        TsNode {
            tree: self,
            at: at as u32,
        }
    }

    fn kind_name(&self, kind: u16) -> &'static str {
        // Only a syntax error has a number beyond the grammar.
        let name = self.names.kinds.get(usize::from(kind));
        name.copied().unwrap_or("ERROR")
    }

    pub(crate) fn field_name(&self, field: u16) -> Option<&'static str> {
        self.names.fields[usize::from(field)]
    }

    /// The names of the fields by their numbers. No field has number zero.
    pub(crate) fn field_names(&self) -> &'static [Option<&'static str>] {
        &self.names.fields
    }

    /// Where the named nodes in the node at `root` stand, in the order of the source, without what
    /// stands in a node without a name.
    pub(crate) fn named_in(&self, root: usize) -> impl Iterator<Item = usize> + '_ {
        let mut at = root + 1;
        let end = self.items[root].end as usize;
        std::iter::from_fn(move || {
            while at < end && !self.items[at].is_named() {
                at = self.items[at].end as usize;
            }
            at += 1;
            (at <= end).then_some(at - 1)
        })
    }

    /// Visit all [`Self::named_in`] the file, each with the nodes around it.
    pub(crate) fn visit_named<'t>(&'t self, mut visit: impl FnMut(&[TsNode<'t>], TsNode<'t>)) {
        let mut around = vec![self.root_node()];
        for at in self.named_in(0) {
            while around
                .last()
                .is_some_and(|open| open.item().end as usize <= at)
            {
                around.pop();
            }
            let node = self.node(at);
            visit(&around, node);
            if !node.is_leaf() {
                around.push(node);
            }
        }
    }

    /// Where the named nodes of a kind stand, in the order of the source.
    pub(crate) fn of_kind(&self, kind: &'static str) -> impl Iterator<Item = usize> + '_ {
        self.of_kinds([kind])
    }

    /// The same for several kinds, which costs no more than for one.
    pub(crate) fn of_kinds<const N: usize>(
        &self,
        kinds: [&'static str; N],
    ) -> impl Iterator<Item = usize> + '_ {
        let names = self.names.kinds.iter();
        let is_wanted: Vec<bool> = names.map(|name| kinds.contains(name)).collect();
        let items = self.items.iter().enumerate();
        items.filter_map(move |(at, item)| {
            let is_wanted = item.is_named() && is_wanted.get(usize::from(item.kind)) == Some(&true);
            is_wanted.then_some(at)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::parse::grammar;
    use super::*;

    type Source = (u16, fn() -> tree_sitter::Language, &'static str);

    const SOURCES: [Source; 4] = [
        (
            grammar::GO,
            || tree_sitter_go::LANGUAGE.into(),
            "package p\n// c\nfunc f(a, b int) (int, error) {\n\tif a > b { return a, nil }\n\tx := g(a)[1:2] +\n\treturn ) x\n}\n",
        ),
        (
            grammar::RUBY,
            || tree_sitter_ruby::LANGUAGE.into(),
            "class A < B\n  # c\n  def m(x, *y, k: 1)\n    x&.go(1) { |z; w| z } unless y\n    \"a#{x}b\"\n  end\nend\n",
        ),
        (
            grammar::SWIFT,
            || tree_sitter_swift::LANGUAGE.into(),
            "@a struct S<T> {\n  var x: [Int] = []\n  func f(_ a: Int, b: T) -> Int { guard a > 1, let c = b else { return 0 }\n return a }\n}\n",
        ),
        (
            grammar::C,
            || tree_sitter_c::LANGUAGE.into(),
            "#if A\nstatic int *f(const char *s, int n) { return s[0] + (n ? 1 : 2); }\n#endif\nint a, b = 1;\n",
        ),
    ];

    const FIELDS: [&str; 8] = [
        "name",
        "body",
        "type",
        "declarator",
        "parameters",
        "left",
        "condition",
        "alternative",
    ];

    /// The nodes of tree-sitter in the order of the list.
    fn walk<'t>(
        node: Node<'t>,
        field: Option<&'static str>,
        out: &mut Vec<(Node<'t>, Option<&'static str>)>,
    ) {
        out.push((node, field));
        let mut cursor = node.walk();
        let mut more = cursor.goto_first_child();
        while more {
            walk(cursor.node(), cursor.field_name(), out);
            more = cursor.goto_next_sibling();
        }
    }

    #[test]
    fn the_list_says_what_tree_sitter_says() {
        for (key, language, source) in SOURCES {
            let mut parser = tree_sitter::Parser::new();
            parser.set_language(&language()).unwrap();
            let tree = parser.parse(source, None).unwrap();
            let flat = FlatTree::new(key, &tree);
            let mut nodes = Vec::new();
            walk(tree.root_node(), None, &mut nodes);
            assert_eq!(flat.items.len(), nodes.len());
            let same = |found: Option<TsNode>, expected: Option<Node>| {
                assert_eq!(found.map(TsNode::id), expected.map(|it| place(&nodes, it)));
            };
            let all_same = |found: Vec<TsNode>, expected: Vec<Node>| {
                let found: Vec<_> = found.into_iter().map(TsNode::id).collect();
                let expected: Vec<_> = expected.iter().map(|&it| place(&nodes, it)).collect();
                assert_eq!(found, expected);
            };
            for (at, &(node, field)) in nodes.iter().enumerate() {
                let listed = flat.node(at);
                assert_eq!(
                    (listed.kind(), listed.kind_id()),
                    (node.kind(), node.kind_id())
                );
                assert_eq!(listed.field_name(), field);
                assert_eq!(listed.byte_range(), node.byte_range());
                assert_eq!(listed.start_row(), node.start_position().row);
                assert_eq!(listed.end_row(), node.end_position().row);
                assert_eq!(listed.is_named(), node.is_named());
                assert_eq!(listed.is_extra(), node.is_extra());
                assert_eq!(flat.items[at].is_error(), node.is_error());
                assert_eq!(listed.has_error(), node.has_error());
                assert_eq!(listed.is_leaf(), node.child_count() == 0);
                assert_eq!(listed.named_child_count(), node.named_child_count());
                same(listed.parent(), node.parent());
                same(listed.child(1), node.child(1));
                same(listed.named_child(1), node.named_child(1));
                same(listed.next_named_sibling(), node.next_named_sibling());
                same(listed.prev_named_sibling(), node.prev_named_sibling());
                let mut cursor = node.walk();
                all_same(
                    listed.children().collect(),
                    node.children(&mut cursor).collect(),
                );
                let named = node.named_children(&mut cursor).collect();
                all_same(listed.named_children().collect(), named);
                for name in FIELDS {
                    let of_field = node.children_by_field_name(name, &mut cursor).collect();
                    all_same(listed.children_by_field_name(name).collect(), of_field);
                    same(
                        listed.child_by_field_name(name),
                        node.child_by_field_name(name),
                    );
                }
            }
            let root = tree.root_node();
            for start in 0..source.len() {
                for end in start + 1..(start + 12).min(source.len()) {
                    let found = flat.root_node().descendant_for_byte_range(start, end);
                    same(Some(found), root.descendant_for_byte_range(start, end));
                    let found = flat.root_node().named_descendant_for_byte_range(start, end);
                    same(
                        Some(found),
                        root.named_descendant_for_byte_range(start, end),
                    );
                }
            }
        }
    }

    fn place(nodes: &[(Node, Option<&str>)], node: Node) -> usize {
        // Two nodes can share what tree-sitter calls their id.
        let is_same = |it: &Node| *it == node && it.byte_range() == node.byte_range();
        nodes.iter().position(|(it, _)| is_same(it)).unwrap()
    }

    #[test]
    fn a_visit_shows_the_nodes_around_each_named_node() {
        for (key, language, source) in SOURCES {
            let mut parser = tree_sitter::Parser::new();
            parser.set_language(&language()).unwrap();
            let flat = FlatTree::new(key, &parser.parse(source, None).unwrap());
            let mut visited = Vec::new();
            flat.visit_named(|around, node| {
                visited.push(node.id());
                let mut inside_out: Vec<_> = around.iter().map(|it| it.id()).collect();
                inside_out.reverse();
                let parents: Vec<_> = node.parents().map(TsNode::id).collect();
                assert_eq!(inside_out, parents);
            });
            assert_eq!(visited, flat.named_in(0).collect::<Vec<_>>());
        }
    }
}
