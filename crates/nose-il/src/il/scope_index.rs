mod nested;

use super::Il;
use crate::ident::is_js_identifier_continue;
use crate::intern::{Interner, Symbol};
use crate::node::{LoopKind, NodeId, NodeKind, Payload};
use crate::span::FileId;
use nested::NestedScopes;
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

fn is_foreach(payload: Payload) -> bool {
    matches!(payload, Payload::Loop(LoopKind::ForEach))
}

/// What each scope binds itself, by the id of the scope.
#[derive(Debug, Default)]
pub(super) struct ScopeBindingIndex(HashMap<(u32, Binder), Binding>);

/// A variable before or after its name became a canonical id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Binder {
    Name(Symbol),
    Cid(u32),
}

/// How a scope binds one variable.
#[derive(Clone, Copy, Debug, Default)]
struct Binding {
    params: u32,
    /// By an assignment, a pattern or a loop.
    written: bool,
}

impl ScopeBindingIndex {
    fn record_param(&mut self, scope: NodeId, payload: Payload) {
        let binder = match payload {
            Payload::Name(name) => Binder::Name(name),
            Payload::Cid(cid) => Binder::Cid(cid),
            _ => return,
        };
        self.0.entry((scope.0, binder)).or_default().params += 1;
    }

    fn record_target(&mut self, il: &Il, scope: NodeId, target: NodeId) {
        let binder = match (il.kind(target), il.node(target).payload) {
            (NodeKind::Var, Payload::Name(name)) => Binder::Name(name),
            (NodeKind::Var, Payload::Cid(cid)) => Binder::Cid(cid),
            (NodeKind::Seq, _) => {
                for &child in il.children(target) {
                    self.record_target(il, scope, child);
                }
                return;
            }
            _ => return,
        };
        self.0.entry((scope.0, binder)).or_default().written = true;
    }
}

/// Assignments by the scope around them (0 = module level) and the name of their target.
pub(super) type AssignNameIndex = HashMap<(u32, Option<Symbol>), Vec<NodeId>>;

/// The distinct names one file defines (see [`Il::defined_names`]).
#[derive(Debug, Default)]
pub struct DefinedNames {
    all: HashSet<Symbol>,
    patterns: Vec<Symbol>,
}

impl DefinedNames {
    pub fn contains(&self, name: Symbol) -> bool {
        self.all.contains(&name)
    }

    /// Names that are not one plain identifier, such as a destructuring pattern kept as text.
    pub fn patterns(&self) -> &[Symbol] {
        &self.patterns
    }
}

impl Il {
    /// The nearest enclosing `Func`/`Lambda` scope of `node` by source span: the
    /// smallest-width scope whose span contains the node's span, ties broken by
    /// the lowest scope id. Computed for the whole arena on first use and cached —
    /// the per-query linear pass this replaces was O(nodes) *per call, which went
    /// quadratic on minified-bundle-sized inputs.
    pub fn nearest_scope(&self, node: NodeId) -> Option<NodeId> {
        let index = self.scope_index.get_or_init(|| self.build_scope_index());
        index.get(node.0 as usize).copied().flatten()
    }

    /// The next enclosing `Func`/`Lambda` scope outside `scope`.
    ///
    /// Source scopes are lexical (nested or disjoint), so a per-file interval
    /// stack builds this index in O(scopes log scopes). Equal-span scopes retain
    /// the same `(width, id)` order as [`Il::nearest_scope`]. Malformed crossing
    /// intervals are not treated as ancestors, which keeps proof consumers
    /// fail-closed instead of borrowing parameters from a sibling scope.
    pub fn parent_scope(&self, scope: NodeId) -> Option<NodeId> {
        let index = self
            .scope_parent_index
            .get_or_init(|| self.build_scope_parent_index());
        index.get(scope.0 as usize).copied().flatten()
    }

    /// `Assign` node ids whose [`Il::nearest_scope`] is `scope` (`None` =
    /// module level), in arena order. Backed by a lazy index: binding-LHS
    /// resolution filters assignments by scope per reference, which was a
    /// whole-arena pass per query before.
    pub fn assigns_in_scope(&self, scope: Option<NodeId>) -> &[NodeId] {
        let index = self.assign_scope_index.get_or_init(|| {
            let mut by_scope: HashMap<u32, Vec<NodeId>> = HashMap::default();
            for (idx, node) in self.nodes.iter().enumerate() {
                if node.kind != NodeKind::Assign {
                    continue;
                }
                let id = NodeId(idx as u32);
                let key = self.nearest_scope(id).map_or(0, |scope| scope.0 + 1);
                by_scope.entry(key).or_default().push(id);
            }
            by_scope
        });
        let key = scope.map_or(0, |scope| scope.0 + 1);
        index
            .get(&key)
            .map(|ids| ids.as_slice())
            .unwrap_or_default()
    }

