//! Statements and bodies that lowering drops as a whole.
//!
//! Elsewhere the IL shows how words belong together. Where it has nothing, `if (a) f()` and
//! `while (a) f()` consist of the same unread names, so operators and keywords count as well.
use super::*;

/// Where the IL has nodes, in the order of their starts.
pub(super) struct Lowered(Vec<(u32, u32)>);

impl Lowered {
    /// Lowering may make a node and then leave it out of the tree, so only the tree counts.
    pub(super) fn new(il: &Il) -> Self {
        let mut spans = Vec::with_capacity(il.nodes.len());
        let mut below = vec![il.root];
        while let Some(id) = below.pop() {
            let node = il.node(id);
            if node.kind != NodeKind::Block {
                spans.push((node.span.start_byte, node.span.end_byte));
            }
            below.extend(il.children(id).iter().rev());
        }
        // Most stand in the order of the source already, and this sort makes use of that.
        spans.sort_by_key(|span| span.0);
        Self(spans)
    }

    fn has_node_in(&self, (start, end): (u32, u32)) -> bool {
        let first = self.0.partition_point(|span| span.0 < start);
        let mut inside = self.0[first..].iter().take_while(|span| span.0 < end);
        inside.any(|span| span.1 <= end)
    }
}

impl Walk<'_> {
    /// Whether the node is, or belongs to, code that says something and has no node in the IL.
    pub(super) fn is_dropped(&self, item: FlatNode, kind: Kind) -> bool {
        if self.open.last().is_some_and(|open| open.dropped) {
            return true;
        }
        let directive = self.open.last();
        let whole = kind.is(Kind::FRESH)
            || kind.is(Kind::STATEMENT)
            || directive.is_some_and(|open| open.kind.is(Kind::PREPROCESSOR_IF));
        whole && item.holds_named() && !self.lowered.has_node_in(item.span())
    }

    /// Whether the token is an operator or a keyword of dropped code.
    pub(super) fn is_dropped_word(&self, token: &Token, text: &str) -> bool {
        token.role == Role::Code
            && !matches!(text, ";" | "," | "pass")
            && self.open.last().is_some_and(|open| open.dropped)
    }
}
