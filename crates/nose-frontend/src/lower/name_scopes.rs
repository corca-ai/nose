//! What the names in a file stand for: the types with their members, the imports and the package.
//! See [`nose_il::NameScope`]. A name that this cannot tell is left out or marked unknown, and
//! then functions that use it are compared only with others of the same scope.
use super::flat_tree::FlatTree;
use super::*;
use nose_il::{unread_hash, Beyond, Definition, DefinitionKind, NameScope};
use rustc_hash::{FxHashMap, FxHashSet};

mod c;
mod go;
mod java;
mod js;
mod python;
mod ruby;
mod rust;
mod swift;

pub(super) fn record_name_scopes(il: &mut Il, tree: &FlatTree, src: &[u8]) {
    let scan = match il.meta.lang {
        Lang::C => c::scan as fn(&mut Scan),
        Lang::Go => go::scan,
        Lang::Java => java::scan,
        Lang::JavaScript | Lang::TypeScript => js::scan,
        Lang::Python => python::scan,
        Lang::Ruby => ruby::scan,
        Lang::Rust => rust::scan,
        Lang::Swift => swift::scan,
        _ => return,
    };
    let whole = tree.items[0].end_byte.max(src.len() as u32);
    let mut scopes = Scan {
        tree,
        src,
        path: &il.meta.path,
        types: FxHashMap::default(),
        scopes: vec![NameScope::new((0, whole), 0)],
    };
    scan(&mut scopes);
    let found = scopes.finish();
    il.edit().name_scopes = found;
}

struct Scan<'a, 't> {
    tree: &'a FlatTree<'t>,
    src: &'a [u8],
    path: &'a str,
    /// In the order of the source.
    scopes: Vec<NameScope>,
    /// What tells the types with the same name apart, by the scope and the name.
    types: FxHashMap<(usize, u64), u64>,
}

impl<'a, 't> Scan<'a, 't> {
    fn text(&self, node: TsNode) -> &'a str {
        let src: &'a [u8] = self.src;
        std::str::from_utf8(&src[node.byte_range()]).unwrap_or("")
    }

    fn has_text(&self, text: &str) -> bool {
        memchr::memmem::find(self.src, text.as_bytes()).is_some()
    }

    /// A hash of the words and signs of a node, whatever stands between them.
    fn hash(&self, node: TsNode) -> u64 {
        hash_words(self.text(node))
    }

    fn name(&self, node: TsNode) -> u64 {
        stable_symbol_hash(self.text(node))
    }

    fn define(&mut self, scope: usize, name: TsNode, kind: DefinitionKind) {
        let name = self.name(name);
        self.scopes[scope].define(name, kind);
    }

    /// A hash of a type as seen from `scope`: what it says and what the names in it stand for.
    fn type_hash(&self, scope: usize, node: TsNode) -> u64 {
        let words = self
            .text(node)
            .split(|c: char| !c.is_alphanumeric() && c != '_');
        let words = words.filter(|word| !word.is_empty());
        words.fold(self.hash(node), |hash, word| {
            unread_hash(hash, self.type_named(scope, stable_symbol_hash(word)))
        })
    }

    /// What `name` stands for in a type in `scope`, or 0 if nothing in the file says it.
    fn type_named(&self, mut scope: usize, name: u64) -> u64 {
        loop {
            match self.types.get(&(scope, name)) {
                Some(&found) => return found,
                None if scope == 0 => return 0,
                None => scope = self.scopes[scope].parent as usize,
            }
        }
    }

    /// The scope around a node, not the one that the node itself opens.
    fn scope_around(&self, node: TsNode) -> usize {
        let range = (node.start_byte() as u32, node.end_byte() as u32);
        let after = self.scopes.partition_point(|it| it.start <= range.0);
        let mut at = after.saturating_sub(1);
        while at != 0 && !self.scopes[at].contains(range) {
            at = self.scopes[at].parent as usize;
        }
        at
    }

    /// Add the scope of `body`. The scan visits the outer ones first.
    fn open(&mut self, body: TsNode, parent: usize) -> usize {
        let range = (body.start_byte() as u32, body.end_byte() as u32);
        self.scopes.push(NameScope::new(range, parent as u32));
        self.scopes.len() - 1
    }

    fn finish(mut self) -> Vec<NameScope> {
        for scope in &mut self.scopes {
            scope.names.sort_unstable_by_key(|it| it.name);
        }
        self.scopes
    }
}

fn child_of_kind<'t>(node: TsNode<'t>, kinds: &[&str]) -> Option<TsNode<'t>> {
    let children = (0..node.child_count() as u32).filter_map(|at| node.child(at));
    children.into_iter().find(|it| kinds.contains(&it.kind()))
}

/// Whether the modifiers before a declaration have one of these words.
fn has_modifier(scan: &Scan, node: TsNode, words: &[&str]) -> bool {
    child_of_kind(node, &["modifiers"]).is_some_and(|modifiers| {
        let mut text = scan.text(modifiers).split_whitespace();
        text.any(|word| words.contains(&word))
    })
}

fn hash_words(text: &str) -> u64 {
    let words = text.split_whitespace();
    words.fold(0, |hash, word| unread_hash(hash, stable_symbol_hash(word)))
}

/// Whether the value is written out: no name, no call.
fn is_literal(node: TsNode) -> bool {
    node.child_count() == 0 && !node.kind().contains("identifier")
        || node.kind().contains("string")
        || node.kind() == "character_literal"
        || matches!(node.kind(), "unary_expression" | "prefix_expression")
            && node
                .named_child(0)
                .is_some_and(|inner| inner.child_count() == 0 && is_literal(inner))
}
