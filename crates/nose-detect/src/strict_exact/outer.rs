//! Names a function uses but does not define.
//!
//! What such a name means is unknown here, so the function alone proves nothing. Two functions that
//! stand next to each other in one scope see the same definitions, though: if they use the same
//! names in the same way and are equal otherwise, they do the same. This module records the names
//! for that comparison and refuses the cases in which the place of a function matters.
use super::*;
use every_name::every_name;
use nose_il::UnitKind;
use parameters::parameter_forms;
use parents::parents;
use std::cell::{Cell, OnceCell, RefCell};

mod decorators;
mod every_name;
mod meaning;
mod parameters;
mod parents;
mod ruby;
mod same_source;

/// The outer names of a function and the scope that gives them their meaning.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, serde::Serialize, serde::Deserialize)]
pub struct OuterNames {
    /// Hash of the names and their uses.
    pub names: u64,
    /// The first byte and the node of the scope in its file, or [`Self::EVERYWHERE`], or
    /// [`Self::DIRECTORY`].
    pub scope: (u32, u32),
}

impl OuterNames {
    /// The scope of names whose meaning is known and part of the hash.
    const EVERYWHERE: (u32, u32) = (u32::MAX, u32::MAX);
    /// The same for names that mean the same in one directory.
    const DIRECTORY: (u32, u32) = (u32::MAX, 0);

