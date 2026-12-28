//! File-level value-graph context and immutable module seeding.

use super::inline::InlineCandidate;
use super::*;
use nose_il::UnitKind;

/// File-level facts that are independent of the unit currently being fingerprinted.
///
/// `units::extract` may fingerprint hundreds of block units from the same large file.
/// Function binding proofs require scanning every function and building a
/// literal-sensitive subtree hash for the whole IL, and opaque raw/lambda values need a
/// structural subtree hash for the same file. Doing either once per unit turns a
/// file-level proof into the dominant cost. This context keeps the reusable proof result
/// and lazily shares structural and literal-sensitive subtree hashes. Each per-unit builder still interns
/// the corresponding lambda values into its own value arena, so value ids never cross
/// builder boundaries.
pub struct ValueFingerprintContext {
    module: ModuleSeedContext,
    function_bindings: Vec<(Symbol, u64, NodeId)>,
    /// Per-file pure-inline candidates (see [`InlineCandidate`]);
    /// shared by every unit builder instead of rebuilding the registry per unit.
    inline_candidates: Vec<InlineCandidate>,
    /// The witness graph deliberately preserves async protocol wrappers, unlike the
    /// normal fingerprint graph. Its inline candidates must therefore be collected
    /// with the same setting. Keep that second registry lazy because most files never
    /// need a change witness.
    witness_inline_candidates: OnceLock<Vec<InlineCandidate>>,
    subtree_hashes: OnceLock<Vec<u64>>,
    valued_subtree_hashes: OnceLock<Vec<u64>>,
}

impl ValueFingerprintContext {
    pub fn new(il: &Il, interner: &Interner) -> Self {
        let module = ModuleSeedContext::new(il, interner);
        let subtree_hashes = OnceLock::new();
        let valued_subtree_hashes = OnceLock::new();
        let (function_bindings, inline_candidates) = {
            let mut b = Builder::new_with_local_scope_nodes(
                il,
                interner,
                Cow::Borrowed(&module.local_scope),
            )
            .with_shared_subtree_hashes(&subtree_hashes, &valued_subtree_hashes);
            b.seed_module_value_bindings_from_context(&module, None);
            (
                b.collect_function_binding_hashes(),
                b.collect_inline_candidates(),
            )
        };
        Self {
            module,
            function_bindings,
            inline_candidates,
            witness_inline_candidates: OnceLock::new(),
            subtree_hashes,
            valued_subtree_hashes,
        }
    }
}

struct ModuleSeedContext {
    local_scope: Vec<bool>,
    top_level: Vec<NodeId>,
    assignment_counts: FxHashMap<Symbol, usize>,
    assignment_deps: FxHashMap<Symbol, FxHashSet<Symbol>>,
    mutated_bindings: FxHashSet<Symbol>,
    unit_symbols: FxHashSet<Symbol>,
    subtree_symbols: Vec<OnceLock<Vec<Symbol>>>,
}

impl ModuleSeedContext {
    fn new(il: &Il, interner: &Interner) -> Self {
        let local_scope = local_scope_nodes(il);
        let top_level = top_level_statements_for(il);
        let is_top_level = top_level_node_bitmap(il, &top_level);
        let assignment_counts = assignment_name_counts(&top_level, |statement| {
            module_seed_assignment_name(il, statement, &local_scope)
        });
        let mut assignment_deps: FxHashMap<Symbol, FxHashSet<Symbol>> = FxHashMap::default();
        for &stmt in &top_level {
            let Some(name) = module_seed_assignment_name(il, stmt, &local_scope) else {
                continue;
            };
            if let Some(&rhs) = il.children(stmt).get(1) {
                let nodes = il.below(rhs);
                let deps = nodes.filter_map(|node| node_symbol_in_scope(il, node, &local_scope));
                assignment_deps.insert(name, deps.collect());
            }
        }

        let unit_symbols: FxHashSet<Symbol> =
            il.units.iter().filter_map(|unit| unit.name).collect();
        let candidate_names = unique_non_unit_assignment_names(il, &assignment_counts);
        let direct_definitions: FxHashSet<NodeId> = top_level
            .iter()
            .copied()
            .filter(|&stmt| module_seed_assignment_name(il, stmt, &local_scope).is_some())
            .collect();
        let mutated_bindings = collect_module_mutations_in_scope_with_direct_definitions(
            il,
            interner,
            &candidate_names,
            &is_top_level,
            &local_scope,
            &direct_definitions,
        );
        let subtree_symbols = (0..il.nodes.len()).map(|_| OnceLock::new()).collect();

        Self {
            local_scope,
            top_level,
            assignment_counts,
            assignment_deps,
            mutated_bindings,
            unit_symbols,
            subtree_symbols,
        }
    }

