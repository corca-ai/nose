use super::*;
use nose_il::{Builtin, EvidenceAnchor, EvidenceKind, Lang, Op, SourceBindingKind};
use nose_semantics::{module_binding_mutating_method_contract, source_binding_at_node};

/// What the code around an expression does with its value.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Use {
    /// Looks at it, or at something it holds.
    Read,
    /// Hands the value itself to something else, which can change it later.
    Escape,
    /// Changes it, or something it holds.
    Change,
}

/// Names whose initial value does not tell what they hold later: a Swift `var`, a
/// collection that starts empty, and a collection that some code in the file does more
/// with than read. Two such names with equal initial values are two different things.
pub(super) fn names_not_settled_by_initial_value(
    il: &Il,
    interner: &Interner,
    definitions: &[(Symbol, NodeId)],
    shadowed: &FxHashMap<NodeId, FxHashSet<Symbol>>,
    local_scope: &[bool],
) -> FxHashSet<Symbol> {
    let mut found = FxHashSet::default();
    let mut read_only = FxHashSet::default();
    for &(name, statement) in definitions {
        let Some(&value) = il.children(statement).get(1) else {
            continue;
        };
        if is_import(il, value) {
            continue;
        }
        if il.meta.lang == Lang::Swift {
            // A `let` holds its collection by value, so nothing can change either.
            let settled = source_binding_at_node(il, statement)
                == Some(SourceBindingKind::ImmutableDeclaration);
            if !settled {
                found.insert(name);
            }
        } else if (il.kind(value) != NodeKind::Call || is_known_collection(il, interner, statement))
            && is_collection(il, interner, value)
        {
            // An empty Java array has no element to change.
            if holds_nothing(il, interner, value) && il.meta.lang != Lang::Java {
                found.insert(name);
            } else {
                read_only.insert(name);
            }
        }
    }
    if !read_only.is_empty() {
        let mut uses = Uses {
            il,
            interner,
            names: &read_only,
            definitions: definitions.iter().map(|&(_, node)| node).collect(),
            shadowed,
            local_scope,
            found: &mut found,
        };
        uses.visit(il.root, Use::Escape);
    }
    found
}

/// An import is written as a sequence too, but it holds no elements. All the names of
/// `import { a, b } from "c"` have one position, so more than one record can be there.
fn is_import(il: &Il, value: NodeId) -> bool {
    il.evidence_anchored_at(il.node(value).span).any(|record| {
        matches!(record.anchor, EvidenceAnchor::Sequence { .. })
            && matches!(record.kind, EvidenceKind::Import(_))
    })
}

/// Whether evidence says that the bound name holds a collection. Only then does the value
/// graph read the elements out of a call such as `set(["red", "blue"])`.
fn is_known_collection(il: &Il, interner: &Interner, statement: NodeId) -> bool {
    let name = il.children(statement).first();
    name.and_then(|&name| nose_semantics::domain_evidence_for_binding_lhs(il, interner, name))
        .is_some_and(|domain| domain.is_map() || domain.is_collection_or_set())
}

fn is_collection(il: &Il, interner: &Interner, value: NodeId) -> bool {
    match (il.kind(value), il.node(value).payload) {
        (NodeKind::Call, _) | (NodeKind::Seq, Payload::None) => true,
        (NodeKind::Seq, Payload::Name(tag)) => matches!(
            interner.resolve(tag),
            "array"
                | "array_expression"
                | "dictionary"
                | "hash"
                | "js_sparse_array"
                | "list"
                | "map"
                | "object"
                | "set"
        ),
        _ => false,
    }
}

/// `[]`, `new Map()`, `new Set([])`.
fn holds_nothing(il: &Il, interner: &Interner, value: NodeId) -> bool {
    let kids = il.children(value);
    let held = match il.kind(value) {
        NodeKind::Call => kids.get(1..).unwrap_or(&[]),
        _ => kids,
    };
    held.iter()
        .all(|&kid| is_collection(il, interner, kid) && holds_nothing(il, interner, kid))
}

struct Uses<'a> {
    il: &'a Il,
    interner: &'a Interner,
    names: &'a FxHashSet<Symbol>,
    definitions: FxHashSet<NodeId>,
    shadowed: &'a FxHashMap<NodeId, FxHashSet<Symbol>>,
    local_scope: &'a [bool],
    found: &'a mut FxHashSet<Symbol>,
}

