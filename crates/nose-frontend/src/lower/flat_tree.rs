//! The syntax tree of a file as one list. Several passes look at every node, and a walk with a
//! cursor costs far more than what most of them do there. So one walk fills the list, and the
//! passes read it.
use super::TsNode;

#[derive(Clone, Copy)]
pub(crate) struct FlatNode {
    pub kind: u16,
    /// The number of the field that holds the node, or zero.
    pub field: u16,
    flags: u8,
    /// The root is its own parent.
    pub parent: u32,
    /// The position after the last node inside.
    pub end: u32,
    pub start_byte: u32,
    pub end_byte: u32,
}

/// The kind of a syntax error is the largest number.
const ERROR_KIND: u16 = u16::MAX;

impl FlatNode {
    const NAMED: u8 = 1;
    const EXTRA: u8 = 1 << 1;
    const ERROR: u8 = 1 << 2;
    const HOLDS_NAMED: u8 = 1 << 3;

    pub(crate) fn is_named(self) -> bool {
        self.flags & Self::NAMED != 0
    }

    pub(crate) fn is_extra(self) -> bool {
        self.flags & Self::EXTRA != 0
    }

    pub(crate) fn is_error(self) -> bool {
        self.flags & Self::ERROR != 0
    }

    /// Whether a child is named.
    pub(crate) fn holds_named(self) -> bool {
        self.flags & Self::HOLDS_NAMED != 0
    }

    pub(crate) fn span(self) -> (u32, u32) {
        (self.start_byte, self.end_byte)
    }
}

/// The nodes in the order of the source, each before the nodes inside it.
pub(crate) struct FlatTree<'t> {
    pub items: Vec<FlatNode>,
    pub nodes: Vec<TsNode<'t>>,
}

impl<'t> FlatTree<'t> {
    pub(crate) fn new(root: TsNode<'t>) -> Self {
        let size = root.descendant_count();
        let mut tree = Self {
            items: Vec::with_capacity(size),
            nodes: Vec::with_capacity(size),
        };
        let mut cursor = root.walk();
        let mut parent = 0;
        // How many children of each open node are still to come. To ask the cursor for a child or a
        // sibling that is not there costs as much as to find one.
        let mut to_come = vec![1];
        loop {
            let at = tree.items.len();
            let node = cursor.node();
            let children = node.child_count();
            tree.push(node, cursor.field_id().map_or(0, |id| id.get()), parent);
            if let Some(left) = to_come.last_mut() {
                *left -= 1;
            }
            if children > 0 && cursor.goto_first_child() {
                to_come.push(children);
                parent = at;
                continue;
            }
            tree.items[at].end = at as u32 + 1;
            while to_come.last() == Some(&0) {
                to_come.pop();
                if to_come.is_empty() {
                    return tree;
                }
                cursor.goto_parent();
                tree.items[parent].end = tree.items.len() as u32;
                parent = tree.items[parent].parent as usize;
            }
            cursor.goto_next_sibling();
        }
    }

    fn push(&mut self, node: TsNode<'t>, field: u16, parent: usize) {
        let named = node.is_named();
        let flag = |holds: bool, flag: u8| if holds { flag } else { 0 };
        if named && !self.items.is_empty() {
            self.items[parent].flags |= FlatNode::HOLDS_NAMED;
        }
        let (bytes, kind) = (node.byte_range(), node.kind_id());
        self.items.push(FlatNode {
            kind,
            field,
            flags: flag(named, FlatNode::NAMED)
                | flag(node.is_extra(), FlatNode::EXTRA)
                | flag(kind == ERROR_KIND, FlatNode::ERROR),
            parent: parent as u32,
            end: 0,
            start_byte: bytes.start as u32,
            end_byte: bytes.end as u32,
        });
        self.nodes.push(node);
    }