    /// The part of `path` that gives the names their meaning.
    pub(crate) fn place(self, path: &str) -> &str {
        match self.scope {
            Self::EVERYWHERE => "",
            Self::DIRECTORY => path.rfind(['/', '\\']).map_or("", |end| &path[..end]),
            _ => path,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Use {
    /// Called, or the receiver of a call. The name is looked up where the call happens.
    Called,
    /// Read as a value. Its place among calls and writes is not part of the fingerprint.
    Read,
    /// A variable that the function stores to. The fingerprint says when it is read and stored.
    Stored,
}

/// Collects the names while the strict check runs. Closed, it lets no unproven name pass.
#[derive(Default)]
pub(crate) struct OuterRecorder {
    names: RefCell<Option<FxHashSet<(Symbol, Use)>>>,
    /// The function in question, if it has decorators that mean the same to its neighbours.
    decorated: Cell<Option<Span>>,
    /// The function in question, whose parameters are compared as they are written.
    root: Cell<Option<NodeId>>,
    parents: OnceCell<Vec<Option<NodeId>>>,
    classes: OnceCell<FxHashSet<NodeId>>,
    redefined: OnceCell<FxHashSet<String>>,
    functions: meaning::Functions,
}

impl OuterRecorder {
    fn note(&self, name: Symbol, how: Use) -> bool {
        let mut open = self.names.borrow_mut();
        open.as_mut()
            .map(|names| names.insert((name, how)))
            .is_some()
    }

    #[cfg(test)]
    pub(crate) fn open(&self) {
        self.names.replace(Some(FxHashSet::default()));
    }

    /// What `check` says if no unproven name may pass.
    pub(super) fn closed(&self, check: impl FnOnce() -> bool) -> bool {
        let names = self.names.take();
        let passes = check();
        self.names.replace(names);
        passes
    }

    pub(super) fn compares_decorators_of(&self, span: Span) -> bool {
        self.decorated.get() == Some(span)
    }

    /// Whether `param` belongs to the function in question.
    pub(super) fn compares_parameters_of(&self, il: &Il, param: NodeId) -> bool {
        let root = self.root.get();
        root.is_some_and(|root| il.children(root).contains(&param))
    }

    pub(super) fn called(&self, name: Symbol) -> bool {
        self.note(name, Use::Called)
    }

    pub(super) fn read(&self, name: Symbol) -> bool {
        self.note(name, Use::Read)
    }

    pub(super) fn stored(&self, name: Symbol) -> bool {
        self.note(name, Use::Stored)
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

    /// The scope that gives the names in a method a meaning. In Python and JavaScript the class does
    /// not: a method finds `k` of its class only as `self.k`.
    fn scope_outside_class(&self, il: &Il, method: NodeId) -> Option<NodeId> {
        let mut scope = self.scope_of(il, method)?;
        let classes = self.classes.get_or_init(|| {
            let classes = il.units.iter().filter(|unit| unit.kind == UnitKind::Class);
            classes.map(|unit| unit.root).collect()
        });
        while classes.contains(&scope) {
            scope = self.scope_of(il, scope)?;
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
/// and their uses, or else the source. The flag says that it is the source. With `few` values only
/// the source says enough.
pub(crate) fn outer_names(
    il: &Il,
    interner: &Interner,
    facts: &StrictFacts,
    root: NodeId,
    kind: UnitKind,
    name: Option<&str>,
    few: bool,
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
    let span = il.node(root).span;
    let decorated = facts.has_scoped_decorators(span).then_some(span);
    facts.outer.decorated.set(decorated);
    let names = names_and_place(il, interner, facts, root, kind, name, few);
    facts.outer.decorated.set(None);
    names
}

fn names_and_place(
    il: &Il,
    interner: &Interner,
    facts: &StrictFacts,
    root: NodeId,
    kind: UnitKind,
    name: Option<&str>,
    few: bool,
) -> Option<(OuterNames, bool)> {
    let source = || {
        let undefined = |word: &str| facts.outer.redefines(il, word);
        let shared = facts.outer.shares_variables(il, root);
        let plain = !facts.is_more_than_its_body(il.node(root).span);
        (shared && plain).then(|| same_source::digest(il, root, name, undefined))?
    };
    let by_names = names_and_uses(il, interner, facts, root, kind, few);
    let by_source = few || by_names.is_none_or(|it| it.is_unordered);
    let known = by_names.filter(|it| it.reach != Reach::Class);
    if let Some(Names {
        mut names, reach, ..
    }) = known
    {
        if by_source {
            names = nose_il::unread_hash(names, source()?);
        }
        let scope = match reach {
            Reach::Everywhere => Some(OuterNames::EVERYWHERE),
            Reach::Directory => Some(OuterNames::DIRECTORY),
            _ => facts
                .outer
                .scope_outside_class(il, root)
                .map(|scope| place(il, scope)),
        };
        return Some((
            OuterNames {
                names,
                scope: scope?,
            },
            by_source,
        ));
    }
    // The same scope gives all names their meaning, so the source alone says enough.
    let by_names = by_names.filter(|it| !it.is_unordered);
    let by_source = by_names.is_none();
    let names = by_names.map(|it| it.names).or_else(source)?;
    let scope = facts.outer.scope_of(il, root)?;
    let scope = place(il, scope);
    Some((OuterNames { names, scope }, by_source))
}

fn place(il: &Il, scope: NodeId) -> (u32, u32) {
    (il.node(scope).span.start_byte, scope.0)
}

/// How far the outer names of a function mean the same.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reach {
    /// In the class or whatever else is directly around the function.
    Class,
    /// In the function or file around the class too.
    File,
    /// In the files of one directory.
    Directory,
    /// In every file.
    Everywhere,
}

impl Reach {
    fn of(il: &Il, facts: &StrictFacts, root: NodeId, names: &[(String, Use)]) -> Self {
        let js = matches!(il.meta.lang, Lang::JavaScript | Lang::TypeScript);
        if !js && il.meta.lang != Lang::Python || facts.outer.decorated.get().is_some() {
            return Self::Class;
        }
        let span = il.node(root).span;
        let source = il.source.as_deref().map(|source| source.bytes());
        let source = source.and_then(|it| it.get(span.start_byte as usize..span.end_byte as usize));
        let Some(source) = source else {
            return Self::Class;
        };
        // `self.__a` and `this.#a` are another field in each class.
        let private = |at: &[u8]| match at {
            [b'.', b'#', ..] => js,
            [b'.', b'_', b'_', name @ ..] => !js && !is_dunder(name),
            _ => false,
        };
        let of_class = |(name, _): &(String, Use)| matches!(name.as_str(), "super" | "__class__");
        if names.iter().any(of_class) || (0..source.len()).any(|at| private(&source[at..])) {
            return Self::Class;
        }
        match names.iter().all(|(name, _)| is_global(il, name)) {
            true => Self::Everywhere,
            false => Self::File,
        }
    }
}

/// Whether `__a__` goes on like this after its first two characters.
fn is_dunder(name: &[u8]) -> bool {
    let end = name
        .iter()
        .position(|c| !c.is_ascii_alphanumeric() && *c != b'_');
    name[..end.unwrap_or(name.len())].ends_with(b"__")
}

/// Whether the language gives `name` its meaning, and the file no other one. The `this` of a method
/// is the object that it is called on, like a parameter; other functions with it are refused.
pub(super) fn is_global(il: &Il, name: &str) -> bool {
    let js = matches!(il.meta.lang, Lang::JavaScript | Lang::TypeScript);
    js && name == "this"
        || !il.global_names.is_empty()
            && il
                .global_names
                .binary_search(&stable_symbol_hash(name))
                .is_ok()
}

/// The outer names of `root` and their uses, if nothing else keeps it from a proof.
fn names_of(
    il: &Il,
    interner: &Interner,
    facts: &StrictFacts,
    root: NodeId,
) -> Option<Vec<(String, Use)>> {
    *facts.outer.names.borrow_mut() = Some(FxHashSet::default());
    let has_forms = parameter_forms(il, interner, root).is_some_and(|forms| forms != 0);
    facts.outer.root.set(has_forms.then_some(root));
    let safe = strict_exact_safe_tree(il, interner, facts, root);
    facts.outer.root.set(None);
    let names = facts.outer.names.borrow_mut().take()?;
    let text = |(name, how): &(Symbol, Use)| (interner.resolve(*name).to_string(), *how);
    let mut names: Vec<(String, Use)> = names.iter().map(text).collect();
    names.sort_unstable();
    safe.then_some(names)
}

/// What the outer names of a function are.
#[derive(Clone, Copy)]
struct Names {
    /// A hash of the names, their uses and their meanings.
    names: u64,
    reach: Reach,
    /// The function reads a variable between calls or writes, and the hash does not say when.
    is_unordered: bool,
}

/// The outer names of `root` with their uses, and where they mean the same.
fn names_and_uses(
    il: &Il,
    interner: &Interner,
    facts: &StrictFacts,
    root: NodeId,
    kind: UnitKind,
    few: bool,
) -> Option<Names> {
    let source = il.source.as_deref()?;
    let read = names_of(il, interner, facts, root);
    let by_source = read.is_none();
    let names = match read {
        Some(names) => names,
        None => every_name(il, interner, root)?,
    };
    let forms = parameter_forms(il, interner, root).unwrap_or(0);
    let is_plain = names.is_empty() && forms == 0 && facts.outer.decorated.get().is_none();
    if is_plain && !by_source && !few {
        return None;
    }
    let lookup = meaning::Lookup {
        il,
        interner,
        facts,
    };
    let meanings = lookup.meanings(root, &names);
    // The value of a global name does not change.
    let varies = |(at, (name, how)): (usize, &(String, Use))| {
        let meaning = meanings.get(at).copied().flatten();
        *how == Use::Read && !is_global(il, name) && !meaning.is_some_and(|it| it.is_constant)
    };
    let is_unordered = by_source || names.iter().enumerate().any(varies) && changes_state(il, root);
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
    let function = source.bytes().get(span.start_byte as usize..)?;
    let of_type = belongs_to_type(il.meta.lang, function)
        && (!js || names.iter().any(|(name, _)| name == "this"));
    let known: Option<Vec<_>> = meanings.into_iter().collect();
    // A decorator says as much as the body does.
    let known = known.and_then(|mut known| {
        if facts.outer.decorated.get().is_some() {
            let names = decorators::names(source.bytes(), span.start_byte as usize)?;
            let meanings = lookup.meanings(root, &names).into_iter();
            known.extend(meanings.collect::<Option<Vec<_>>>()?);
        }
        Some(known)
    });
    if by_source && known.is_none() {
        return None;
    }
    let reach = match &known {
        Some(known) if known.iter().any(|it| it.in_file) => Reach::File,
        Some(known) if known.iter().any(|it| it.in_directory) => Reach::Directory,
        Some(_) => Reach::Everywhere,
        None => Reach::of(il, facts, root, &names),
    };
    let mut hash = u64::from(of_type) | forms << 1;
    for step in steps_in_order(il, interner, root) {
        hash = nose_il::unread_hash(hash, step);
    }
    for (name, how) in names {
        hash = nose_il::unread_hash(hash, stable_symbol_hash(&name));
        hash = nose_il::unread_hash(hash, how as u64);
    }
    for meaning in known.into_iter().flatten() {
        hash = nose_il::unread_hash(hash, meaning.hash);
    }
    Some(Names {
        names: hash,
        reach,
        is_unordered,
    })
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

/// `root` and all nodes below it.
fn nodes_of(il: &Il, root: NodeId) -> Vec<NodeId> {
    let mut nodes = vec![root];
    let mut at = 0;
    while let Some(&node) = nodes.get(at) {
        nodes.extend(il.children(node));
        at += 1;
    }
    nodes
}

/// The calls, the reads of fields and elements, and the ends of the loops of the function in source
/// order. The fingerprint says nothing about the order of two calls whose results are both held,
/// and little about a held read that a call or a loop stands behind.
fn steps_in_order(il: &Il, interner: &Interner, root: NodeId) -> Vec<u64> {
    const LOOP_START: u64 = 1;
    const LOOP_END: u64 = 2;
    let mut steps = Vec::new();
    for node in nodes_of(il, root) {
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

/// Whether the implicit receiver is the type instead of an instance: Swift's `static func`,
/// JavaScript's `static name()` and Ruby's `def self.name`. A constructor makes its receiver.
fn belongs_to_type(lang: Lang, function: &[u8]) -> bool {
    let head = &function[..function.len().min(400)];
    let head = String::from_utf8_lossy(head);
    match lang {
        Lang::Swift => {
            let head = head.split("func").next().unwrap_or("");
            head.split_whitespace()
                .any(|word| matches!(word, "static" | "class"))
        }
        Lang::JavaScript | Lang::TypeScript => {
            let mut words = head.split('(').next().unwrap_or("").split_whitespace();
            words.any(|word| matches!(word, "static" | "constructor"))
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
