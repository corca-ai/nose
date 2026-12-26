//! Questions about all nodes below one, so that no pass has to walk the tree by itself.

use super::Il;
use crate::{Interner, NodeId, NodeKind, Payload};

/// Nodes in the order of the source, each before the nodes inside it.
pub struct Below<'a, S> {
    il: &'a Il,
    next: Option<NodeId>,
    /// The siblings that come after `next` and after the nodes around it, the nearest ones last.
    later: Vec<&'a [NodeId]>,
    skip: S,
}

impl<S: FnMut(NodeId) -> bool> Iterator for Below<'_, S> {
    type Item = NodeId;

    #[inline]
    fn next(&mut self) -> Option<NodeId> {
        loop {
            let node = match self.next.take() {
                Some(node) => node,
                None => {
                    let siblings = self.later.last_mut()?;
                    let (&node, others) = siblings.split_first()?;
                    *siblings = others;
                    if others.is_empty() {
                        self.later.pop();
                    }
                    node
                }
            };
            if (self.skip)(node) {
                continue;
            }
            // A chain of nodes with one child each needs no list.
            if let Some((&first, others)) = self.il.children(node).split_first() {
                self.next = Some(first);
                if !others.is_empty() {
                    self.later.push(others);
                }
            }
            return Some(node);
        }
    }
}

impl Il {
    /// `root` and all nodes inside it.
    pub fn below(&self, root: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        self.below_except(root, |_| false)
    }

    /// [`Self::below`] without the nodes that `skip` takes and what is inside them.
    pub fn below_except<S: FnMut(NodeId) -> bool>(&self, root: NodeId, skip: S) -> Below<'_, S> {
        Below {
            il: self,
            next: Some(root),
            later: Vec::new(),
            skip,
        }
    }

    /// [`Self::below`] without the functions inside `root`, which have variables of their own.
    pub fn below_in_scope(&self, root: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        self.below_except(root, move |node| {
            node != root && self.kind(node) == NodeKind::Func
        })
    }

    /// The variables that `root` mentions, each as often as it does.
    pub fn variables_in(&self, root: NodeId) -> impl Iterator<Item = u32> + '_ {
        self.below(root).filter_map(|node| self.var_cid(node))
    }

    /// [`Self::variables_in`], each once, where it comes first.
    pub fn distinct_variables_in(&self, root: NodeId) -> Vec<u32> {
        let mut found = Vec::new();
        for cid in self.variables_in(root) {
            if !found.contains(&cid) {
                found.push(cid);
            }
        }
        found
    }

    /// The name that `node` itself holds, or nothing.
    pub fn name_text<'a>(&self, node: NodeId, interner: &'a Interner) -> &'a str {
        match self.node(node).payload {
            Payload::Name(name) => interner.resolve(name),
            _ => "",
        }
    }

    /// The variable that the statement `node` assigns, and the value.
    pub fn assigned_variable(&self, node: NodeId) -> Option<(u32, NodeId)> {
        match (self.kind(node), self.children(node)) {
            (NodeKind::Assign, &[target, value]) => Some((self.var_cid(target)?, value)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FileId, FileMeta, IlBuilder, Lang, Span};

    /// `x = y; func { z }; w`, where the numbers are the variables.
    fn sample() -> (Il, NodeId) {
        let mut b = IlBuilder::new(FileId(0));
        let span = Span::synthetic(FileId(0));
        let var = |b: &mut IlBuilder, cid| b.add(NodeKind::Var, Payload::Cid(cid), span, &[]);
        let (x, y) = (var(&mut b, 1), var(&mut b, 2));
        let assign = b.add(NodeKind::Assign, Payload::None, span, &[x, y]);
        let z = var(&mut b, 3);
        let inner = b.add(NodeKind::Func, Payload::None, span, &[z]);
        let w = var(&mut b, 4);
        let root = b.add(NodeKind::Func, Payload::None, span, &[assign, inner, w]);
        let meta = FileMeta {
            path: "a.py".into(),
            lang: Lang::Python,
        };
        (b.finish(root, meta, Vec::new(), Vec::new()), root)
    }

    #[test]
    fn nodes_come_in_the_order_of_the_source() {
        let (il, root) = sample();
        assert_eq!(il.variables_in(root).collect::<Vec<_>>(), [1, 2, 3, 4]);
        let kinds = il.below(root).map(|node| il.kind(node));
        let expected = [
            NodeKind::Func,
            NodeKind::Assign,
            NodeKind::Var,
            NodeKind::Var,
            NodeKind::Func,
            NodeKind::Var,
            NodeKind::Var,
        ];
        assert_eq!(kinds.collect::<Vec<_>>(), expected);
    }

    #[test]
    fn a_scope_ends_at_the_functions_inside() {
        let (il, root) = sample();
        let variables = il.below_in_scope(root).filter_map(|node| il.var_cid(node));
        assert_eq!(variables.collect::<Vec<_>>(), [1, 2, 4]);
        let assigned = il.below(root).find_map(|node| il.assigned_variable(node));
        assert_eq!(assigned.map(|(cid, _)| cid), Some(1));
    }
}
