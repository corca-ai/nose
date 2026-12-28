//! What the outer names of a function stand for, wherever the function is.
//!
//! A name is looked up from the function outwards, as the language does it. If it stands for a
//! function of the file, then for what that function does: its source and what the names in it
//! stand for. A name without a meaning here ties its function to the scope that it is in.
use super::following::Following;
use super::*;
use nose_il::{
    is_language_name, scopes_around, unread_hash, Beyond, Definition, DefinitionKind, NameScope,
};

/// Functions that use each other this far are not followed.
const MAX_DEPTH: usize = 24;

/// Methods of every Java object, also of one whose type declares no parent.
const JAVA_OBJECT: &[&str] = &[
    "clone",
    "equals",
    "getClass",
    "hashCode",
    "notify",
    "notifyAll",
    "toString",
    "wait",
];

#[derive(Clone, Copy)]
pub(super) struct Meaning {
    pub hash: u64,
    /// Whether it stands for the same value all the time.
    pub is_constant: bool,
    /// Whether the meaning is the same only in one directory.
    pub in_directory: bool,
    /// Whether it is the same only in one file.
    pub in_file: bool,
}

impl Meaning {
    pub(super) fn constant(hash: u64) -> Self {
        Self {
            hash,
            is_constant: true,
            in_directory: false,
            in_file: false,
        }
    }
}

/// The functions of a file by their first byte, and what is known of the ones asked for.
#[derive(Default)]
pub(super) struct Functions {
    roots: OnceCell<FxHashMap<u32, (NodeId, Option<Symbol>)>>,
    meanings: RefCell<FxHashMap<u32, Option<Meaning>>>,
    pub(super) codes: RefCell<FxHashMap<u32, u64>>,
    /// The digests of their sources.
    pub(super) sources: RefCell<FxHashMap<NodeId, Option<u64>>>,
    /// The functions whose meaning is being found.
    open: RefCell<Following>,
}

pub(super) struct Lookup<'a> {
    pub il: &'a Il,
    pub interner: &'a Interner,
    pub facts: &'a StrictFacts<'a>,
}

impl<'a> Lookup<'a> {
    /// The meaning of each name in the function at `root`, or `None` for an unknown one.
    pub(super) fn meanings(&self, root: NodeId, names: &[(String, Use)]) -> Vec<Option<Meaning>> {
        if self.il.name_scopes.is_empty() {
            return vec![None; names.len()];
        }
        let start = self.il.node(root).span.start_byte;
        self.functions().open.borrow_mut().enter(start);
        let found = names.iter().map(|(name, _)| self.meaning(root, name));
        let found = found.collect();
        if self.functions().open.borrow_mut().leave() {
            self.functions().meanings.borrow_mut().insert(start, None);
        }
        found
    }