    fn required_bindings_for(&self, il: &Il, root: NodeId) -> FxHashSet<Symbol> {
        let mut required = FxHashSet::default();
        required.extend(self.symbols_in_subtree(il, root).iter().copied());
        let mut stack: Vec<Symbol> = required.iter().copied().collect();
        while let Some(name) = stack.pop() {
            let Some(deps) = self.assignment_deps.get(&name) else {
                continue;
            };
            for &dep in deps {
                if self.assignment_counts.contains_key(&dep) && required.insert(dep) {
                    stack.push(dep);
                }
            }
        }
        required
    }

    fn symbols_in_subtree(&self, il: &Il, node: NodeId) -> &[Symbol] {
        self.subtree_symbols
            .get(node.0 as usize)
            .map(|slot| slot.get_or_init(|| self.collect_symbols_in_subtree(il, node)))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    fn collect_symbols_in_subtree(&self, il: &Il, node: NodeId) -> Vec<Symbol> {
        let mut symbols = Vec::new();
        let mut stack = vec![node];
        while let Some(node) = stack.pop() {
            // What is known below a node saves the walk there.
            if let Some(known) = self.subtree_symbols[node.0 as usize].get() {
                symbols.extend_from_slice(known);
                continue;
            }
            symbols.extend(node_symbol_in_scope(il, node, &self.local_scope));
            stack.extend(il.children(node));
        }
        symbols.sort_unstable();
        symbols.dedup();
        symbols
    }
}

fn module_seed_assignment_name(il: &Il, stmt: NodeId, local_scope: &[bool]) -> Option<Symbol> {
    assignment_name_in_scope(il, stmt, local_scope)
        .or_else(|| evidence_backed_raw_assignment_name(il, stmt))
}

fn evidence_backed_raw_assignment_name(il: &Il, stmt: NodeId) -> Option<Symbol> {
    let (lhs, rhs) = il.assignment_var_parts(stmt)?;
    let symbol = il.var_name(lhs)?;
    if import_fact_evidence_rhs(il, rhs).is_some()
        || imported_literal_producer_evidence_for_node(il, rhs)
    {
        Some(symbol)
    } else {
        None
    }
}

impl ValueFingerprintContext {
    pub(super) fn inline_candidates(
        &self,
        il: &Il,
        interner: &Interner,
        await_transparent: bool,
    ) -> &[InlineCandidate] {
        if await_transparent {
            return &self.inline_candidates;
        }
        self.witness_inline_candidates.get_or_init(|| {
            let mut b = Builder::new_with_local_scope_nodes(
                il,
                interner,
                Cow::Borrowed(&self.module.local_scope),
            )
            .with_shared_subtree_hashes(&self.subtree_hashes, &self.valued_subtree_hashes);
            b.await_transparent = false;
            b.seed_module_value_bindings_from_context(&self.module, None);
            b.collect_inline_candidates()
        })
    }
}

impl<'a> Builder<'a> {
    pub(super) fn for_context(
        il: &'a Il,
        interner: &'a Interner,
        context: Option<&'a ValueFingerprintContext>,
    ) -> Self {
        match context {
            Some(context) => Self::new_with_context(il, interner, context),
            None => Self::new(il, interner),
        }
    }

    pub(super) fn new_with_context(
        il: &'a Il,
        interner: &'a Interner,
        context: &'a ValueFingerprintContext,
    ) -> Self {
        Builder::new_with_local_scope_nodes(
            il,
            interner,
            Cow::Borrowed(&context.module.local_scope),
        )
        .with_shared_subtree_hashes(&context.subtree_hashes, &context.valued_subtree_hashes)
    }