    /// The nodes around `node`, from the inside outwards. A node finds its parent from the root
    /// each time.
    pub(crate) fn parents(&self, node: TsNode) -> impl Iterator<Item = TsNode<'t>> + '_ {
        let mut at = self.position(node);
        std::iter::from_fn(move || {
            let parent = at.filter(|&at| at != 0)?;
            let parent = self.items[parent].parent as usize;
            at = Some(parent);
            Some(self.nodes[parent])
        })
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
    pub(crate) fn visit_named(&self, mut visit: impl FnMut(&[TsNode<'t>], TsNode<'t>)) {
        let mut around = vec![self.nodes[0]];
        let mut ends = vec![self.items.len()];
        for at in self.named_in(0) {
            while ends.last().is_some_and(|&end| end <= at) {
                ends.pop();
                around.pop();
            }
            visit(&around, self.nodes[at]);
            let end = self.items[at].end as usize;
            if at + 1 < end {
                around.push(self.nodes[at]);
                ends.push(end);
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
        // What is known about each number of a kind; the numbers of a language are small.
        let mut known: Vec<Option<bool>> = Vec::new();
        let items = self.items.iter().enumerate();
        items.filter_map(move |(at, item)| {
            if !item.is_named() || item.is_error() {
                return None;
            }
            let number = usize::from(item.kind);
            if number >= known.len() {
                known.resize(number + 1, None);
            }
            let is_wanted = || kinds.contains(&self.nodes[at].kind());
            known[number].get_or_insert_with(is_wanted).then_some(at)
        })
    }

    /// Where `node` stands in the list.
    pub(crate) fn position(&self, node: TsNode) -> Option<usize> {
        let start = node.start_byte() as u32;
        let first = self.items.partition_point(|item| item.start_byte < start);
        let nodes = self.items[first..].iter().zip(&self.nodes[first..]);
        let mut nodes = nodes.take_while(|(item, _)| item.start_byte == start);
        nodes.position(|(_, it)| *it == node).map(|at| first + at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a cursor says about each node: kind, field, depth and children.
    fn by_cursor(node: TsNode, field: Option<&str>, depth: usize, out: &mut Vec<String>) {
        out.push(format!(
            "{} {field:?} {depth} {:?} {} {}",
            node.kind(),
            node.byte_range(),
            node.child_count() == 0,
            node.named_child_count() == 0
        ));
        let mut cursor = node.walk();
        if cursor.goto_first_child() {
            loop {
                by_cursor(cursor.node(), cursor.field_name(), depth + 1, out);
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
        }
    }

    /// The named nodes with the nodes around each.
    fn by_named_cursor<'t>(root: TsNode<'t>, mut visit: impl FnMut(&[TsNode<'t>], TsNode<'t>)) {
        let mut cursor = root.walk();
        let mut around = Vec::new();
        let mut node = root;
        loop {
            if node.is_named() && cursor.goto_first_child() {
                around.push(node);
            } else {
                while !cursor.goto_next_sibling() {
                    if !cursor.goto_parent() {
                        return;
                    }
                    around.pop();
                }
            }
            node = cursor.node();
            if node.is_named() {
                visit(&around, node);
            }
        }
    }

    #[test]
    fn the_list_says_what_a_cursor_says() {
        let mut parser = tree_sitter::Parser::new();
        let language = tree_sitter::Language::from(tree_sitter_go::LANGUAGE);
        parser.set_language(&language).unwrap();
        let source = "package p\n// c\nfunc f(a, b int) (int, error) {\n\tif a > b { return a, nil }\n\tx := g(a)[1:2] +\n\treturn ) x\n}\n";
        let tree = parser.parse(source, None).unwrap();
        let flat = FlatTree::new(tree.root_node());
        let depth = |mut at: usize| {
            let mut depth = 0;
            while at != 0 {
                at = flat.items[at].parent as usize;
                depth += 1;
            }
            depth
        };
        let mut found = Vec::new();
        for (at, (item, node)) in flat.items.iter().zip(&flat.nodes).enumerate() {
            let field = language.field_name_for_id(item.field);
            let bytes = item.start_byte as usize..item.end_byte as usize;
            found.push(format!(
                "{} {field:?} {} {bytes:?} {} {}",
                node.kind(),
                depth(at),
                item.end as usize == at + 1,
                !item.holds_named()
            ));
            assert_eq!(item.kind, node.kind_id());
            assert_eq!(item.is_named(), node.is_named());
            assert_eq!(item.is_extra(), node.is_extra());
            assert_eq!(item.is_error(), node.is_error());
            assert_eq!(flat.position(*node), Some(at));
        }
        let mut expected = Vec::new();
        by_cursor(tree.root_node(), None, 0, &mut expected);
        assert_eq!(found, expected);

        let seen = |around: &[TsNode], node: TsNode| {
            let around: Vec<_> = around.iter().map(TsNode::id).collect();
            (around, node.id())
        };
        let (mut listed, mut walked) = (Vec::new(), Vec::new());
        flat.visit_named(|around, node| listed.push(seen(around, node)));
        by_named_cursor(tree.root_node(), |around, node| {
            walked.push(seen(around, node));
        });
        assert_eq!(listed, walked);
    }
}
