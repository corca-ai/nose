use super::*;
use nose_il::{Definition, DefinitionKind};

mod defaults;

pub(crate) struct StrictFacts<'a> {
    immutable_names: FxHashSet<Symbol>,
    /// The value of each other variable of the file that is set once and never changed.
    single_values: FxHashMap<Symbol, NodeId>,
    function_roots: FxHashSet<NodeId>,
    function_spans: FxHashMap<Span, NodeId>,
    decorated_definition_spans: FxHashSet<Span>,
    /// The start of each function whose decorators are part of the comparison.
    known_decorations: FxHashSet<u32>,
    /// The same for decorators that only mean the same to a function in the same scope.
    scoped_decorations: FxHashSet<u32>,
    /// Functions that keep a default value.
    keeping_spans: FxHashSet<Span>,
    pub(crate) protocol: ProtocolWords,
    receiver_domains: ReceiverDomainEvidenceIndex<'a>,
    pub(crate) outer: OuterRecorder,
    /// Markup in code whose meaning depends on variables that it holds as text.
    pub(super) open_markup: FxHashSet<NodeId>,
}

fn open_markup(il: &Il, interner: &Interner) -> FxHashSet<NodeId> {
    let is_markup = |kind| matches!(kind, NodeKind::HtmlElement | NodeKind::HtmlControl);
    if !il.nodes.iter().any(|node| is_markup(node.kind)) {
        return FxHashSet::default();
    }
    let nodes = (0..il.nodes.len()).map(|index| NodeId(index as u32));
    let code = nodes.filter(|&node| !is_markup(il.kind(node)));
    code.flat_map(|node| il.children(node))
        .copied()
        .filter(|&child| is_markup(il.kind(child)))
        .filter(|&child| nose_normalize::markup_reads_names(il, interner, child))
        .collect()
}

impl<'a> StrictFacts<'a> {
    pub(crate) fn collect(il: &'a Il, interner: &'a Interner) -> Self {
        let mut facts = StrictFacts {
            immutable_names: FxHashSet::default(),
            single_values: FxHashMap::default(),
            function_roots: FxHashSet::default(),
            function_spans: FxHashMap::default(),
            decorated_definition_spans: FxHashSet::default(),
            known_decorations: FxHashSet::default(),
            scoped_decorations: FxHashSet::default(),
            keeping_spans: FxHashSet::default(),
            protocol: ProtocolWords::of(il, interner),
            receiver_domains: ReceiverDomainEvidenceIndex::new(il, interner),
            outer: OuterRecorder::default(),
            open_markup: open_markup(il, interner),
        };
        facts.collect_decorated_definition_spans(il);
        let known = il.unread.iter().filter(|it| is_builtin_decoration(it));
        facts.known_decorations = known.map(|piece| piece.start_byte).collect();
        let scoped = il.unread.iter().filter(|it| is_scoped_decoration(it));
        facts.scoped_decorations = scoped.map(|piece| piece.start_byte).collect();
        facts.keeping_spans = defaults::kept_by_function(il).into_iter().collect();
        facts.collect_immutable_bindings(il, interner);
        facts.collect_function_bindings(il, interner);
        facts
    }

    pub(super) fn exact_value_name(&self, name: Symbol) -> bool {
        self.immutable_names.contains(&name)
    }

    /// Whether `receiver` is a table of the file such as `new Set(["a", "b"])`. The fingerprint has
    /// its elements in place of its name.
    pub(super) fn is_known_table(&self, il: &Il, interner: &Interner, receiver: NodeId) -> bool {
        let (NodeKind::Var, Payload::Name(name)) = (il.kind(receiver), il.node(receiver).payload)
        else {
            return false;
        };
        let value = self.single_values.get(&name);
        value.is_some_and(|&value| {
            self.outer
                .closed(|| strict_exact_safe_tree(il, interner, self, value))
        })
    }

    /// Whether the call is known to be of a function whose value is part of the fingerprint.
    pub(super) fn direct_function_target_at_call(
        &self,
        il: &Il,
        interner: &Interner,
        call: NodeId,
    ) -> bool {
        let target = direct_function_call_target_span_at_call(il, interner, call);
        let root = target.and_then(|span| self.function_spans.get(&span));
        root.is_some_and(|&root| nose_normalize::is_pure_callable(il, root))
    }

    pub(super) fn direct_method_target_at_call(
        &self,
        il: &Il,
        interner: &Interner,
        call: NodeId,
    ) -> bool {
        direct_method_call_target_span_at_call(il, interner, call)
            .is_some_and(|span| self.function_spans.contains_key(&span))
    }

    pub(super) fn receiver_satisfies_domain(
        &self,
        receiver: NodeId,
        requirement: DomainRequirement,
    ) -> bool {
        self.receiver_domains
            .receiver_satisfies_domain(receiver, requirement)
    }

    /// Whether a definition is more than its body: it has a decorator or keeps a default value.
    pub(super) fn decorated_definition_span(&self, span: Span) -> bool {
        self.decorated_definition_spans.contains(&span) || self.keeping_spans.contains(&span)
    }

    /// Whether that keeps the definition from a comparison by its body.
    pub(super) fn is_more_than_its_body(&self, span: Span) -> bool {
        self.keeping_spans.contains(&span)
            || self.decorated_definition_spans.contains(&span)
                && !self.known_decorations.contains(&span.start_byte)
                && !self.outer.compares_decorators_of(span)
    }

