use crate::intern::{Interner, Symbol};
use crate::node::{
    EvidenceAnchor, EvidenceEmitter, EvidenceId, EvidenceKind, EvidenceProvenance, EvidenceRecord,
    EvidenceStatus, Node, NodeId, NodeKind, Payload,
};
use crate::sexpr;
use crate::span::{FileId, FileMeta, Span};
use crate::unit::Unit;
use serde::{Deserialize, Serialize};

mod evidence_index;
mod waiting;
mod walk;
use evidence_index::EvidenceIndex;
mod evidence_edit;
pub use evidence_edit::EvidenceEdit;
mod parent_index;
mod scope_index;

/// One lowered source file. `nodes` is the arena; child links live out-of-line in
/// `edges` so each [`Node`] stays small. `file == ` this file's index in the
/// owning [`crate::Corpus`].
#[derive(Debug, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Il {
    contents: IlContents,
    #[serde(skip)]
    pub source: Option<std::sync::Arc<crate::SourceDocument>>,
    /// Lazy whole-arena nearest-enclosing-scope index (see [`Il::nearest_scope`]).
    /// Never serialized; recomputed on first use after any mutable arena access.
    #[serde(skip)]
    scope_index: std::sync::OnceLock<Vec<Option<NodeId>>>,
    /// Lazy nearest-scope → next enclosing scope index (see
    /// [`Il::parent_scope`]). This lets consumers walk captured-parameter
    /// scopes without repeating a whole-arena span scan for every reference.
    #[serde(skip)]
    scope_parent_index: std::sync::OnceLock<Vec<Option<NodeId>>>,
    #[serde(skip)]
    unique_parent_index: std::sync::OnceLock<Vec<Option<NodeId>>>,
    /// Lazy byte-span → node-ids index (see [`Il::nodes_spanning`]).
    #[serde(skip)]
    span_index: std::sync::OnceLock<rustc_hash::FxHashMap<(u32, u32), Vec<u32>>>,
    /// Lazy nearest-scope → assign-node-ids index (see [`Il::assigns_in_scope`]).
    /// Keyed by the scope's node id (+1, with `0` for module level), each bucket
    /// in arena order. Invalidated alongside `scope_index`.
    #[serde(skip)]
    assign_scope_index: std::sync::OnceLock<rustc_hash::FxHashMap<u32, Vec<NodeId>>>,
    /// The same by the name of the target (see [`Il::assigns_binding_name`]).
    #[serde(skip)]
    assign_name_index: std::sync::OnceLock<scope_index::AssignNameIndex>,
    /// Lazy canonical-id → parameter-node index (see [`Il::params_with_cid`]).
    /// Used by the synthetic/no-source-scope fallback without a per-reference
    /// arena walk.
    #[serde(skip)]
    param_cid_index: std::sync::OnceLock<rustc_hash::FxHashMap<u32, Vec<NodeId>>>,
    /// Lazy per-scope local-binder index (params plus assignment/foreach
    /// targets). Keeps pre-alpha shadow checks and post-alpha reassignment checks
    /// complete without per-reference subtree walks.
    #[serde(skip)]
    scope_binding_index: std::sync::OnceLock<scope_index::ScopeBindingIndex>,
    /// Lazy file → defined names index (see [`Il::defined_names`]).
    #[serde(skip)]
    defined_name_index: std::sync::OnceLock<rustc_hash::FxHashMap<u32, scope_index::DefinedNames>>,
    /// Lazy evidence lookup index (see [`Il::evidence_anchored_at`]). Appends to
    /// `evidence` through `push_evidence` are picked up incrementally; editing
    /// existing records invalidates the index automatically. Never serialized.
    #[serde(skip)]
    evidence_index: std::sync::RwLock<Option<EvidenceIndex>>,
}

/// Arena contents. Mutable access through [`Il`] invalidates all derived indexes.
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
}

impl std::ops::Deref for Il {
    type Target = IlContents;
    fn deref(&self) -> &Self::Target {
        &self.contents
    }
}

impl std::ops::DerefMut for Il {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.edit()
    }
}