    pub(super) fn with_shared_subtree_hashes(
        mut self,
        hashes: &'a OnceLock<Vec<u64>>,
        valued: &'a OnceLock<Vec<u64>>,
    ) -> Self {
        self.shared_subtree_hashes = Some(hashes);
        self.shared_valued_subtree_hashes = Some(valued);
        self
    }
}

impl<'a> Builder<'a> {
    pub(super) fn seed_immutable_bindings(
        &mut self,
        root: NodeId,
        context: Option<&ValueFingerprintContext>,
    ) {
        if let Some(context) = context {
            if !context.module.assignment_counts.is_empty() {
                if self.await_transparent {
                    let required = context.module.required_bindings_for(self.il, root);
                    self.seed_module_value_bindings_from_context(&context.module, Some(&required));
                } else {
                    // The historical witness build seeded every immutable module value.
                    // Preserve that exported-DAG contract; dependency pruning is a
                    // fingerprint-only optimization until witness equivalence is proved.
                    self.seed_module_value_bindings_from_context(&context.module, None);
                }
            }
        } else {
            self.seed_module_value_bindings();
        }
        if let Some(context) = context {
            self.seed_function_binding_hashes(&context.function_bindings);
        } else {
            self.seed_function_bindings();
        }
    }

    pub(super) fn seed_module_value_bindings(&mut self) {
        let mut counts: FxHashMap<Symbol, usize> = FxHashMap::default();
        for stmt in self.top_level_statements() {
            let Some(name) = self.assignment_name(stmt) else {
                continue;
            };
            *counts.entry(name).or_insert(0) += 1;
        }

        let top_level = self.top_level_statements();
        self.seed_module_value_bindings_from_parts(&top_level, &counts, None, None, None);
    }

    fn seed_module_value_bindings_from_context(
        &mut self,
        context: &ModuleSeedContext,
        required_bindings: Option<&FxHashSet<Symbol>>,
    ) {
        self.seed_module_value_bindings_from_parts(
            &context.top_level,
            &context.assignment_counts,
            Some(&context.mutated_bindings),
            Some(&context.unit_symbols),
            required_bindings,
        );
    }

    fn seed_module_value_bindings_from_parts(
        &mut self,
        top_level: &[NodeId],
        counts: &FxHashMap<Symbol, usize>,
        mutated_bindings: Option<&FxHashSet<Symbol>>,
        unit_symbols: Option<&FxHashSet<Symbol>>,
        required_bindings: Option<&FxHashSet<Symbol>>,
    ) {
        if counts.is_empty() {
            return;
        }
        let mut env: FxHashMap<u32, ValueId> = FxHashMap::default();
        for &stmt in top_level {
            let kids = self.il.children(stmt);
            if kids.len() != 2 {
                continue;
            }
            let Some(name) = self.assignment_name(stmt) else {
                continue;
            };
            if required_bindings.is_some_and(|required| !required.contains(&name)) {
                continue;
            }
            if self.declares_no_value(kids[0], kids[1]) {
                continue;
            }
            let unit_defines_symbol = unit_symbols
                .map(|symbols| symbols.contains(&name))
                .unwrap_or_else(|| self.unit_defines_symbol(name));
            if unit_defines_symbol {
                continue;
            }
            if counts.get(&name).copied().unwrap_or(0) != 1 {
                continue;
            }
            let mutated = mutated_bindings
                .map(|bindings| bindings.contains(&name))
                .unwrap_or_else(|| self.module_binding_mutated(name));
            if mutated {
                continue;
            }
            self.start_outside();
            let value = self.eval(kids[1], &env);
            let binding_domain =
                nose_semantics::domain_evidence_for_binding_lhs(self.il, self.interner, kids[0]);
            let value = if self.immutable_binding_safe(kids[1], &env) {
                value
            } else if binding_domain.is_some_and(|domain| domain.is_map()) {
                let Some(proven) = self.proven_map_value(value) else {
                    continue;
                };
                proven
            } else if binding_domain.is_some_and(|domain| domain.is_collection_or_set()) {
                let Some(proven) = self.proven_collection_value(value) else {
                    continue;
                };
                proven
            } else {
                continue;
            };
            if let Payload::Cid(cid) = self.il.node(kids[0]).payload {
                env.insert(cid, value);
            }
            self.define_outside(name, value, stmt);
        }
    }

    fn top_level_statements(&self) -> Vec<NodeId> {
        top_level_statements_for(self.il)
    }

    fn seed_function_bindings(&mut self) {
        let bindings = self.collect_function_binding_hashes();
        self.seed_function_binding_hashes(&bindings);
    }

