//! The type names that a Java file imports and declares.

use super::*;
use rustc_hash::FxHashMap;
use std::ops::Range;

/// Imports and type declarations of one file, by simple name.
pub(crate) struct JavaTypeNames {
    package: String,
    file: Span,
    imports: FxHashMap<String, Vec<Import>>,
    declarations: FxHashMap<String, Vec<Declaration>>,
}

struct Import {
    /// The text after `import` without whitespace: `java.util.*`, `staticorg.junit.Assert.fail`.
    path: String,
    span: Span,
}

struct Declaration {
    /// The enclosing types, each followed by a dot; `None` inside a method body.
    outer: Option<String>,
    /// Where the simple name is visible.
    scope: Range<usize>,
    extent: Range<usize>,
    superclass: Option<String>,
}

/// How a constructor call spells its class.
pub(super) enum Constructed<'a> {
    New(&'a str),
    /// `super(...)`: the superclass of the enclosing type.
    Super,
    /// `this(...)`: the enclosing type.
    This,
}

/// Collects [`JavaTypeNames`] in the order of the source.
pub(super) struct TypeNamesReader {
    names: JavaTypeNames,
    root: usize,
    /// For each type declaration so far, by node id: what the types inside it have as `outer`.
    inside: FxHashMap<usize, Option<String>>,
}

impl TypeNamesReader {
    pub(super) fn new(lo: &Lowering, root: TsNode) -> Self {
        Self {
            names: JavaTypeNames {
                package: String::new(),
                file: lo.span(root),
                imports: FxHashMap::default(),
                declarations: FxHashMap::default(),
            },
            root: root.id(),
            inside: FxHashMap::default(),
        }
    }

    /// Adds what `node` names, if it is one of [`names_types`]. `around` are its ancestors.
    pub(super) fn add(&mut self, lo: &Lowering, node: TsNode, around: &[TsNode]) {
        match node.kind() {
            "package_declaration" => {
                let name = last_named_non_comment(node).filter(|_| self.names.package.is_empty());
                if let Some(name) = name {
                    self.names.package = format!("{}.", compact(lo.text(name)));
                }
            }
            "import_declaration" => self.names.add_import(lo, node),
            _ => self.add_type(lo, node, around),
        }
    }

    fn add_type(&mut self, lo: &Lowering, node: TsNode, around: &[TsNode]) {
        let is_body = |node: &&TsNode| {
            matches!(
                node.kind(),
                "class_body"
                    | "interface_body"
                    | "enum_body"
                    | "enum_body_declarations"
                    | "annotation_type_body"
            )
        };
        let holder = around.iter().rev().find(|node| !is_body(node));
        let Some(holder) = holder.or(around.first()) else {
            return;
        };
        let outer = match self.inside.get(&holder.id()) {
            Some(outer) => outer.clone(),
            None => {
                let is_file = holder.id() == self.root && holder.kind() == "program";
                is_file.then(String::new)
            }
        };
        let name = node.child_by_field_name("name");
        let name = name.map_or("", |name| lo.text(name));
        let superclass = node
            .child_by_field_name("superclass")
            .and_then(first_named_non_comment)
            .map(|class| java_erased_type_name(lo.text(class)));
        let inner = outer.as_ref().map(|outer| format!("{outer}{name}."));
        self.inside.insert(node.id(), inner);
        let known = self.names.declarations.entry(name.to_string()).or_default();
        known.push(Declaration {
            outer,
            scope: holder.byte_range(),
            extent: node.byte_range(),
            superclass,
        });
    }

    pub(super) fn finish(self) -> JavaTypeNames {
        self.names
    }
}

pub(super) fn names_types(kind: &str) -> bool {
    matches!(kind, "package_declaration" | "import_declaration") || java_is_nested_type_decl(kind)
}

impl JavaTypeNames {
    fn add_import(&mut self, lo: &Lowering, node: TsNode) {
        let text = compact(lo.text(node));
        let path = text
            .strip_prefix("import")
            .and_then(|path| path.strip_suffix(';'));
        if let Some((path, (_, name))) = path.and_then(|path| Some((path, path.rsplit_once('.')?)))
        {
            self.imports
                .entry(name.to_string())
                .or_default()
                .push(Import {
                    path: path.to_string(),
                    span: lo.span(node),
                });
        }
    }

