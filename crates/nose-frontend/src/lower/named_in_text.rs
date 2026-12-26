//! Local variables that only text outside the IL reads.
//!
//! In `const N = 3; type T [N]int` the type is compared as text, and so is the body of an
//! anonymous Java class. That text says the same for another value of `N`, so the IL has to show
//! the value.

use super::*;
use nose_il::{IlContents, Node, UnreadKind};
use rustc_hash::{FxHashMap, FxHashSet};

pub(super) fn show_locals_named_in_text(il: &mut Il, interner: &Interner) {
    let mut places: FxHashMap<u64, Vec<u32>> = FxHashMap::default();
    for piece in &il.unread {
        if piece.kind == UnreadKind::Meaning {
            places.entry(piece.text).or_default().push(piece.start_byte);
        }
    }
    if places.is_empty() {
        return;
    }
    let text = Text { places, interner };
    let functions = (0..il.nodes.len() as u32).map(NodeId);
    let functions = functions.filter(|&node| il.kind(node) == NodeKind::Func);
    let doubtful = text.doubtful(il);
    if doubtful.is_empty() {
        return;
    }
    let functions = functions.filter(|&node| {
        let span = il.node(node).span;
        let first = doubtful.partition_point(|&at| at < span.start_byte);
        doubtful.get(first).is_some_and(|&at| at < span.end_byte)
    });
    let mut dead = Vec::new();
    let mut captured = Vec::new();
    for function in functions {
        let locals = Locals::of(il, function);
        for &(store, name) in &locals.stores {
            let is_unread = !locals.read.contains(&name) && is_constant(il, store);
            if is_unread && text.names(name, il.node(function).span) {
                dead.push(store);
            }
        }
        for &class in locals.calls.iter().filter(|_| il.meta.lang == Lang::Java) {
            if !is_anonymous_class(il, interner, class) {
                continue;
            }
            let span = il.node(class).span;
            let bound = locals.parameters.iter().copied();
            let bound = bound.chain(locals.stores.iter().map(|&(_, name)| name));
            let mut names: Vec<Symbol> = bound.filter(|&name| text.names(name, span)).collect();
            names.sort_unstable_by_key(|&name| interner.symbol_hash(name));
            names.dedup();
            if !names.is_empty() {
                captured.push((class, names));
            }
        }
    }
    if dead.is_empty() && captured.is_empty() {
        return;
    }
    let il = il.edit();
    for store in dead {
        // Something with the name `N` gets the value.
        il.nodes[store.0 as usize].kind = NodeKind::Call;
    }
    for (class, names) in captured {
        add_arguments(il, class, &names);
    }
}

struct Text<'a> {
    /// Where each word stands, by its hash, in source order.
    places: FxHashMap<u64, Vec<u32>>,
    interner: &'a Interner,
}

impl Text<'_> {
    /// Where a variable gets a value whose name also stands in the text, and where anonymous
    /// classes are, in source order.
    fn doubtful(&self, il: &Il) -> Vec<u32> {
        let java = il.meta.lang == Lang::Java;
        let mut found: Vec<u32> = (0..il.nodes.len() as u32)
            .map(NodeId)
            .filter(|&node| match il.kind(node) {
                NodeKind::Assign => {
                    let target = il.children(node).first();
                    let name = target.and_then(|&target| il.var_name(target));
                    name.is_some_and(|name| {
                        self.places.contains_key(&self.interner.symbol_hash(name))
                    })
                }
                NodeKind::Call => java && is_anonymous_class(il, self.interner, node),
                _ => false,
            })
            .map(|node| il.node(node).span.start_byte)
            .collect();
        found.sort_unstable();
        found
    }

    fn names(&self, name: Symbol, span: Span) -> bool {
        let places = self.places.get(&self.interner.symbol_hash(name));
        places.is_some_and(|places| {
            let first = places.partition_point(|&at| at < span.start_byte);
            places.get(first).is_some_and(|&at| at < span.end_byte)
        })
    }
}

/// What one function does with its variables.
#[derive(Default)]
struct Locals {
    parameters: Vec<Symbol>,
    /// Statements that give a variable a value.
    stores: Vec<(NodeId, Symbol)>,
    /// Also by the functions inside.
    read: FxHashSet<Symbol>,
    calls: Vec<NodeId>,
}

impl Locals {
    fn of(il: &Il, function: NodeId) -> Self {
        let mut locals = Self::default();
        let mut stack: Vec<(NodeId, bool)> = vec![(function, true)];
        while let Some((node, own)) = stack.pop() {
            let own = own && (node == function || il.kind(node) != NodeKind::Func);
            let mut kids = il.children(node);
            match (il.kind(node), il.node(node).payload) {
                (NodeKind::Param, Payload::Name(name)) if own => locals.parameters.push(name),
                (NodeKind::Var, Payload::Name(name)) => {
                    locals.read.insert(name);
                }
                (NodeKind::Assign, _) if own => {
                    let target = kids.first().filter(|_| kids.len() == 2);
                    if let Some(name) = target.and_then(|&target| il.var_name(target)) {
                        locals.stores.push((node, name));
                        kids = &kids[1..];
                    }
                }
                (NodeKind::Call, _) if own => locals.calls.push(node),
                _ => {}
            }
            stack.extend(kids.iter().map(|&kid| (kid, own)));
        }
        locals.stores.sort_unstable_by_key(|&(node, _)| node.0);
        locals
    }
}

/// Whether `store` gives a constant that a type can use, not an import or a definition.
fn is_constant(il: &Il, store: NodeId) -> bool {
    let value = il.children(store)[1];
    match il.node(value).payload {
        Payload::Lit(class) => !matches!(class, LitClass::Null | LitClass::Other),
        _ => matches!(
            il.kind(value),
            NodeKind::Lit | NodeKind::BinOp | NodeKind::UnOp
        ),
    }
}

fn is_anonymous_class(il: &Il, interner: &Interner, call: NodeId) -> bool {
    let callee = il.children(call).first();
    let name = callee.and_then(|&callee| il.var_name(callee));
    name.is_some_and(|name| interner.resolve(name).ends_with("\\anonymous"))
}

fn add_arguments(il: &mut IlContents, call: NodeId, names: &[Symbol]) {
    let mut kids = il.children(call).to_vec();
    let span = il.node(call).span;
    for &name in names {
        kids.push(NodeId(il.nodes.len() as u32));
        il.nodes.push(Node {
            kind: NodeKind::Var,
            payload: Payload::Name(name),
            span,
            child_start: 0,
            child_len: 0,
        });
    }
    let start = il.edges.len() as u32;
    il.edges.extend_from_slice(&kids);
    let call = &mut il.nodes[call.0 as usize];
    (call.child_start, call.child_len) = (start, kids.len() as u32);
}
