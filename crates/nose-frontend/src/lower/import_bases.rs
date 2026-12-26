//! Imports whose meaning depends on the place of the file: `from .a import go`, `import "./a"`,
//! `use crate::go`. The same words in another directory can name another function, so each use of
//! such a name is recorded beside the unread source, which exact claims compare.
use super::flat_tree::FlatTree;
mod annotations;
use super::*;
use nose_il::{stable_symbol_hash, ImportBase, UnreadKind, UnreadSource};
use rustc_hash::FxHashMap;

/// What an imported name stands for.
#[derive(Clone, Copy)]
struct Import {
    base: Option<ImportBase>,
    /// Rust only: the hash of the whole path, which `m::go()` does not say.
    path: Option<u64>,
}

pub(super) fn record_import_bases(il: &mut Il, tree: &FlatTree, src: &[u8]) {
    let mut imports = Imports {
        tree,
        src,
        names: FxHashMap::default(),
        path: &il.meta.path,
        lang: il.meta.lang,
    };
    match il.meta.lang {
        Lang::Python => imports.python(),
        Lang::JavaScript | Lang::TypeScript | Lang::Vue | Lang::Svelte | Lang::Html => {
            imports.js();
        }
        Lang::Rust => imports.rust(),
        Lang::Java => imports.java(),
        _ => return,
    }
    let mut uses = match il.meta.lang {
        Lang::Java => imports.annotations(),
        Lang::Rust => [imports.uses(), imports.attributes()].concat(),
        _ => imports.uses(),
    };
    if il.meta.lang == Lang::Python {
        imports.defaults(&il.global_names, &mut uses);
    }
    if uses.is_empty() {
        return;
    }
    let unread = &mut il.edit().unread;
    unread.append(&mut uses);
    unread.sort_by_key(|piece| piece.start_byte);
}

struct Imports<'a, 't> {
    tree: &'a FlatTree<'t>,
    src: &'a [u8],
    names: FxHashMap<&'a str, Import>,
    path: &'a str,
    lang: Lang,
}

