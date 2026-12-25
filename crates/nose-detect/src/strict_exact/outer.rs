//! Names a function uses but does not define.
//!
//! What such a name means is unknown here, so the function alone proves nothing. Two functions that
//! stand next to each other in one scope see the same definitions, though: if they use the same
//! names in the same way and are equal otherwise, they do the same. This module records the names
//! for that comparison and refuses the cases in which the place of a function matters.
use super::*;
use nose_il::UnitKind;
use std::cell::{OnceCell, RefCell};

mod same_source;

/// The outer names of a function and the scope that gives them their meaning.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, serde::Serialize, serde::Deserialize)]
pub struct OuterNames {
    /// Hash of the names and their uses.
    pub names: u64,
    /// The first byte and the node of the scope in its file.
    pub scope: (u32, u32),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Use {
    /// Called, or the receiver of a call. The name is looked up where the call happens.
    Called,
    /// Read as a value. Its place among calls and writes is not part of the fingerprint.
    Read,
}

/// Collects the names while the strict check runs. Closed, it lets no unproven name pass.
#[derive(Default)]
pub(crate) struct OuterRecorder {
    names: RefCell<Option<FxHashSet<(Symbol, Use)>>>,
    parents: OnceCell<Vec<Option<NodeId>>>,
    redefined: OnceCell<FxHashSet<String>>,
}

impl OuterRecorder {
    fn note(&self, name: Symbol, how: Use) -> bool {
        let mut open = self.names.borrow_mut();
        open.as_mut()
            .map(|names| names.insert((name, how)))
            .is_some()
    }

    pub(super) fn called(&self, name: Symbol) -> bool {
        self.note(name, Use::Called)
    }

    pub(super) fn read(&self, name: Symbol) -> bool {
        self.note(name, Use::Read)
    }

    /// The node around `function`; `const f = () => ..` stands where the assignment stands, and
    /// `{ f() {} }` where the object stands.
    fn scope_of(&self, il: &Il, function: NodeId) -> Option<NodeId> {
        let build = || crate::units::build_parent_index(il);
        let parents = self.parents.get_or_init(build);
        let mut scope = parents[function.0 as usize]?;
        let entry = Payload::Builtin(Builtin::DictEntry);
        while il.kind(scope) == NodeKind::Assign || il.node(scope).payload == entry {
            scope = parents[scope.0 as usize]?;
        }
        Some(scope)
    }

    /// Whether the variables of a function around `function` mean the same to its neighbours.
    /// A closure sees their current values, and only Rust lets `let` name another one halfway.
    fn shares_variables(&self, il: &Il, function: NodeId) -> bool {
        if !matches!(il.meta.lang, Lang::Rust | Lang::C) {
            return true;
        }
        let build = || crate::units::build_parent_index(il);
        let parents = self.parents.get_or_init(build);
        let around = |node: &NodeId| parents[node.0 as usize];
        !std::iter::successors(around(&function), around)
            .any(|node| matches!(il.kind(node), NodeKind::Func | NodeKind::Lambda))
    }