    fn collect_function_binding_hashes(&mut self) -> Vec<(Symbol, u64, NodeId)> {
        let mut bindings = Vec::new();
        // Names rebound at module scope (`global name; name = ...`) — not content-keyable
        // for the same reason as decorated defs: the name's runtime value is not its `def`
        // body (#302).
        let rebound = nose_semantics::module_rebound_symbols(self.il, self.interner);
        // Indexed loop: the body needs `&mut self` but never mutates `units`.
        for i in 0..self.il.units.len() {
            let unit = self.il.units[i];
            if !matches!(unit.kind, UnitKind::Function | UnitKind::Method) {
                continue;
            }
            let Some(name) = unit.name else {
                continue;
            };
            // A decorated definition's runtime binding is `decorator(f)` (coevo series 6,
            // S2-A); a `global`-reassigned name binds whatever was last assigned (#302).
            // Neither may be content-keyed (their callers would inherit the wrong body).
            if nose_semantics::decorated_definition_at_node(self.il, unit.root)
                || rebound.contains(&name)
            {
                continue;
            }
            // Content-keyed identity covers both the straight-line binding-safe set and
            // the generalized pure-shape set: a call whose inline attempt fails the
            // runtime fence still falls back to a content hash (never a bare name), so
            // two same-named helpers with different bodies stay distinct.
            if self.function_binding_safe(unit.root, unit.root)
                || self.pure_callable_shape(unit.root)
            {
                let hash = self.valued_subtree_hash(unit.root);
                bindings.push((name, hash, unit.root));
            }
        }
        bindings
    }

    fn seed_function_binding_hashes(&mut self, bindings: &[(Symbol, u64, NodeId)]) {
        for &(name, hash, function) in bindings {
            let value = self.mk(ValOp::Lambda(hash), vec![]);
            self.start_outside();
            self.define_outside(name, value, function);
        }
    }

    fn assignment_name(&self, stmt: NodeId) -> Option<Symbol> {
        module_seed_assignment_name(self.il, stmt, &self.local_scope_nodes)
    }

    pub(super) fn unit_defines_symbol(&self, symbol: Symbol) -> bool {
        self.il
            .units
            .iter()
            .any(|unit| unit.name.is_some_and(|name| name == symbol))
    }

    pub(super) fn module_binding_mutated(&self, name: Symbol) -> bool {
        let top_level = self.top_level_statements();
        crate::module_facts::module_binding_mutated_in_file(
            self.il,
            self.interner,
            name,
            &self.local_scope_nodes,
            &top_level,
        )
    }

    pub(super) fn node_refers_to_cid(&self, node: NodeId, cid: u32) -> bool {
        matches!(self.il.node(node).payload, Payload::Cid(current) if current == cid)
    }

    pub(super) fn node_contains_cid(&self, node: NodeId, cid: u32) -> bool {
        self.node_refers_to_cid(node, cid)
            || self
                .il
                .children(node)
                .iter()
                .any(|&child| self.node_contains_cid(child, cid))
    }

    /// `var first int` names something whose value comes from elsewhere. The frontends fill
    /// the missing value with an empty block, or with a null that covers the name; a null
    /// that somebody wrote starts after it.
    pub(in crate::value_graph) fn declares_no_value(&self, name: NodeId, value: NodeId) -> bool {
        let start = |node: NodeId| self.il.node(node).span.start_byte;
        match self.il.node(value).payload {
            Payload::Lit(LitClass::Null) => start(value) <= start(name),
            _ => self.il.kind(value) == NodeKind::Block && self.il.children(value).is_empty(),
        }
    }

    pub(in crate::value_graph) fn immutable_binding_safe(
        &self,
        node: NodeId,
        env: &FxHashMap<u32, ValueId>,
    ) -> bool {
        match self.il.kind(node) {
            NodeKind::Raw
            | NodeKind::Call
            | NodeKind::HoF
            | NodeKind::Func
            | NodeKind::Lambda
            | NodeKind::Loop
            | NodeKind::Try
            | NodeKind::Throw
            | NodeKind::Assign => false,
            NodeKind::Var => match self.il.node(node).payload {
                Payload::Cid(c) => env.contains_key(&c),
                Payload::Name(s) => self.global_env.contains_key(&s),
                _ => false,
            },
            NodeKind::Lit => matches!(
                self.il.node(node).payload,
                Payload::LitInt(_)
                    | Payload::LitBool(_)
                    | Payload::LitStr(_)
                    | Payload::LitFloat(_)
                    | Payload::Lit(LitClass::Null)
            ),
            _ => self
                .il
                .children(node)
                .iter()
                .all(|&c| self.immutable_binding_safe(c, env)),
        }
    }
}