impl<'a> Imports<'a, '_> {
    fn text(&self, node: TsNode) -> &'a str {
        let bytes = self.src.get(node.byte_range()).unwrap_or_default();
        std::str::from_utf8(bytes).unwrap_or_default()
    }

    fn add(&mut self, name: &'a str, base: Option<ImportBase>, path: Option<u64>) {
        self.names.insert(name, Import { base, path });
    }

    fn python(&mut self) {
        for at in self.tree.of_kind("import_from_statement") {
            let node = self.tree.nodes[at];
            let module = node.child_by_field_name("module_name");
            let Some(module) = module.filter(|it| it.kind() == "relative_import") else {
                continue;
            };
            let dots = self.text(module).bytes().take_while(|&b| b == b'.').count();
            let base = Some(ImportBase::above(dots.saturating_sub(1)));
            let mut cursor = node.walk();
            for name in node.children_by_field_name("name", &mut cursor) {
                let name = name.child_by_field_name("alias").unwrap_or(name);
                self.add(self.text(name), base, None);
            }
        }
    }

    /// The IL drops the defaults of parameters. A name in one, such as `def f(a, limit=LIMIT)`,
    /// belongs to the file, unless the language or an absolute import gives it its meaning.
    fn defaults(&self, global: &[u64], uses: &mut Vec<UnreadSource>) {
        let mut names = Vec::new();
        for at in self
            .tree
            .of_kinds(["default_parameter", "typed_default_parameter"])
        {
            let value = self.tree.nodes[at].child_by_field_name("value");
            let mut stack: Vec<TsNode> = value.into_iter().collect();
            while let Some(node) = stack.pop() {
                match node.kind() {
                    "identifier" => names.push(node),
                    // `a.b`, `f(b=1)`
                    "attribute" => stack.extend(node.child_by_field_name("object")),
                    "keyword_argument" => stack.extend(node.child_by_field_name("value")),
                    _ => stack.extend(Lowering::named_children(node)),
                }
            }
        }
        if names.is_empty() {
            return;
        }
        let absolute = self.absolute_imports();
        for node in names {
            let name = self.text(node);
            let is_global = global.binary_search(&stable_symbol_hash(name)).is_ok();
            if is_global || self.names.contains_key(name) {
                continue;
            }
            let (kind, text) = match absolute.get(name) {
                Some(&path) => (UnreadKind::Meaning, path),
                None => (UnreadKind::Place, ImportBase::FILE.code()),
            };
            let start_byte = node.start_byte() as u32;
            uses.push(UnreadSource {
                start_byte,
                kind,
                text,
            });
        }
    }

    /// The names from `import a.b` and `from a import b` in Python, with the path of each.
    fn absolute_imports(&self) -> FxHashMap<&'a str, u64> {
        let mut found = FxHashMap::default();
        for at in self
            .tree
            .of_kinds(["import_statement", "import_from_statement"])
        {
            let node = self.tree.nodes[at];
            let module = node.child_by_field_name("module_name");
            let module = module.map_or("", |module| self.text(module));
            let mut cursor = node.walk();
            for part in node.children_by_field_name("name", &mut cursor) {
                let alias = part.child_by_field_name("alias");
                let path = part.child_by_field_name("name").unwrap_or(part);
                let path = stable_symbol_hash(&format!("{module}:{}", self.text(path)));
                let name = alias.map_or_else(
                    || self.text(part).split('.').next().unwrap_or_default(),
                    |alias| self.text(alias),
                );
                found.insert(name, path);
            }
        }
        found
    }

    fn js(&mut self) {
        for at in self.tree.of_kind("import_statement") {
            let source = self.tree.nodes[at].child_by_field_name("source");
            let source = source.map_or("", |source| self.text(source));
            let mut rest = source.trim_start_matches(['"', '\'']);
            if !rest.starts_with('.') {
                continue;
            }
            let mut levels = 0;
            while let Some(above) = rest.strip_prefix("../") {
                (rest, levels) = (above, levels + 1);
            }
            for name in self.tree.named_in(at) {
                if self.tree.nodes[name].kind() == "identifier" {
                    let base = Some(ImportBase::above(levels));
                    self.add(self.text(self.tree.nodes[name]), base, None);
                }
            }
        }
    }

    fn rust(&mut self) {
        for at in self.tree.of_kind("use_declaration") {
            let node = self.tree.nodes[at];
            let mut around = self.tree.parents(node);
            let is_inside = around.any(|it| it.kind() == "mod_item");
            let Some(tree) = node.child_by_field_name("argument") else {
                continue;
            };
            let mut stack = vec![(tree, String::new())];
            while let Some((part, before)) = stack.pop() {
                self.rust_use(part, before, is_inside, &mut stack);
            }
        }
    }

    fn rust_use<'n>(
        &mut self,
        part: TsNode<'n>,
        before: String,
        is_inside: bool,
        stack: &mut Vec<(TsNode<'n>, String)>,
    ) {
        let join = |path: &str| match (before.as_str(), path) {
            (_, "") => before.clone(),
            ("", _) => path.to_string(),
            (_, "self") => before.clone(),
            _ => format!("{before}::{path}"),
        };
        let field = |name| part.child_by_field_name(name);
        let path_of = |field: Option<TsNode>| field.map_or("", |path| self.text(path));
        let (path, name) = match part.kind() {
            "use_list" => {
                let children = Lowering::named_children(part).into_iter();
                stack.extend(children.map(|child| (child, before.clone())));
                return;
            }
            "scoped_use_list" => {
                let before = join(path_of(field("path")));
                stack.extend(field("list").map(|list| (list, before)));
                return;
            }
            "use_as_clause" => (join(path_of(field("path"))), field("alias")),
            "identifier" | "self" | "scoped_identifier" => (join(self.text(part)), None),
            _ => return,
        };
        let root = path.split("::").next().unwrap_or_default();
        if matches!(root, "std" | "core" | "alloc") {
            return;
        }
        let base = match root {
            "crate" => Some(ImportBase::CRATE),
            "self" | "super" if self.is_module_of_directory(is_inside) => {
                Some(ImportBase::above(0))
            }
            "self" | "super" => Some(ImportBase::FILE),
            _ => None,
        };
        let name = match name {
            Some(alias) => self.text(alias),
            // `use a::b::{self}` names `b`, the last part of what stands before the list.
            None if self.text(part) == "self" => {
                let from = self.src;
                let start = part.start_byte();
                last_name_before(from, start)
            }
            None => self
                .text(part)
                .rsplit("::")
                .next()
                .unwrap_or_default()
                .trim(),
        };
        self.add(name, base, Some(stable_symbol_hash(&path)));
    }

    fn is_in_attribute(&self, node: TsNode) -> bool {
        self.lang == Lang::Rust
            && self
                .tree
                .parents(node)
                .any(|it| it.kind() == "attribute_item")
    }

    /// Whether `super` of the file is what `super` of its neighbours is.
    fn is_module_of_directory(&self, is_inside: bool) -> bool {
        let file = self.path.rsplit(['/', '\\']).next().unwrap_or_default();
        !is_inside && !matches!(file, "mod.rs" | "lib.rs" | "main.rs")
    }

    fn uses(&self) -> Vec<UnreadSource> {
        let mut uses = Vec::new();
        if self.names.is_empty() {
            return uses;
        }
        for at in self.tree.of_kinds(["identifier", "type_identifier"]) {
            let node = self.tree.nodes[at];
            let Some(import) = self.names.get(self.text(node)) else {
                continue;
            };
            let above = self.tree.nodes[self.tree.items[at].parent as usize];
            let is = |field| above.child_by_field_name(field) == Some(node);
            // `x.go`, `x::go` and `f(go=1)` do not use the import `go`.
            let is_member = match above.kind() {
                "attribute" => is("attribute"),
                "keyword_argument" => is("name"),
                "scoped_identifier" | "scoped_type_identifier" => is("name"),
                _ => false,
            };
            if is_member {
                continue;
            }
            let mut push = |kind, text| {
                uses.push(UnreadSource {
                    start_byte: node.start_byte() as u32,
                    kind,
                    text,
                });
            };
            if let Some(base) = import.base {
                push(UnreadKind::Place, base.code());
            }
            // `#[test]` says as little as `m::go`.
            let is_scope = above.kind().starts_with("scoped_")
                || matches!(above.kind(), "attribute" | "token_tree") && self.is_in_attribute(node);
            if let Some(path) = import.path.filter(|_| is_scope) {
                push(UnreadKind::Meaning, path);
            }
        }
        uses
    }
}

/// The name in `name::{self` before the byte `end`.
fn last_name_before(src: &[u8], end: usize) -> &str {
    let before = std::str::from_utf8(src.get(..end).unwrap_or_default()).unwrap_or_default();
    let Some((before, _)) = before.rsplit_once("::") else {
        return "";
    };
    let before = before.trim_end();
    let start = before.rfind(|c: char| !c.is_alphanumeric() && c != '_');
    &before[start.map_or(0, |at| at + 1)..]
}
