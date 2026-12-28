//! What a lowered file consists of, without the indexes that [`Il`](super::Il) derives from it.
use super::Capture;
use crate::intern::Symbol;
use crate::node::{EvidenceRecord, Node, NodeId, NodeKind};
use crate::span::{FileId, FileMeta};
use crate::unit::Unit;
use serde::{Deserialize, Serialize};

/// Arena contents. Mutable access through [`Il`](super::Il) invalidates all derived indexes.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IlContents {
    pub nodes: Vec<Node>,
    pub edges: Vec<NodeId>,
    pub root: NodeId,
    pub file: FileId,
    pub meta: FileMeta,
    pub units: Vec<Unit>,
    /// `cid_names[cid]` is the original identifier name a canonical id came from,
    /// for human-readable reports. Empty before alpha-renaming.
    pub cid_names: Vec<Symbol>,
    /// Byte ranges (start, end) of units dropped by inline `// nose-ignore`. Set at
    /// lowering; consulted by the contiguous channel so suppressed code is excluded
    /// there too (the structural channel excludes it by dropping the unit). Not
    /// preserved across normalization (which rebuilds the arena) — only the raw IL
    /// carries it, which is what the contiguous channel reads.
    #[serde(default)]
    pub suppressed: Vec<(u32, u32)>,
    /// Pack-facing semantic evidence records keyed by stable source anchors.
    /// Source-origin and parameter-domain proof is stored here directly; exact
    /// consumers must not use side-table mirrors as alternate proof channels.
    #[serde(default)]
    pub evidence: Vec<EvidenceRecord>,
    /// Source text no node stands for, in source order. Equal value fingerprints prove equal
    /// behaviour only for units that agree on it.
    #[serde(default)]
    pub unread: Vec<crate::UnreadSource>,
    /// Hashes of the names that the language gives a meaning and the file nowhere another one.
    #[serde(default)]
    pub global_names: Vec<u64>,
    /// What the names of the file stand for, in source order; the first scope is the file.
    #[serde(default)]
    pub name_scopes: Vec<crate::NameScope>,
    /// The variables that inner functions share with outer ones, by the place of the inner one.
    /// Empty before alpha-renaming.
    #[serde(skip)]
    pub captures: Vec<Capture>,
}

/// The parts of [`IlContents`] that no index is made from.
pub struct Remarks<'a> {
    pub suppressed: &'a mut Vec<(u32, u32)>,
    pub unread: &'a mut Vec<crate::UnreadSource>,
    pub global_names: &'a mut Vec<u64>,
    pub name_scopes: &'a mut Vec<crate::NameScope>,
}

impl IlContents {
    #[inline]
    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.0 as usize]
    }

    #[inline]
    pub fn kind(&self, id: NodeId) -> NodeKind {
        self.nodes[id.0 as usize].kind
    }

    /// The child node ids of `id`, in order.
    #[inline]
    pub fn children(&self, id: NodeId) -> &[NodeId] {
        let n = &self.nodes[id.0 as usize];
        let s = n.child_start as usize;
        &self.edges[s..s + n.child_len as usize]
    }
}