impl Clone for Il {
    fn clone(&self) -> Self {
        Il {
            contents: self.contents.clone(),
            source: self.source.clone(),
            // Caches are cheap to recompute and a clone is usually about to be
            // mutated — start fresh.
            scope_index: std::sync::OnceLock::new(),
            scope_parent_index: std::sync::OnceLock::new(),
            unique_parent_index: std::sync::OnceLock::new(),
            span_index: std::sync::OnceLock::new(),
            assign_scope_index: std::sync::OnceLock::new(),
            assign_name_index: std::sync::OnceLock::new(),
            param_cid_index: std::sync::OnceLock::new(),
            scope_binding_index: std::sync::OnceLock::new(),
            defined_name_index: std::sync::OnceLock::new(),
            evidence_index: std::sync::RwLock::new(None),
        }
    }
}

impl Il {
    pub(crate) fn from_parts(
        nodes: Vec<Node>,
        edges: Vec<NodeId>,
        root: NodeId,
        file: FileId,
        meta: FileMeta,
        units: Vec<Unit>,
        cid_names: Vec<Symbol>,
    ) -> Self {
        Self {
            source: None,
            contents: IlContents {
                nodes,
                edges,
                root,
                file,
                meta,
                units,
                cid_names,
                suppressed: Vec::new(),
                evidence: Vec::new(),
                unread: Vec::new(),
                global_names: Vec::new(),
                name_scopes: Vec::new(),
            },
            scope_index: std::sync::OnceLock::new(),
            scope_parent_index: std::sync::OnceLock::new(),
            unique_parent_index: std::sync::OnceLock::new(),
            span_index: std::sync::OnceLock::new(),
            assign_scope_index: std::sync::OnceLock::new(),
            assign_name_index: std::sync::OnceLock::new(),
            param_cid_index: std::sync::OnceLock::new(),
            scope_binding_index: std::sync::OnceLock::new(),
            defined_name_index: std::sync::OnceLock::new(),
            evidence_index: std::sync::RwLock::new(None),
        }
    }

    /// Invalidate derived indexes before changing arena contents.
    /// Rust's exclusive borrow prevents queries while an edit is outstanding.
    /// Ordinary mutable field access also calls this boundary through `DerefMut`.
    pub fn edit(&mut self) -> &mut IlContents {
        self.scope_index.take();
        self.scope_parent_index.take();
        self.unique_parent_index.take();
        self.span_index.take();
        self.assign_scope_index.take();
        self.assign_name_index.take();
        self.param_cid_index.take();
        self.scope_binding_index.take();
        self.defined_name_index.take();
        self.invalidate_evidence_index();
        &mut self.contents
    }

    /// Edit evidence without invalidating unrelated arena indexes.
    pub fn evidence_mut(&mut self) -> &mut Vec<EvidenceRecord> {
        self.invalidate_evidence_index();
        &mut self.contents.evidence
    }