    pub(super) fn functions(&self) -> &'a Functions {
        &self.facts.outer.functions
    }

    fn range(&self, node: NodeId) -> (u32, u32) {
        let span = self.il.node(node).span;
        (span.start_byte, span.end_byte)
    }

    fn meaning(&self, root: NodeId, name: &str) -> Option<Meaning> {
        let lang = self.il.meta.lang;
        let name = name.trim_end_matches("\\new").trim_end_matches('!');
        if is_global(self.il, name) {
            return Some(Meaning::constant(stable_symbol_hash(name)));
        }
        match (lang, name) {
            (Lang::Java, "this") | (Lang::Rust | Lang::Swift, "self") => {
                self.receiver(root, name).map(Meaning::constant)
            }
            (Lang::Java, "super") => match self.type_around(root)?.beyond {
                Beyond::From(parents) => Some(Meaning::constant(parents)),
                _ => None,
            },
            (Lang::Python, "super") => parents(self.il, self.facts, root).map(|parents| Meaning {
                in_file: true,
                ..Meaning::constant(parents)
            }),
            (Lang::Rust, "Self") => {
                let of_type = self.type_around(root)?;
                let around = &self.il.name_scopes[of_type.parent as usize];
                let definitions = around.definitions(of_type.owner);
                (!definitions.is_empty())
                    .then(|| self.defined(around, definitions))
                    .flatten()
            }
            (_, "super" | "Self") => None,
            // The whole name of a type says which one it is.
            (Lang::Java, _) if is_whole_name(name) => {
                Some(Meaning::constant(stable_symbol_hash(name)))
            }
            (Lang::Ruby, _) => self.ruby(root, name),
            (Lang::Rust, _) if name.contains("::") => self.rust_path(root, name),
            _ => self.named(root, name),
        }
    }

    /// The body of the type that `root` is a member of.
    fn type_around(&self, root: NodeId) -> Option<&'a NameScope> {
        let range = self.range(root);
        scopes_around(&self.il.name_scopes, range).find(|&scope| {
            let is_module = self.il.meta.lang == Lang::Rust && scope.owner == 0;
            !is_module && !std::ptr::eq(scope, &self.il.name_scopes[0])
        })
    }

    /// Look `name` up in the scopes around `root`.
    fn named(&self, root: NodeId, name: &str) -> Option<Meaning> {
        let lang = self.il.meta.lang;
        let hash = stable_symbol_hash(name);
        // Nobody gives a variable the name of a type, or a type the name of an imported one.
        let is_type = matches!(lang, Lang::Java | Lang::Swift)
            && name.starts_with(|c: char| c.is_uppercase())
            && name.contains(|c: char| c.is_lowercase());
        let around_root = self.function_around(root);
        let (mut hidden, mut depth) = (0, 0);
        let mut near = false;
        for scope in scopes_around(&self.il.name_scopes, self.range(root)) {
            let is_file = std::ptr::eq(scope, &self.il.name_scopes[0]);
            // A variable of a function between the scope and `root` may have the name.
            if !is_type && around_root.is_some_and(|function| scope.contains(function)) {
                return None;
            }
            if lang == Lang::Rust && scope.owner != 0 {
                continue;
            }
            let definitions = scope.definitions(hash);
            if !definitions.is_empty() {
                let found = self.defined(scope, definitions)?;
                let is_import = |it: &Definition| matches!(it.kind, DefinitionKind::Import(_));
                let around = if is_type {
                    0
                } else if definitions.iter().all(is_import) {
                    // It is the same member from any depth, unless a parent hides it.
                    hidden
                } else {
                    unread_hash(hidden, depth)
                };
                return Some(Meaning {
                    hash: unread_hash(around, found.hash),
                    in_directory: found.in_directory || near,
                    ..found
                });
            }
            if is_file {
                break;
            }
            depth += 1;
            match scope.beyond {
                _ if is_type => {}
                Beyond::Nowhere if lang == Lang::Java && JAVA_OBJECT.contains(&name) => {
                    return Some(Meaning::constant(unread_hash(depth, hash)));
                }
                Beyond::Nowhere => {}
                Beyond::From(parents) => hidden = unread_hash(hidden, parents),
                Beyond::Directory(shown) if lang == Lang::Rust => {
                    hidden = unread_hash(hidden, shown);
                    near = true;
                }
                Beyond::Unknown if is_language_name(lang, name) => {}
                Beyond::Unknown | Beyond::Directory(_) => return None,
            }
        }
        let beyond = self.il.name_scopes[0].beyond;
        if is_language_name(lang, name) {
            // An import of everything can hide the name.
            return match (lang, beyond) {
                (Lang::Rust, Beyond::Unknown) => None,
                (Lang::Rust, _) => {
                    let (imports, in_directory) = match beyond {
                        Beyond::From(imports) => (imports, near),
                        Beyond::Directory(imports) => (imports, true),
                        _ => (0, near),
                    };
                    let around = unread_hash(hidden, imports);
                    let around = if around == unread_hash(0, 0) {
                        0
                    } else {
                        around
                    };
                    Some(Meaning {
                        in_directory,
                        ..Meaning::constant(unread_hash(around, hash))
                    })
                }
                _ => Some(Meaning::constant(hash)),
            };
        }
        // `use a::*` does not say that `a` has the name.
        if lang == Lang::Rust {
            return None;
        }
        let is_member = lang == Lang::Java && name.starts_with(|c: char| c.is_lowercase());
        let (from, in_directory) = match beyond {
            // A package has no members but its types.
            Beyond::From(_) if is_member => (self.il.name_scopes[0].terms, false),
            Beyond::From(from) => (from, false),
            Beyond::Directory(from) => (from, true),
            Beyond::Nowhere | Beyond::Unknown => return None,
        };
        let around = if is_type {
            0
        } else {
            unread_hash(hidden, depth)
        };
        Some(Meaning {
            hash: unread_hash(around, unread_hash(from, hash)),
            is_constant: is_type,
            in_directory: in_directory || near,
            in_file: false,
        })
    }

    /// The innermost function that `root` is in.
    fn function_around(&self, root: NodeId) -> Option<(u32, u32)> {
        let build = || crate::units::build_parent_index(self.il);
        let parents = self.facts.outer.parents.get_or_init(build);
        let up = |node: &NodeId| parents[node.0 as usize];
        std::iter::successors(up(&root), up)
            .find(|&node| matches!(self.il.kind(node), NodeKind::Func | NodeKind::Lambda))
            .map(|node| self.range(node))
    }

    pub(super) fn defined(&self, scope: &NameScope, definitions: &[Definition]) -> Option<Meaning> {
        let mut all = Meaning::constant(0);
        for definition in definitions {
            let one = match definition.kind {
                DefinitionKind::Type(hash)
                | DefinitionKind::Import(hash)
                | DefinitionKind::Constant(hash) => Meaning::constant(hash),
                DefinitionKind::Field(of_type) => Meaning {
                    is_constant: false,
                    ..Meaning::constant(unread_hash(scope.terms, of_type))
                },
                DefinitionKind::Function(start) => match self.function(start) {
                    Some(meaning) => meaning,
                    None if scope.identity != 0 => {
                        let code = self.code_of(definition.kind)?;
                        let member = unread_hash(scope.identity, definition.name);
                        Meaning::constant(unread_hash(member, code))
                    }
                    None => return None,
                },
                DefinitionKind::Member(..) => {
                    let code = self.code_of(definition.kind)?;
                    let member = unread_hash(scope.identity, definition.name);
                    Meaning::constant(unread_hash(member, code))
                }
                DefinitionKind::Unknown => return None,
            };
            all.hash = unread_hash(all.hash, one.hash);
            all.is_constant &= one.is_constant;
            all.in_directory |= one.in_directory;
            all.in_file |= one.in_file;
        }
        Some(all)
    }

    /// What the function that starts at this byte does.
    fn function(&self, start: u32) -> Option<Meaning> {
        const ITSELF: u64 = 0x17_5E1F;
        let functions = self.functions();
        if functions.open.borrow().is_last(start) {
            return Some(Meaning::constant(ITSELF));
        }
        if functions.open.borrow_mut().meets(start) {
            return None;
        }
        if let Some(&known) = functions.meanings.borrow().get(&start) {
            return known;
        }
        if functions.open.borrow().depth() > MAX_DEPTH {
            return None;
        }
        let found = self.follow(start);
        // `follow` knows already if the function is part of a circle.
        let mut meanings = functions.meanings.borrow_mut();
        *meanings.entry(start).or_insert(found)
    }

    pub(super) fn root(&self, start: u32) -> Option<(NodeId, Option<Symbol>)> {
        let il = self.il;
        let roots = self.functions().roots.get_or_init(|| {
            let functions = il
                .units
                .iter()
                .filter(|unit| matches!(unit.kind, UnitKind::Function | UnitKind::Method));
            functions
                .map(|unit| (self.range(unit.root).0, (unit.root, unit.name)))
                .collect()
        });
        roots.get(&start).copied()
    }

    fn follow(&self, start: u32) -> Option<Meaning> {
        let (il, facts) = (self.il, self.facts);
        let (root, name) = self.root(start)?;
        // Its imports would have to start from the same place.
        let (start, end) = self.range(root);
        let is_inside = |it: &nose_il::UnreadSource| (start..end).contains(&it.start_byte);
        let mut inside = il.unread.iter().filter(|it| is_inside(it));
        if inside.any(|it| it.kind == nose_il::UnreadKind::Place) {
            return None;
        }
        let name = name.map(|name| self.interner.resolve(name));
        let source = facts.outer.source_of(il, self.interner, root, name)?;
        let mut names = names_of(il, self.interner, facts, root)?;
        let mut all = Meaning::constant(source);
        // The source does not tell what the functions do that are known to be called.
        for node in nodes_of(il, root) {
            let (NodeKind::Var, Payload::Name(name)) = (il.kind(node), il.node(node).payload)
            else {
                continue;
            };
            let name = self.interner.resolve(name);
            if names.iter().any(|(known, _)| known == name) {
                continue;
            }
            match self.imported(name) {
                Some(import) => all.hash = unread_hash(all.hash, import.hash),
                None => names.push((name.to_string(), Use::Called)),
            }
        }
        for meaning in self.meanings(root, &names) {
            let meaning = meaning?;
            all.hash = unread_hash(all.hash, meaning.hash);
            all.in_directory |= meaning.in_directory;
            all.in_file |= meaning.in_file;
        }
        Some(all)
    }

    /// The meaning of a name that the file only imports.
    fn imported(&self, name: &str) -> Option<Meaning> {
        let hash = stable_symbol_hash(name);
        let (file, inner) = self.il.name_scopes.split_first()?;
        let definitions = file.definitions(hash);
        let is_import = |it: &Definition| matches!(it.kind, DefinitionKind::Import(_));
        let is_only = !definitions.is_empty()
            && definitions.iter().all(is_import)
            && inner.iter().all(|scope| scope.definitions(hash).is_empty());
        is_only.then(|| self.defined(file, definitions))?
    }

    /// What the receiver of the method at `root` is to it: the members that it uses.
    fn receiver(&self, root: NodeId, name: &str) -> Option<u64> {
        let il = self.il;
        let is_receiver = |node: NodeId| {
            il.kind(node) == NodeKind::Var
                && matches!(il.node(node).payload, Payload::Name(it) if self.interner.resolve(it) == name)
        };
        let mut members = Vec::new();
        let mut is_passed_on = false;
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            for (at, &kid) in il.children(node).iter().enumerate() {
                if !is_receiver(kid) {
                    stack.push(kid);
                    continue;
                }
                match (il.kind(node), il.node(node).payload) {
                    (NodeKind::Field, Payload::Name(member)) if at == 0 => {
                        members.push(self.interner.resolve(member));
                    }
                    (NodeKind::Return, _) => {}
                    _ => is_passed_on = true,
                }
            }
        }
        members.sort_unstable();
        members.dedup();
        let of_type = self.type_around(root)?;
        let mut hash = 0;
        if is_passed_on {
            if of_type.identity == 0 {
                return None;
            }
            hash = of_type.identity;
        }
        for member in members {
            hash = unread_hash(hash, self.member(of_type, member)?.hash);
        }
        Some(hash)
    }

    fn member(&self, of_type: &NameScope, name: &str) -> Option<Meaning> {
        let hash = stable_symbol_hash(name);
        let definitions = of_type.definitions(hash);
        if !definitions.is_empty() {
            return self.defined(of_type, definitions);
        }
        match of_type.beyond {
            Beyond::From(parents) if self.il.meta.lang == Lang::Java => {
                Some(Meaning::constant(unread_hash(parents, hash)))
            }
            Beyond::Nowhere if JAVA_OBJECT.contains(&name) => Some(Meaning::constant(hash)),
            _ => None,
        }
    }

    /// What the path means if `name`, its first part, can only be a crate.
    fn of_crate(&self, root: NodeId, name: &str, path: &str) -> Option<Meaning> {
        let is_name = name.starts_with(|c: char| c.is_lowercase());
        if !is_name
            || matches!(name, "crate" | "self" | "super")
            || is_language_name(Lang::Rust, name)
        {
            return None;
        }
        let name = stable_symbol_hash(name);
        let mut hash = stable_symbol_hash(path);
        let mut in_directory = false;
        for scope in scopes_around(&self.il.name_scopes, self.range(root)) {
            if scope.owner != 0 {
                continue;
            }
            match scope.beyond {
                _ if !scope.definitions(name).is_empty() => return None,
                Beyond::Nowhere => {}
                // An import of everything can bring a module of the name.
                Beyond::From(imports) => hash = unread_hash(hash, imports),
                Beyond::Directory(imports) => {
                    hash = unread_hash(hash, imports);
                    in_directory = true;
                }
                Beyond::Unknown => return None,
            }
        }
        Some(Meaning {
            in_directory,
            ..Meaning::constant(hash)
        })
    }

    /// `Type::name` with a type of the file, of the standard library or of the language.
    fn rust_path(&self, root: NodeId, path: &str) -> Option<Meaning> {
        let (first, rest) = path.split_once("::")?;
        let scopes = || {
            let around = scopes_around(&self.il.name_scopes, self.range(root));
            around.filter(|scope| scope.owner == 0)
        };
        let rest_hash = stable_symbol_hash(rest);
        if first == "Self" {
            let of_type = self.type_around(root).filter(|scope| scope.owner != 0)?;
            let definitions = of_type.definitions(rest_hash);
            return (!definitions.is_empty())
                .then(|| self.defined(of_type, definitions))
                .flatten();
        }
        if matches!(first, "std" | "core" | "alloc") {
            return Some(Meaning::constant(stable_symbol_hash(path)));
        }
        let owner = stable_symbol_hash(first);
        for scope in scopes() {
            let blocks = self.il.name_scopes.iter().filter(|block| {
                let parent = &self.il.name_scopes[block.parent as usize];
                block.owner == owner && std::ptr::eq(parent, scope)
            });
            for block in blocks {
                let definitions = block.definitions(rest_hash);
                if !definitions.is_empty() {
                    return self.defined(block, definitions);
                }
            }
        }
        if let Some(of_crate) = self.of_crate(root, first, path) {
            return Some(of_crate);
        }
        let of_type = self.named(root, first)?;
        // `Kind::Variant` is part of the type; `Kind::parse` could stand in any file.
        let is_defined = scopes().any(|scope| {
            let mut definitions = scope.definitions(owner).iter();
            definitions.any(|it| matches!(it.kind, DefinitionKind::Type(_)))
        });
        let is_variant = rest.starts_with(|c: char| c.is_uppercase()) && !rest.contains("::");
        (!is_defined || is_variant).then(|| Meaning {
            hash: unread_hash(of_type.hash, rest_hash),
            ..of_type
        })
    }
}

/// Whether it is a type of Java with its package: `java.io.File`.
fn is_whole_name(name: &str) -> bool {
    let is_type = |name: &str| name.starts_with(|c: char| c.is_uppercase());
    let is_package = |name: &str| name.starts_with(|c: char| c.is_lowercase());
    name.rsplit_once('.')
        .is_some_and(|(package, last)| is_type(last) && package.split('.').all(is_package))
}
