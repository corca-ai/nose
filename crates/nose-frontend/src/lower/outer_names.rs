//! Names that a function assigns but does not declare: a Python `global` or `nonlocal`, a Swift
//! property used without `self.`, a Rust `static mut`, a Java field without `this.`, a Go package
//! variable, a C global or `static` local, a variable around a JavaScript function. Such a store
//! outlives the function. As a plain variable it would be renamed together with the locals, and
//! then dropped as unused.

use super::*;
use rustc_hash::{FxHashMap, FxHashSet};
use std::ops::Range;

/// What a name does at one place in the syntax tree.
#[derive(Clone, Copy)]
pub(crate) enum NameUse {
    Assigned,
    /// Declared for the whole function.
    Declared,
    /// Declared for the nearest node around the name that is one of `scopes`: from its start, or
    /// from the name on.
    DeclaredIn {
        scopes: &'static [&'static str],
        from_start: bool,
    },
    Other,
}

/// Tells what a grammar's nested patterns (`[a, {b}] = …`, `a, b := …`) do with their names. A
/// pattern takes its use from the node around it, which the scan always visits first.
#[derive(Default)]
pub(crate) struct PatternUses(std::cell::RefCell<FxHashMap<usize, NameUse>>);

impl PatternUses {
    /// The use of `child`, for a `name_use` of [`with_outer_names`]. `binding` tells what `node`
    /// does with it, or `None` when `node` is itself part of a pattern.
    pub(crate) fn of(
        &self,
        node: TsNode,
        child: TsNode,
        is_name: bool,
        binding: impl FnOnce() -> Option<NameUse>,
    ) -> NameUse {
        let mut known = self.0.borrow_mut();
        let inherited = || known.get(&node.id()).copied().unwrap_or(NameUse::Other);
        let name_use = binding().unwrap_or_else(inherited);
        if is_name || matches!(name_use, NameUse::Other) {
            return name_use;
        }
        known.insert(child.id(), name_use);
        NameUse::Other
    }
}

/// Where a function assigns or declares a name.
pub(crate) struct NameAt {
    pub(crate) start: usize,
    pub(crate) name: Symbol,
    /// The bytes that a declaration holds for.
    pub(super) declared: Option<Range<usize>>,
}

impl NameAt {
    pub(crate) fn assigned(start: usize, name: Symbol) -> Self {
        Self {
            start,
            name,
            declared: None,
        }
    }
}

/// The names that a function assigns outside itself, each with the bytes of the function where a
/// declaration gives the name to a local variable instead.
#[derive(Default, Clone)]
pub(crate) struct OuterNames(FxHashMap<Symbol, Ranges>);

impl OuterNames {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn contains(&self, name: Symbol) -> bool {
        self.0.contains_key(&name)
    }

    /// Whether `name` is outside the function where it stands at the byte `at`.
    fn contains_at(&self, name: Symbol, at: usize) -> bool {
        self.0.get(&name).is_some_and(|local| !local.contain(at))
    }
}

impl FromIterator<Symbol> for OuterNames {
    fn from_iter<T: IntoIterator<Item = Symbol>>(names: T) -> Self {
        let everywhere = |name| (name, Ranges::default());
        Self(names.into_iter().map(everywhere).collect())
    }
}

/// Bytes in ranges that are in order and apart.
#[derive(Default, Clone)]
struct Ranges(Vec<Range<usize>>);

impl Ranges {
    fn of(mut ranges: Vec<Range<usize>>) -> Self {
        ranges.sort_unstable_by_key(|range| range.start);
        ranges.dedup_by(|next, last| {
            let joined = next.start <= last.end;
            if joined {
                last.end = last.end.max(next.end);
            }
            joined
        });
        Self(ranges)
    }

    fn contain(&self, at: usize) -> bool {
        let after = self.0.partition_point(|range| range.start <= at);
        after > 0 && at < self.0[after - 1].end
    }
}

/// Lower `function` with [`name_place`] aware of the names that it assigns but does not declare.
/// `name_use` gets a parent node, a child of it, and the field that the child is in. A nested
/// function decides for itself: it is a unit of its own, and a variable of the enclosing function
/// outlives it. `may_bind` tells for the kind of a parent whether `name_use` ever finds something
/// in it.
pub(crate) fn with_outer_names<T>(
    lo: &mut Lowering,
    function: TsNode,
    may_bind: impl Fn(&str) -> bool,
    name_use: impl Fn(TsNode, TsNode, Option<&str>) -> NameUse,
    lower: impl FnOnce(&mut Lowering) -> T,
) -> T {
    // One scan serves the nested functions too, however deep they are.
    if lo.global_decls.is_empty() {
        lo.name_uses = name_uses(lo, function, may_bind, name_use);
    }
    let outer = names_assigned_in(&lo.name_uses, function);
    with_names(lo, outer, lower)
}

/// Lower with [`name_place`] aware that the names in `outer` are outside the function.
pub(crate) fn with_names<T>(
    lo: &mut Lowering,
    outer: OuterNames,
    lower: impl FnOnce(&mut Lowering) -> T,
) -> T {
    lo.global_decls.push(outer);
    let lowered = lower(lo);
    lo.global_decls.pop();
    lowered
}