    /// Whether the decorators of a definition mean the same to its neighbours.
    pub(super) fn has_scoped_decorators(&self, span: Span) -> bool {
        self.decorated_definition_spans.contains(&span)
            && self.scoped_decorations.contains(&span.start_byte)
    }

    fn collect_decorated_definition_spans(&mut self, il: &Il) {
        for record in &il.evidence {
            if !matches!(
                record.kind,
                EvidenceKind::Source(SourceFactKind::Binding(
                    SourceBindingKind::DecoratedDefinition
                ))
            ) {
                continue;
            }
            if let EvidenceAnchor::SourceSpan(span) = record.anchor {
                self.decorated_definition_spans.insert(span);
            }
        }
    }

    fn collect_immutable_bindings(&mut self, il: &Il, interner: &Interner) {
        let top_level = nose_normalize::module_facts::top_level_statements_for(il);
        let mut is_top_level = vec![false; il.nodes.len()];
        for &stmt in &top_level {
            if let Some(slot) = is_top_level.get_mut(stmt.0 as usize) {
                *slot = true;
            }
        }

        let mut counts: FxHashMap<Symbol, usize> = FxHashMap::default();
        for &stmt in &top_level {
            let Some(name) = assignment_name(il, stmt) else {
                continue;
            };
            *counts.entry(name).or_insert(0) += 1;
        }
        let candidate_names: FxHashSet<Symbol> = counts
            .iter()
            .filter_map(|(&name, &count)| (count == 1).then_some(name))
            .collect();
        let mutated_bindings =
            collect_module_mutations(il, interner, &candidate_names, &is_top_level);

        let mut env: FxHashSet<u32> = FxHashSet::default();
        for &stmt in &top_level {
            let kids = il.children(stmt);
            if kids.len() != 2 {
                continue;
            }
            let Some(name) = assignment_name(il, stmt) else {
                continue;
            };
            if counts.get(&name).copied().unwrap_or(0) != 1 {
                continue;
            }
            if mutated_bindings.contains(&name) {
                continue;
            }
            // `import static a.B.go`, which a class can hide with a member that it inherits.
            if is_hidden_import(il, interner, name) {
                continue;
            }
            let safe_literal = !is_c_prototype(il, interner, kids[1])
                && immutable_binding_safe(il, &env, &self.immutable_names, kids[1]);
            if safe_literal {
                self.immutable_names.insert(name);
                if let Payload::Cid(cid) = il.node(kids[0]).payload {
                    env.insert(cid);
                }
            } else {
                self.single_values.insert(name, kids[1]);
            }
        }
    }

    fn collect_function_bindings(&mut self, il: &Il, interner: &Interner) {
        for unit in &il.units {
            if il.kind(unit.root) != NodeKind::Func {
                continue;
            }
            if function_binding_safe(il, interner, self, unit.root, unit.root) {
                self.function_roots.insert(unit.root);
                self.function_spans
                    .insert(il.node(unit.root).span, unit.root);
            }
        }
    }
}

/// Whether `name` is a static import of Java that a class of the file may hide with its own
/// member. A parent in another file is not suspected: the import would be of no use then.
pub(super) fn is_hidden_import(il: &Il, interner: &Interner, name: Symbol) -> bool {
    if il.meta.lang != Lang::Java {
        return false;
    }
    let Some((of_file, classes)) = il.name_scopes.split_first() else {
        return false;
    };
    let name = interner.symbol_hash(name);
    let is_static = |it: &Definition| matches!(it.kind, DefinitionKind::Import(_));
    of_file.definitions(name).iter().any(is_static)
        && classes
            .iter()
            .any(|class| !class.definitions(name).is_empty())
}

/// `int f(int);`, which says nothing about what the function does
fn is_c_prototype(il: &Il, interner: &Interner, node: NodeId) -> bool {
    il.meta.lang == Lang::C
        && matches!(il.node(node).payload, Payload::Name(name) if interner.resolve(name).starts_with("\\c_function "))
}

fn assignment_name(il: &Il, stmt: NodeId) -> Option<Symbol> {
    let (lhs, _) = il.assignment_var_parts(stmt)?;
    let cid = il.var_cid(lhs)?;
    il.cid_names.get(cid as usize).copied()
}

fn immutable_binding_safe(
    il: &Il,
    env: &FxHashSet<u32>,
    immutable_names: &FxHashSet<Symbol>,
    node: NodeId,
) -> bool {
    match il.kind(node) {
        NodeKind::Raw
        | NodeKind::Call
        | NodeKind::HoF
        | NodeKind::Func
        | NodeKind::Lambda
        | NodeKind::Loop
        | NodeKind::Try
        | NodeKind::Throw
        | NodeKind::Assign => false,
        NodeKind::Var => match il.node(node).payload {
            Payload::Cid(c) => env.contains(&c),
            Payload::Name(s) => immutable_names.contains(&s),
            _ => false,
        },
        NodeKind::Lit => exact_literal_safe(il, node),
        _ => il
            .children(node)
            .iter()
            .all(|&c| immutable_binding_safe(il, env, immutable_names, c)),
    }
}
