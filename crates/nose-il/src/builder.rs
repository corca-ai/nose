use crate::il::Il;
use crate::intern::Symbol;
use crate::node::{Node, NodeId, NodeKind, Payload};
use crate::span::{FileId, FileMeta, Span};
use crate::unit::Unit;

/// Incrementally builds an [`Il`] arena via post-order construction: lower the
/// children first, collect their ids, then [`add`](IlBuilder::add) the parent.
pub struct IlBuilder {
    nodes: Vec<Node>,
    edges: Vec<NodeId>,
    file: FileId,
    /// Children whose parent is not made yet.
    waiting: Vec<NodeId>,
}

impl IlBuilder {
    pub fn new(file: FileId) -> Self {
        IlBuilder {
            nodes: Vec::new(),
            edges: Vec::new(),
            file,
            waiting: Vec::new(),
        }
    }

    pub fn with_capacity(file: FileId, nodes: usize, edges: usize) -> Self {
        IlBuilder {
            nodes: Vec::with_capacity(nodes),
            edges: Vec::with_capacity(edges),
            file,
            waiting: Vec::new(),
        }
    }

    pub fn file(&self) -> FileId {
        self.file
    }

    /// Allocate a node with the given children (copied into the edge arena).
    pub fn add(
        &mut self,
        kind: NodeKind,
        payload: Payload,
        span: Span,
        children: &[NodeId],
    ) -> NodeId {
        let child_start = self.edges.len() as u32;
        self.edges.extend_from_slice(children);
        let child_len = children.len() as u32;
        let id = NodeId(self.nodes.len() as u32);
        self.nodes.push(Node {
            kind,
            payload,
            span,
            child_start,
            child_len,
        });
        id
    }

    /// The number of nodes that wait for their parent.
    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }

    /// Let `node` wait for its parent, which [`Self::add_with_waiting`] makes.
    pub fn wait(&mut self, node: NodeId) {
        self.waiting.push(node);
    }

    /// Allocate a node whose children are the ones that wait since there were `from` of them.
    pub fn add_with_waiting(
        &mut self,
        from: usize,
        kind: NodeKind,
        payload: Payload,
        span: Span,
    ) -> NodeId {
        let waiting = std::mem::take(&mut self.waiting);
        let node = self.add(kind, payload, span, &waiting[from..]);
        self.waiting = waiting;
        self.waiting.truncate(from);
        node
    }

    /// Number of nodes allocated so far.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    #[inline]
    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.0 as usize]
    }

    #[inline]
    pub fn kind(&self, id: NodeId) -> NodeKind {
        self.node(id).kind
    }

    #[inline]
    pub fn payload(&self, id: NodeId) -> Payload {
        self.node(id).payload
    }

    #[inline]
    pub fn children(&self, id: NodeId) -> &[NodeId] {
        let n = self.node(id);
        let s = n.child_start as usize;
        &self.edges[s..s + n.child_len as usize]
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Keep a subtree that several parents share under its first parent only, if it is larger than
    /// `limit` nodes. The other parents get an `opaque` raw leaf.
    ///
    /// The IL is walked as a tree. `match f(match x { .. }) { .. }` tests its subject once per
    /// arm, so without a limit each level of nesting multiplies the work.
    pub fn limit_repeated_subtrees(&mut self, root: NodeId, limit: u32, opaque: Symbol) {
        let count = root.0 as usize + 1;
        let mut reachable = vec![false; count];
        reachable[root.0 as usize] = true;
        // `add` takes existing nodes, so a child always has a smaller id than its parent.
        for id in (0..count).rev() {
            if reachable[id] {
                for child in self.children(NodeId(id as u32)) {
                    reachable[child.0 as usize] = true;
                }
            }
        }
        let mut sizes = vec![1u32; count];
        let mut has_parent = vec![false; count];
        for id in (0..count).filter(|&id| reachable[id]) {
            let start = self.nodes[id].child_start as usize;
            for edge in start..start + self.nodes[id].child_len as usize {
                let child = self.edges[edge].0 as usize;
                if has_parent[child] && sizes[child] > limit {
                    let span = self.nodes[child].span;
                    self.edges[edge] = self.add(NodeKind::Raw, Payload::Name(opaque), span, &[]);
                    sizes[id] = sizes[id].saturating_add(1);
                } else {
                    has_parent[child] = true;
                    sizes[id] = sizes[id].saturating_add(sizes[child]);
                }
            }
        }
    }

    pub fn finish(
        self,
        root: NodeId,
        meta: FileMeta,
        units: Vec<Unit>,
        cid_names: Vec<Symbol>,
    ) -> Il {
        Il::from_parts(
            self.nodes, self.edges, root, self.file, meta, units, cid_names,
        )
    }
}