impl Uses<'_> {
    fn visit(&mut self, node: NodeId, usage: Use) {
        let kind = self.il.kind(node);
        let names_binding =
            kind == NodeKind::Var || (kind == NodeKind::Field && self.il.meta.lang == Lang::Java);
        if names_binding && usage != Use::Read {
            mark_direct_symbol(
                self.il,
                node,
                self.names,
                self.shadowed,
                self.local_scope,
                self.found,
            );
        }
        let kids = self.il.children(node);
        for (position, &kid) in kids.iter().enumerate() {
            let usage = self.use_of_child(node, position, usage);
            self.visit(kid, usage);
        }
    }

    /// `usage` is what happens to the value of `node` itself.
    fn use_of_child(&self, node: NodeId, position: usize, usage: Use) -> Use {
        let payload = self.il.node(node).payload;
        match (self.il.kind(node), position) {
            (NodeKind::Index | NodeKind::Field, 0) if usage == Use::Change => Use::Change,
            (NodeKind::Call, _) => self.use_in_call(node, position),
            (NodeKind::Assign, 0) if !self.definitions.contains(&node) => Use::Change,
            (NodeKind::Assign, 0) => Use::Read,
            // A statement without its own form here, such as Python's `del xs[0]`.
            (NodeKind::Raw, _) => Use::Change,
            (NodeKind::Seq, _) => match payload {
                Payload::Name(tag) => match self.interner.resolve(tag) {
                    "js_delete" => Use::Change,
                    "js_array_spread"
                    | "js_object_spread"
                    | "python_dictionary_splat"
                    | "ruby_array_splat"
                    | "interpolated_string" => Use::Read,
                    _ => Use::Escape,
                },
                _ => Use::Escape,
            },
            (NodeKind::BinOp, _) => match payload {
                Payload::Op(Op::Shl) if position == 0 => Use::Change,
                Payload::Op(Op::And | Op::Or) => Use::Escape,
                _ => Use::Read,
            },
            (NodeKind::If, 0)
            | (
                NodeKind::Index
                | NodeKind::Field
                | NodeKind::UnOp
                | NodeKind::HoF
                | NodeKind::Loop
                | NodeKind::Splat
                | NodeKind::ExprStmt,
                _,
            ) => Use::Read,
            _ => Use::Escape,
        }
    }

    fn use_in_call(&self, call: NodeId, position: usize) -> Use {
        match (self.il.node(call).payload, position) {
            (Payload::Builtin(Builtin::Append), 0) => Use::Change,
            (
                Payload::Builtin(
                    Builtin::Append
                    | Builtin::DictEntry
                    | Builtin::GetOrDefault
                    | Builtin::ValueOrDefault,
                ),
                1..,
            )
            | (Payload::Builtin(Builtin::DictEntry | Builtin::ValueOrDefault), 0) => Use::Escape,
            (Payload::None, 0) => self.use_by_method(call),
            // An argument of an unknown callee is an escape already; the ones left belong
            // to library calls that only look at them.
            _ => Use::Read,
        }
    }

    /// What `xs.method(…)` does with `xs`, or `xs[0].method(…)` with `xs[0]`.
    fn use_by_method(&self, call: NodeId) -> Use {
        let kids = self.il.children(call);
        let Some(&callee) = kids.first() else {
            return Use::Read;
        };
        let Payload::Name(method) = self.il.node(callee).payload else {
            return Use::Read;
        };
        if self.il.kind(callee) != NodeKind::Field {
            return Use::Read;
        }
        let method = self.interner.resolve(method);
        let changes =
            module_binding_mutating_method_contract(self.il.meta.lang, method, kids.len() - 1);
        let is_element = self.il.children(callee).first().is_some_and(|&receiver| {
            matches!(self.il.kind(receiver), NodeKind::Index | NodeKind::Field)
        });
        match changes.is_some() || !(is_element || only_reads(method)) {
            true => Use::Change,
            false => Use::Read,
        }
    }
}

/// Methods of the built-in collections that leave the collection as it is. A method that
/// is not here may change it.
const READING_METHODS: &[&str] = &[
    "__contains__",
    "__getitem__",
    "__iter__",
    "__len__",
    "all?",
    "any?",
    "at",
    "clone",
    "concat",
    "contains",
    "containsKey",
    "containsValue",
    "copy",
    "count",
    "dig",
    "each",
    "each_with_index",
    "empty?",
    "entries",
    "every",
    "fetch",
    "filter",
    "find",
    "findIndex",
    "first",
    "flatMap",
    "flat_map",
    "forEach",
    "get",
    "getOrDefault",
    "has",
    "hasOwnProperty",
    "has_key?",
    "include?",
    "includes",
    "index",
    "indexOf",
    "isEmpty",
    "items",
    "iter",
    "join",
    "key?",
    "keys",
    "last",
    "lastIndexOf",
    "length",
    "map",
    "reduce",
    "reject",
    "select",
    "size",
    "slice",
    "some",
    "stream",
    "values",
];

fn only_reads(method: &str) -> bool {
    READING_METHODS.contains(&method)
}