    /// The assignments of [`Il::assigns_in_scope`] whose target may be the variable `name`: those
    /// to a variable of that name, and those to a target without a name.
    pub fn assigns_binding_name(
        &self,
        scope: Option<NodeId>,
        name: Option<Symbol>,
    ) -> impl Iterator<Item = NodeId> + '_ {
        let index = self.assign_name_index.get_or_init(|| {
            let mut by_name = AssignNameIndex::default();
            for (idx, node) in self.nodes.iter().enumerate() {
                if node.kind != NodeKind::Assign {
                    continue;
                }
                let id = NodeId(idx as u32);
                let scope = self.nearest_scope(id).map_or(0, |scope| scope.0 + 1);
                let target = self.children(id).first();
                let name = target.and_then(|&target| self.var_binding_name(target));
                by_name.entry((scope, name)).or_default().push(id);
            }
            by_name
        });
        let scope = scope.map_or(0, |scope| scope.0 + 1);
        let of = move |name| index.get(&(scope, name)).into_iter().flatten().copied();
        of(name).chain(
            name.and_then(|_| index.get(&(scope, None)))
                .into_iter()
                .flatten()
                .copied(),
        )
    }

    /// `Param` nodes carrying `Payload::Cid(cid)`, in arena order.
    ///
    /// Most references resolve through their cached lexical scope chain. This
    /// index supports zero-width synthetic IL whose spans intentionally encode
    /// no containment, without restoring the old per-reference arena scan.
    pub fn params_with_cid(&self, cid: u32) -> impl Iterator<Item = NodeId> + '_ {
        let index = self.param_cid_index.get_or_init(|| {
            let mut by_cid: HashMap<u32, Vec<NodeId>> = HashMap::default();
            for (idx, node) in self.nodes.iter().enumerate() {
                if node.kind == NodeKind::Param {
                    if let Payload::Cid(cid) = node.payload {
                        by_cid.entry(cid).or_default().push(NodeId(idx as u32));
                    }
                }
            }
            by_cid
        });
        index
            .get(&cid)
            .map(|params| params.as_slice())
            .unwrap_or_default()
            .iter()
            .copied()
    }

    /// Names that `file` defines anywhere: unit names plus the names carried by modules,
    /// blocks, parameters and assignment targets. Shadowing checks ask this once per call
    /// site, so walking the arena or every name each time is quadratic in file size.
    pub fn defined_names(&self, interner: &Interner, file: FileId) -> Option<&DefinedNames> {
        self.defined_name_index
            .get_or_init(|| self.build_defined_name_index(interner))
            .get(&file.0)
    }

    fn build_defined_name_index(&self, interner: &Interner) -> HashMap<u32, DefinedNames> {
        let name_of = |node: NodeId| match self.node(node).payload {
            Payload::Name(symbol) => Some(symbol),
            Payload::Cid(cid) => self.cid_names.get(cid as usize).copied(),
            _ => None,
        };
        let units = self
            .units
            .iter()
            .filter_map(|unit| Some((self.node(unit.root).span.file, unit.name?)));
        let nodes = self.nodes.iter().enumerate().filter_map(|(idx, node)| {
            let id = NodeId(idx as u32);
            let binder = match node.kind {
                NodeKind::Module | NodeKind::Block | NodeKind::Param => id,
                NodeKind::Assign => self.children(id).first().copied()?,
                _ => return None,
            };
            Some((node.span.file, name_of(binder)?))
        });
        let mut by_file: HashMap<u32, DefinedNames> = HashMap::default();
        for (file, name) in units.chain(nodes) {
            let names = by_file.entry(file.0).or_default();
            if names.all.insert(name)
                && !interner
                    .resolve(name)
                    .chars()
                    .all(is_js_identifier_continue)
            {
                names.patterns.push(name);
            }
        }
        by_file
    }

    /// Whether `scope` binds `name` as a parameter, assignment target, or
    /// foreach-pattern target at its own lexical level.
    pub fn scope_binds_name(&self, scope: NodeId, name: Symbol) -> bool {
        self.scope_binding(scope, Binder::Name(name)).is_some()
    }

    /// Number of pre-alpha `Param` binders named `name` attributed to `scope`.
    /// More than one is ambiguous for parameter-domain/purity lookup.
    pub fn scope_name_param_count(&self, scope: NodeId, name: Symbol) -> usize {
        let binding = self.scope_binding(scope, Binder::Name(name));
        binding.map_or(0, |it| it.params as usize)
    }

    /// Number of post-alpha `Param` binders carrying `cid` in `scope`, including
    /// non-direct catch-style binders. More than one is ambiguous.
    pub fn scope_cid_param_count(&self, scope: NodeId, cid: u32) -> usize {
        let binding = self.scope_binding(scope, Binder::Cid(cid));
        binding.map_or(0, |it| it.params as usize)
    }

    /// Whether `scope` writes `name` through an assignment/destructuring target
    /// or foreach pattern. Parameters alone are not writes.
    pub fn scope_writes_name(&self, scope: NodeId, name: Symbol) -> bool {
        self.scope_binding(scope, Binder::Name(name))
            .is_some_and(|it| it.written)
    }

    /// Canonical-id counterpart of [`Il::scope_writes_name`].
    pub fn scope_writes_cid(&self, scope: NodeId, cid: u32) -> bool {
        self.scope_binding(scope, Binder::Cid(cid))
            .is_some_and(|it| it.written)
    }

    /// Drop payload-dependent local-binder facts after an in-place binding
    /// rewrite such as alpha-renaming. Span/kind indexes remain valid.
    pub fn invalidate_scope_binding_index(&mut self) {
        let _ = self.scope_binding_index.take();
    }

    fn scope_binding(&self, scope: NodeId, binder: Binder) -> Option<&Binding> {
        let index = self
            .scope_binding_index
            .get_or_init(|| self.build_scope_binding_index());
        index.0.get(&(scope.0, binder))
    }

    fn build_scope_binding_index(&self) -> ScopeBindingIndex {
        let mut index = ScopeBindingIndex::default();
        let mut direct_params = HashSet::default();
        let mut reachable = vec![false; self.nodes.len()];
        let mut stack = vec![self.root];
        stack.extend(self.units.iter().map(|unit| unit.root));
        while let Some(node) = stack.pop() {
            let Some(seen) = reachable.get_mut(node.0 as usize) else {
                continue;
            };
            if std::mem::replace(seen, true) {
                continue;
            }
            stack.extend(self.children(node).iter().copied());
        }
        // Function/lambda parameters have an exact structural owner. Prefer
        // that edge over span containment so zero-width/equal-span synthetic IL
        // cannot attribute an outer Func parameter to a lower-id sibling Lambda.
        for (idx, node) in self.nodes.iter().enumerate() {
            if !reachable[idx] || !matches!(node.kind, NodeKind::Func | NodeKind::Lambda) {
                continue;
            }
            let scope = NodeId(idx as u32);
            for &param in self
                .children(scope)
                .iter()
                .filter(|&&child| self.kind(child) == NodeKind::Param)
            {
                direct_params.insert(param);
                index.record_param(scope, self.node(param).payload);
            }
        }
        for (idx, node) in self.nodes.iter().enumerate() {
            if !reachable[idx] {
                continue;
            }
            let id = NodeId(idx as u32);
            match node.kind {
                NodeKind::Param if !direct_params.contains(&id) => {
                    if let Some(scope) = self.nearest_scope(id) {
                        index.record_param(scope, node.payload);
                    }
                }
                NodeKind::Assign | NodeKind::Loop
                    if node.kind == NodeKind::Assign || is_foreach(node.payload) =>
                {
                    if let Some((&target, scope)) =
                        self.children(id).first().zip(self.nearest_scope(id))
                    {
                        index.record_target(self, scope, target);
                    }
                }
                _ => {}
            }
        }
        index
    }

    fn build_scope_index(&self) -> Vec<Option<NodeId>> {
        let scopes = self.nodes.iter().enumerate();
        let scopes = scopes.filter(|(_, it)| matches!(it.kind, NodeKind::Func | NodeKind::Lambda));
        let scopes = NestedScopes::new(scopes.map(|(at, it)| (it.span, NodeId(at as u32))));
        let mut near = 0;
        let nodes = self.nodes.iter();
        nodes
            .map(|node| scopes.nearest(node.span, &mut near))
            .collect()
    }

    fn build_scope_parent_index(&self) -> Vec<Option<NodeId>> {
        let mut parent_by_scope = vec![None; self.nodes.len()];
        let mut scopes: Vec<NodeId> = self
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| matches!(node.kind, NodeKind::Func | NodeKind::Lambda))
            .map(|(idx, _)| NodeId(idx as u32))
            .collect();
        scopes.sort_unstable_by_key(|&scope| {
            let span = self.node(scope).span;
            (
                span.file.0,
                span.start_byte,
                std::cmp::Reverse(span.end_byte),
                scope.0,
            )
        });

        let mut stack: Vec<NodeId> = Vec::new();
        let mut cursor = 0;
        while cursor < scopes.len() {
            let first = scopes[cursor];
            let span = self.node(first).span;
            if stack
                .last()
                .is_some_and(|&scope| self.node(scope).span.file != span.file)
            {
                stack.clear();
            }
            while stack
                .last()
                .is_some_and(|&scope| !self.node(scope).span.contains(span))
            {
                stack.pop();
            }

            let mut end = cursor + 1;
            while end < scopes.len() && self.node(scopes[end]).span == span {
                end += 1;
            }
            for pair in scopes[cursor..end].windows(2) {
                parent_by_scope[pair[0].0 as usize] = Some(pair[1]);
            }
            parent_by_scope[scopes[end - 1].0 as usize] = stack.last().copied();

            // The lowest-id equal-span scope is the nearest one under the
            // established `(width, id)` preference. Its parent chain links the
            // remainder of the equal-span group before the lexical parent.
            stack.push(first);
            cursor = end;
        }
        parent_by_scope
    }
}