/// The names in `uses` that `function` assigns but does not declare. `uses` are in source order.
pub(crate) fn names_assigned_in(uses: &[NameAt], function: TsNode) -> OuterNames {
    // The function's own name belongs to the scope around it.
    let start = function
        .child_by_field_name("name")
        .map_or(function.start_byte(), |name| name.end_byte());
    let before = |byte: usize| uses.partition_point(|name| name.start < byte);
    let (from, to) = (before(start), before(function.end_byte()));
    let uses = &uses[from..to.max(from)];
    let mut declared: FxHashMap<Symbol, Vec<Range<usize>>> = FxHashMap::default();
    for name in uses {
        if let Some(scope) = &name.declared {
            declared.entry(name.name).or_default().push(scope.clone());
        }
    }
    let mut local: FxHashMap<Symbol, Ranges> = declared
        .into_iter()
        .map(|(name, scopes)| (name, Ranges::of(scopes)))
        .collect();
    let is_outer = |name: &&NameAt| {
        let is_local = |local: &Ranges| local.contain(name.start);
        name.declared.is_none() && !local.get(&name.name).is_some_and(is_local)
    };
    let outer: FxHashSet<Symbol> = uses.iter().filter(is_outer).map(|it| it.name).collect();
    let with_scopes = |name| (name, local.remove(&name).unwrap_or_default());
    OuterNames(outer.into_iter().map(with_scopes).collect())
}

/// The names that `name_use` finds declared in `node`.
pub(crate) fn declared_names(
    lo: &Lowering,
    node: TsNode,
    name_use: impl Fn(TsNode, TsNode, Option<&str>) -> NameUse,
) -> FxHashSet<Symbol> {
    let uses = name_uses(lo, node, |_| true, name_use).into_iter();
    uses.filter(|it| it.declared.is_some())
        .map(|it| it.name)
        .collect()
}

/// The names that `root` assigns and declares, in the order of the source.
fn name_uses(
    lo: &Lowering,
    root: TsNode,
    may_bind: impl Fn(&str) -> bool,
    name_use: impl Fn(TsNode, TsNode, Option<&str>) -> NameUse,
) -> Vec<NameAt> {
    let mut uses = Vec::new();
    let mut parents = KindMemo::default();
    visit_named(root, |around, child, cursor| {
        let parent = around.last().copied().unwrap_or(root);
        if !parents.of(parent, &may_bind) {
            return;
        }
        let start = child.start_byte();
        let declared = match name_use(parent, child, cursor.field_name()) {
            NameUse::Other => return,
            NameUse::Assigned => None,
            NameUse::Declared => Some(0..usize::MAX),
            NameUse::DeclaredIn { scopes, from_start } => {
                let scope = around.iter().rfind(|it| scopes.contains(&it.kind()));
                let scope = scope.unwrap_or(&root).byte_range();
                Some(if from_start { scope } else { start..scope.end })
            }
        };
        uses.push(NameAt {
            start,
            name: lo.sym(lo.text(child)),
            declared,
        });
    });
    uses
}

/// Remembers the answer to a question about the kind of a node by the number of the kind. To spell
/// the kind of each node is what a scan would spend its time on.
#[derive(Default)]
pub(super) struct KindMemo(Vec<Option<bool>>);

impl KindMemo {
    /// Whether `node` is a name or has nodes inside.
    pub(super) fn may_hold_name(&mut self, node: TsNode) -> bool {
        self.of(node, |kind| kind.contains("identifier")) || node.child_count() > 0
    }

    fn of(&mut self, node: TsNode, answer: impl FnOnce(&'static str) -> bool) -> bool {
        let id = usize::from(node.kind_id());
        if self.0.len() <= id {
            self.0.resize(id + 1, None);
        }
        *self.0[id].get_or_insert_with(|| answer(node.kind()))
    }
}

/// Visit the named nodes in `root` in the order of the source, each with the nodes around it. One
/// cursor for the whole walk, as each new one allocates.
pub(crate) fn visit_named<'t>(
    root: TsNode<'t>,
    mut visit: impl FnMut(&[TsNode<'t>], TsNode<'t>, &tree_sitter::TreeCursor<'t>),
) {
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
            visit(&around, node, &cursor);
        }
    }
}

/// `name` where it is read or assigned. It is a place outside the function when the current frame
/// of [`Lowering::global_decls`] lists it.
pub(crate) fn name_place(lo: &mut Lowering, name: &str, span: Span) -> NodeId {
    let symbol = lo.sym(name);
    let is_outer = lo
        .global_decls
        .last()
        .is_some_and(|frame| frame.contains_at(symbol, span.start_byte as usize));
    match is_outer {
        true => outer_place(lo, symbol, span),
        false => lo.var(name, span),
    }
}

/// The variable `name` as a place that other functions share.
pub(crate) fn outer_place(lo: &mut Lowering, name: Symbol, span: Span) -> NodeId {
    let scope = lo.add(NodeKind::Lit, Payload::Lit(LitClass::Null), span, &[]);
    let scope = lo.tagged_operand(nose_semantics::OUTER_SCOPE_MARKER, span, scope);
    lo.add(NodeKind::Field, Payload::Name(name), span, &[scope])
}

/// Whether [`name_place`] made `node` for a name outside the function.
pub(crate) fn is_outer_place(lo: &Lowering, node: NodeId) -> bool {
    let marker = lo.sym(&format!("\\{}", nose_semantics::OUTER_SCOPE_MARKER));
    lo.b.kind(node) == NodeKind::Field
        && lo
            .b
            .children(node)
            .first()
            .is_some_and(|&scope| lo.b.payload(scope) == Payload::Name(marker))
}

/// Record that `assign` stores to a name outside the function, if it does.
pub(crate) fn mark_outer_store(lo: &mut Lowering, assign: NodeId) -> NodeId {
    let target = lo.b.children(assign).first().copied();
    if lo.b.kind(assign) == NodeKind::Assign && target.is_some_and(|it| is_outer_place(lo, it)) {
        let span = lo.b.node(assign).span;
        lo.record_source_fact(
            span,
            SourceFactKind::Binding(nose_il::SourceBindingKind::ModuleRebind),
        );
    }
    assign
}