    /// Edit one record without rebuilding lookups when its id and anchor stay
    /// unchanged. Prefer this for status, provenance, and dependency updates.
    pub fn evidence_record_mut(&mut self, index: usize) -> EvidenceEdit<'_> {
        EvidenceEdit::new(
            &mut self.contents.evidence[index],
            self.evidence_index
                .get_mut()
                .expect("evidence index lock poisoned"),
        )
    }

    /// Append a record while preserving the incrementally extended evidence index.
    pub fn push_evidence(&mut self, record: EvidenceRecord) {
        self.contents.evidence.push(record);
    }

    /// Take over what `old`, whose arena this one replaces, knows about the source, with the
    /// lookups for its evidence.
    pub fn take_over(&mut self, old: Il) {
        let known = old.contents;
        self.evidence_index = old.evidence_index;
        self.contents.evidence = known.evidence;
        self.contents.unread = known.unread;
        self.contents.global_names = known.global_names;
        self.contents.name_scopes = known.name_scopes;
        self.contents.cid_names = known.cid_names;
    }

    pub fn into_contents(self) -> IlContents {
        self.contents
    }

    #[inline]
    pub fn node(&self, id: NodeId) -> &Node {
        self.contents.node(id)
    }

    #[inline]
    pub fn kind(&self, id: NodeId) -> NodeKind {
        self.contents.kind(id)
    }

    #[inline]
    pub fn children(&self, id: NodeId) -> &[NodeId] {
        self.contents.children(id)
    }

    #[inline]
    pub fn var_name(&self, id: NodeId) -> Option<Symbol> {
        match (self.kind(id), self.node(id).payload) {
            (NodeKind::Var, Payload::Name(name)) => Some(name),
            _ => None,
        }
    }

    #[inline]
    pub fn var_cid(&self, id: NodeId) -> Option<u32> {
        match (self.kind(id), self.node(id).payload) {
            (NodeKind::Var, Payload::Cid(cid)) => Some(cid),
            _ => None,
        }
    }

    /// The bound name symbol of a `Var` node, resolving a `Payload::Cid` through
    /// `cid_names`. Unlike [`Self::var_name`] (which matches `Payload::Name` only), this
    /// is the full Var-name lookup several passes need; `None` for a non-`Var` node.
    #[inline]
    pub fn var_binding_name(&self, id: NodeId) -> Option<Symbol> {
        match (self.kind(id), self.node(id).payload) {
            (NodeKind::Var, Payload::Name(name)) => Some(name),
            (NodeKind::Var, Payload::Cid(cid)) => self.cid_names.get(cid as usize).copied(),
            _ => None,
        }
    }

    #[inline]
    pub fn assignment_parts(&self, id: NodeId) -> Option<(NodeId, NodeId)> {
        if self.kind(id) != NodeKind::Assign {
            return None;
        }
        let [lhs, rhs] = self.children(id) else {
            return None;
        };
        Some((*lhs, *rhs))
    }

    #[inline]
    pub fn assignment_var_parts(&self, id: NodeId) -> Option<(NodeId, NodeId)> {
        let (lhs, rhs) = self.assignment_parts(id)?;
        (self.kind(lhs) == NodeKind::Var).then_some((lhs, rhs))
    }

    pub fn span_inside_local_scope(&self, span: Span) -> bool {
        let whole = self.statement_of_many(span);
        self.nodes.iter().enumerate().any(|(at, node)| {
            Some(NodeId(at as u32)) != whole
                && matches!(
                    node.kind,
                    NodeKind::Block | NodeKind::Func | NodeKind::Lambda
                )
                && node.span.file == span.file
                && node.span.start_byte <= span.start_byte
                && span.end_byte <= node.span.end_byte
                && (node.span.start_byte < span.start_byte || span.end_byte < node.span.end_byte)
        })
    }

    /// The block at the top of the file that stands for one statement with several assignments
    /// around `span`, such as `from a import b, c`.
    fn statement_of_many(&self, span: Span) -> Option<NodeId> {
        // Rust lowers it to a sequence, so a block there is one of its own.
        if self.meta.lang == crate::Lang::Rust {
            return None;
        }
        let mut statements = self.children(self.root).iter().copied();
        statements.find(|&block| {
            let around = self.node(block).span;
            let assigns = |&kid: &NodeId| self.kind(kid) == NodeKind::Assign;
            self.kind(block) == NodeKind::Block
                && around.file == span.file
                && around.start_byte <= span.start_byte
                && span.end_byte <= around.end_byte
                && self.children(block).iter().all(assigns)
                && !self.units.iter().any(|unit| unit.root == block)
        })
    }

    pub fn nearest_module_scope_containing_span(&self, span: Span) -> Option<NodeId> {
        self.nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| {
                node.kind == NodeKind::Module
                    && node.span.file == span.file
                    && node.span.start_byte <= span.start_byte
                    && span.end_byte <= node.span.end_byte
            })
            .min_by_key(|(_, node)| node.span.end_byte.saturating_sub(node.span.start_byte))
            .map(|(idx, _)| NodeId(idx as u32))
    }

    pub fn find_or_push_builtin_evidence(
        &mut self,
        anchor: EvidenceAnchor,
        kind: EvidenceKind,
        pack_id: &str,
        rule: &str,
        dependencies: Vec<EvidenceId>,
    ) -> EvidenceId {
        let provenance = EvidenceProvenance::builtin(pack_id, rule);
        self.find_or_push_builtin_evidence_with_provenance(anchor, kind, provenance, dependencies)
    }

    pub fn find_or_push_builtin_evidence_with_provenance(
        &mut self,
        anchor: EvidenceAnchor,
        kind: EvidenceKind,
        provenance: EvidenceProvenance,
        dependencies: Vec<EvidenceId>,
    ) -> EvidenceId {
        let provenance = EvidenceProvenance {
            emitter: EvidenceEmitter::Builtin,
            pack_hash: provenance.pack_hash,
            rule_hash: provenance.rule_hash,
        };
        // Index-backed dedup: only records anchored at this exact span can match,
        // so the previous whole-`evidence` pass (quadratic over an emit-heavy
        // pass) narrows to one bucket.
        if let Some(id) = self.evidence_anchored_at(anchor.span()).find_map(|record| {
            (record.anchor == anchor
                && record.kind == kind
                && record.status == EvidenceStatus::Asserted
                && record.provenance == provenance
                && record.dependencies == dependencies)
                .then_some(record.id)
        }) {
            return id;
        }
        let id = EvidenceId(self.evidence.len() as u32);
        self.contents.evidence.push(EvidenceRecord::new(
            id,
            anchor,
            kind,
            provenance,
            dependencies,
            EvidenceStatus::Asserted,
        ));
        id
    }

    pub fn find_or_push_first_party_evidence(
        &mut self,
        anchor: EvidenceAnchor,
        kind: EvidenceKind,
        pack_id: &str,
        rule: &str,
        dependencies: Vec<EvidenceId>,
    ) -> EvidenceId {
        self.find_or_push_builtin_evidence(anchor, kind, pack_id, rule, dependencies)
    }

    pub fn find_or_push_first_party_evidence_with_provenance(
        &mut self,
        anchor: EvidenceAnchor,
        kind: EvidenceKind,
        provenance: EvidenceProvenance,
        dependencies: Vec<EvidenceId>,
    ) -> EvidenceId {
        self.find_or_push_builtin_evidence_with_provenance(anchor, kind, provenance, dependencies)
    }

    #[inline]
    pub fn evidence_record_by_id(&self, id: EvidenceId) -> Option<&EvidenceRecord> {
        self.evidence
            .get(id.0 as usize)
            .filter(|record| record.id == id)
            .or_else(|| self.evidence.iter().find(|record| record.id == id))
    }

    /// Whether every dependency of `record` (transitively) resolves and is
    /// `Asserted`. Id resolution goes through the lazy evidence index — the
    /// previous per-call resolution was a top hot spot on evidence-dense
    /// minified inputs.
    pub fn evidence_dependencies_asserted(&self, record: &EvidenceRecord) -> bool {
        if record.dependencies.is_empty() {
            return true;
        }
        self.with_evidence_index(|index| index.deps_walk(&self.evidence, &record.dependencies))
    }

    /// Evidence records whose anchor sits exactly at `span` (all anchor kinds
    /// match by exact span equality). Backed by the lazy evidence index, so a
    /// caller no longer pays a full `evidence` pass per query.
    pub fn evidence_anchored_at(&self, span: Span) -> impl Iterator<Item = &EvidenceRecord> {
        self.with_evidence_index(|index| index.at_span(span))
            .into_ids()
            .map(move |idx| &self.evidence[idx as usize])
    }

    /// Node ids whose span covers exactly these bytes (callers still compare
    /// full [`Span`]/kind/payload as needed), in arena order. Replaces
    /// whole-arena passes for span-keyed lookups — those were quadratic when a
    /// consumer queried per node. Backed by a lazy index under the arena
    /// immutability discipline (see the `span_index` field).
    pub fn nodes_spanning(&self, span: Span) -> impl Iterator<Item = NodeId> + '_ {
        let index = self.span_index.get_or_init(|| {
            let mut by_bytes: rustc_hash::FxHashMap<(u32, u32), Vec<u32>> =
                rustc_hash::FxHashMap::default();
            for (idx, node) in self.nodes.iter().enumerate() {
                by_bytes
                    .entry((node.span.start_byte, node.span.end_byte))
                    .or_default()
                    .push(idx as u32);
            }
            by_bytes
        });
        index
            .get(&(span.start_byte, span.end_byte))
            .map(|ids| ids.as_slice())
            .unwrap_or_default()
            .iter()
            .map(|&idx| NodeId(idx))
    }

    /// Indices into [`IlContents::evidence`] for records whose anchor sits exactly at
    /// `span`, in evidence order — the mutating sibling of
    /// [`Il::evidence_anchored_at`] (returning indices lets a caller re-borrow
    /// `evidence` mutably while walking the bucket).
    pub fn evidence_indices_anchored_at(&self, span: Span) -> Vec<u32> {
        let records = self.with_evidence_index(|index| index.at_span(span));
        records.into_ids().collect()
    }

    /// Evidence records with an [`EvidenceAnchor::Binding`] anchor carrying this
    /// `local_hash`, in evidence order. Binding anchors are matched by hash (not
    /// span) by their consumers, so they get a dedicated index bucket.
    pub fn evidence_binding_anchored(
        &self,
        local_hash: u64,
    ) -> impl Iterator<Item = &EvidenceRecord> {
        let indices = self.with_evidence_index(|index| {
            index
                .by_binding_hash
                .get(&local_hash)
                .cloned()
                .unwrap_or_default()
        });
        indices
            .into_iter()
            .map(move |idx| &self.evidence[idx as usize])
    }

    /// Drop the lazy evidence index. Appends are picked up automatically,
    /// removals trigger a rebuild, and `status`/`dependencies` are read live —
    /// call this only after rewriting a record's `anchor` or `id` in place.
    pub fn invalidate_evidence_index(&mut self) {
        *self
            .evidence_index
            .write()
            .expect("evidence index lock poisoned") = None;
    }

    fn with_evidence_index<T>(&self, read: impl FnOnce(&EvidenceIndex) -> T) -> T {
        {
            let guard = self
                .evidence_index
                .read()
                .expect("evidence index lock poisoned");
            if let Some(index) = guard.as_ref() {
                if index.indexed_len == self.evidence.len() && index.prefix_intact(&self.evidence) {
                    return read(index);
                }
            }
        }
        let mut guard = self
            .evidence_index
            .write()
            .expect("evidence index lock poisoned");
        let index = guard.get_or_insert_with(EvidenceIndex::default);
        if index.indexed_len > self.evidence.len() || !index.prefix_intact(&self.evidence) {
            // Records were removed or the prefix was rewritten (e.g. a `retain`
            // or `clear` + re-push); indices are stale — rebuild.
            *index = EvidenceIndex::default();
        }
        if index.indexed_len != self.evidence.len() {
            index.extend_from(&self.evidence);
        }
        read(index)
    }

    /// Render a subtree as an s-expression (used by `nose il --format sexpr`).
    pub fn to_sexpr(&self, root: NodeId, interner: &Interner) -> String {
        sexpr::to_sexpr(self, root, interner)
    }

    /// Structural verifier for the arena — the IL analogue of a compiler's IR
    /// validator (LLVM's `verify`, rustc's MIR validator). Every frontend and
    /// normalization pass must produce IL satisfying these invariants; a violation
    /// means an arena-construction bug, not bad input. Cheap and O(n), so it runs
    /// under `debug_assert!` after normalization and in the test harness.
    ///
    /// Returns `Err` with the first violation found.
    pub fn validate(&self) -> Result<(), String> {
        let n = self.nodes.len();
        let edges = self.edges.len();
        if (self.root.0 as usize) >= n {
            return Err(format!("root {} out of bounds (nodes: {n})", self.root.0));
        }
        for (i, node) in self.nodes.iter().enumerate() {
            let start = node.child_start as usize;
            let end = start + node.child_len as usize;
            if end > edges {
                return Err(format!(
                    "node {i} child range {start}..{end} exceeds edge arena (len {edges})"
                ));
            }
            let s = node.span;
            if s.start_byte > s.end_byte || s.start_line > s.end_line {
                return Err(format!("node {i} has a reversed span ({s:?})"));
            }
        }
        for (e, child) in self.edges.iter().enumerate() {
            if (child.0 as usize) >= n {
                return Err(format!("edge {e} references node {} >= {n}", child.0));
            }
        }
        for (u, unit) in self.units.iter().enumerate() {
            if (unit.root.0 as usize) >= n {
                return Err(format!("unit {u} root {} out of bounds", unit.root.0));
            }
        }
        Ok(())
    }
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