    /// Whether the text of the file defines `name` anew at some point.
    fn redefines(&self, il: &Il, name: &str) -> bool {
        let source = il
            .source
            .as_deref()
            .map_or(&[][..], |source| source.bytes());
        self.redefined
            .get_or_init(|| redefined_names(il.meta.lang, source))
            .contains(name)
    }
}

/// Names whose meaning depends on the function that uses them, not on the scope around it.
const OWN_NAMES: &[&str] = &[
    "__func__",
    "__FUNCTION__",
    "__PRETTY_FUNCTION__",
    "__LINE__",
    "__COUNTER__",
    "__method__",
    "__callee__",
    "line",
    "line!",
    "column",
    "column!",
    "arguments",
    "callee",
];

/// What an equal function in the same scope must share to do the same as `root`: the outer names
/// and their uses, or else the source. The flag says that it is the source.
pub(crate) fn outer_names(
    il: &Il,
    interner: &Interner,
    facts: &StrictFacts,
    root: NodeId,
    kind: UnitKind,
    name: Option<&str>,
) -> Option<(OuterNames, bool)> {
    if !matches!(kind, UnitKind::Function | UnitKind::Method) {
        return None;
    }
    // Several scripts of one page have the same path but not the same scope.
    if matches!(
        il.meta.lang,
        Lang::Vue | Lang::Svelte | Lang::Html | Lang::Css
    ) {
        return None;
    }
    let by_names = names_and_uses(il, interner, facts, root, kind);
    let by_source = by_names.is_none();
    let names = by_names.or_else(|| {
        let undefined = |word: &str| facts.outer.redefines(il, word);
        let shared = facts.outer.shares_variables(il, root);
        let plain = !facts.decorated_definition_span(il.node(root).span);
        (shared && plain).then(|| same_source::digest(il, root, name, undefined))?
    })?;
    let scope = facts.outer.scope_of(il, root)?;
    let scope = (il.node(scope).span.start_byte, scope.0);
    Some((OuterNames { names, scope }, by_source))
}

/// A hash of the outer names of `root` and their uses, if nothing else keeps it from a proof.
fn names_and_uses(
    il: &Il,
    interner: &Interner,
    facts: &StrictFacts,
    root: NodeId,
    kind: UnitKind,
) -> Option<u64> {
    let source = il.source.as_deref()?;
    *facts.outer.names.borrow_mut() = Some(FxHashSet::default());
    let safe = strict_exact_safe_tree(il, interner, facts, root);
    let names = facts.outer.names.borrow_mut().take()?;
    if !safe || names.is_empty() {
        return None;
    }
    if names.iter().any(|(_, how)| *how == Use::Read) && changes_state(il, root) {
        return None;
    }
    let text = |(name, how): &(Symbol, Use)| (interner.resolve(*name).to_string(), *how);
    let mut names: Vec<(String, Use)> = names.iter().map(text).collect();
    names.sort_unstable();
    let js = matches!(il.meta.lang, Lang::JavaScript | Lang::TypeScript);
    let own = |name: &str| {
        OWN_NAMES.contains(&name)
            || name == "super" && il.meta.lang == Lang::Ruby
            || name == "this" && js && kind != UnitKind::Method
            || facts.outer.redefines(il, name.trim_end_matches('!'))
    };
    if names.iter().any(|(name, _)| own(name)) {
        return None;
    }
    let span = il.node(root).span;
    let of_type = belongs_to_type(
        il.meta.lang,
        source.bytes().get(span.start_byte as usize..)?,
    );
    let mut hash = u64::from(of_type);
    for step in steps_in_order(il, interner, root) {
        hash = nose_il::unread_hash(hash, step);
    }
    for (name, how) in names {
        hash = nose_il::unread_hash(hash, stable_symbol_hash(&name));
        hash = nose_il::unread_hash(hash, how as u64);
    }
    Some(hash)
}

/// Whether the call only computes a value from its operands.
fn is_plain_builtin(payload: Payload) -> bool {
    matches!(
        payload,
        Payload::Builtin(
            Builtin::Len
                | Builtin::Sum
                | Builtin::Min
                | Builtin::Max
                | Builtin::Abs
                | Builtin::Any
                | Builtin::All
                | Builtin::IsEmpty
                | Builtin::IsNull
                | Builtin::IsNotNull
                | Builtin::StartsWith
                | Builtin::EndsWith
                | Builtin::StringContains
                | Builtin::Contains
                | Builtin::GetOrDefault
                | Builtin::ValueOrDefault
                | Builtin::UnsignedCast32
        )
    )
}

/// The calls, the reads of fields and elements, and the ends of the loops of the function in source
/// order. The fingerprint says nothing about the order of two calls whose results are both held,
/// and little about a held read that a call or a loop stands behind.
fn steps_in_order(il: &Il, interner: &Interner, root: NodeId) -> Vec<u64> {
    const LOOP_START: u64 = 1;
    const LOOP_END: u64 = 2;
    let mut steps = Vec::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        stack.extend(il.children(node));
        let span = il.node(node).span;
        let mut step = |at, code| steps.push((at, std::cmp::Reverse(span.start_byte), code));
        match il.kind(node) {
            NodeKind::Loop => {
                step(span.start_byte, LOOP_START);
                step(span.end_byte, LOOP_END);
            }
            NodeKind::Field | NodeKind::Index => {
                step(span.end_byte, called_or_read(il, interner, node));
            }
            NodeKind::Call if !is_plain_builtin(il.node(node).payload) => {
                let callee = il.children(node).first();
                let name = callee.map_or(0, |&callee| called_or_read(il, interner, callee));
                step(span.end_byte, name.rotate_left(1));
            }
            _ => {}
        }
    }
    steps.sort_unstable();
    steps.into_iter().map(|(_, _, code)| code).collect()
}

/// The name in a node, 0 for a local variable or anything else.
fn called_or_read(il: &Il, interner: &Interner, node: NodeId) -> u64 {
    match il.node(node).payload {
        Payload::Name(name) => stable_symbol_hash(interner.resolve(name)),
        _ => 0,
    }
}

/// Whether the function calls something or writes to something that others can see.
fn changes_state(il: &Il, node: NodeId) -> bool {
    let kids = il.children(node);
    let own = match il.kind(node) {
        NodeKind::Call => !is_plain_builtin(il.node(node).payload),
        NodeKind::Assign => kids.first().is_none_or(|&target| {
            il.kind(target) != NodeKind::Var || !matches!(il.node(target).payload, Payload::Cid(_))
        }),
        _ => false,
    };
    own || kids.iter().any(|&kid| changes_state(il, kid))
}

/// The names that the text of the file defines anew at some point, so that a place matters.
fn redefined_names(lang: Lang, source: &[u8]) -> FxHashSet<String> {
    let (keyword, once) = match lang {
        Lang::C => ("#undef", false),
        Lang::Rust => ("macro_rules!", true),
        _ => return FxHashSet::default(),
    };
    let source = String::from_utf8_lossy(source);
    let mut defined = FxHashSet::default();
    let names = source.match_indices(keyword).filter_map(|(at, _)| {
        let rest = source[at + keyword.len()..].trim_start();
        let end = rest.find(|c: char| !c.is_alphanumeric() && c != '_');
        let name = rest[..end.unwrap_or(rest.len())].to_string();
        (!once || !defined.insert(name.clone())).then_some(name)
    });
    names.collect()
}

/// Whether the implicit receiver is the type instead of an instance: Swift's `static func` and
/// Ruby's `def self.name`.
fn belongs_to_type(lang: Lang, function: &[u8]) -> bool {
    let head = &function[..function.len().min(400)];
    let head = String::from_utf8_lossy(head);
    match lang {
        Lang::Swift => {
            let head = head.split("func").next().unwrap_or("");
            head.split_whitespace()
                .any(|word| matches!(word, "static" | "class"))
        }
        Lang::Ruby => {
            let name = head
                .trim_start()
                .strip_prefix("def")
                .unwrap_or("")
                .trim_start();
            let end = name.find(|c: char| c == '(' || c.is_whitespace());
            name[..end.unwrap_or(name.len())].contains('.')
        }
        _ => false,
    }
}