    /// Whether the simple name `class` can only mean `module.class`, given how it is imported.
    pub(super) fn import_resolution(&self, module: &str, class: &str) -> ImportResolution {
        let exact = format!("{module}.{class}");
        let wildcard = format!("{module}.*");
        let named = |name: &str| self.imports.get(name).into_iter().flatten();
        ImportResolution {
            exact: named(class).any(|import| import.path == exact),
            wildcard: named("*").any(|import| import.path == wildcard),
            conflict: named(class).any(|import| import.path != exact),
        }
    }

    pub(super) fn declares(&self, class: &str) -> bool {
        self.declarations.contains_key(class)
    }

    /// The package or type that holds the constructed class, with the import or the file that
    /// shows it. `None` when this file alone does not tell which class the name means.
    fn holder(&self, at: usize, class: &str) -> Option<(String, Span)> {
        let declarations = self.declarations.get(class).into_iter().flatten().rev();
        let visible = declarations.filter(|declaration| declaration.scope.contains(&at));
        if let Some(nearest) = visible.min_by_key(|declaration| declaration.scope.len()) {
            let outer = nearest.outer.as_ref()?;
            let holder = format!("{}{outer}", self.package);
            return Some((holder.trim_end_matches('.').to_string(), self.file));
        }
        let imports = self.imports.get(class)?;
        let mut types = imports
            .iter()
            .filter(|import| !import.path.starts_with("static"));
        let import = types.next().filter(|_| types.next().is_none())?;
        let (module, _) = import.path.rsplit_once('.')?;
        Some((module.to_string(), import.span))
    }

    fn enclosing_type(&self, at: usize) -> Option<(&str, &Declaration)> {
        self.declarations
            .iter()
            .flat_map(|(name, all)| all.iter().rev().map(move |one| (name.as_str(), one)))
            .filter(|(_, declaration)| declaration.extent.contains(&at))
            .min_by_key(|(_, declaration)| declaration.extent.len())
    }
}

pub(super) struct ImportResolution {
    pub(super) exact: bool,
    pub(super) wildcard: bool,
    pub(super) conflict: bool,
}

fn compact(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// The type names of the file that contains `node`.
pub(super) fn java_type_names<'l>(lo: &'l Lowering, node: TsNode) -> &'l JavaTypeNames {
    &JavaFileNames::of(lo, node).types
}

pub(super) fn file_root(node: TsNode) -> TsNode {
    let mut root = node;
    while let Some(parent) = root.parent() {
        root = parent;
    }
    root
}

/// The callee name of a constructor call. Its suffix keeps it apart from a method `T(...)` and
/// from a library constructor. When the file shows which class the name means, the callee carries
/// the qualified name, the declared types of its plain arguments, which select the overload, and
/// the identity of an imported symbol; otherwise it stays unproven.
pub(super) fn java_constructor_callee(
    lo: &mut Lowering,
    node: TsNode,
    constructed: Constructed,
) -> String {
    let at = node.start_byte();
    let names = java_type_names(lo, node);
    let (class, form) = match constructed {
        Constructed::New(class) => (class.to_string(), "new"),
        Constructed::This | Constructed::Super => {
            let enclosing = names.enclosing_type(at);
            match (constructed, enclosing) {
                (Constructed::This, Some((name, _))) => (name.to_string(), "this"),
                (Constructed::This, None) => (String::new(), "this"),
                (_, enclosing) => (
                    enclosing
                        .and_then(|(_, declaration)| declaration.superclass.clone())
                        .unwrap_or_default(),
                    "super",
                ),
            }
        }
    };
    let Some((holder, span)) = names.holder(at, &class) else {
        return format!("{class}\\{form}");
    };
    let types = java_argument_types(lo, node);
    let callee = format!("{holder}.{class}\\{form}{types}");
    let anchor = EvidenceAnchor::binding(span, stable_symbol_hash(&callee));
    if lo.java_constructors.insert(anchor) {
        let identity = SymbolEvidenceKind::ImportedBinding {
            module_hash: stable_symbol_hash(&holder),
            exported_hash: stable_symbol_hash(&callee),
        };
        lo.record_evidence(
            anchor,
            EvidenceKind::Symbol(identity),
            "java_constructor_class",
        );
    }
    callee
}
