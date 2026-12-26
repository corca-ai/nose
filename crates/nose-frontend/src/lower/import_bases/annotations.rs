//! Annotations of Java and attributes of Rust: what their names stand for.
use super::super::unread::INERT_ANNOTATIONS;
use super::*;
use nose_il::unread_hash;

/// Attributes that the language knows. A function does the same with and without them.
const BUILTIN_ATTRIBUTES: &str =
    " allow automatically_derived bench cfg clippy cold coverage deny \
    deprecated doc expect export_name forbid ignore inline link_section must_use naked no_mangle \
    rustc_const_stable rustc_const_unstable rustfmt should_panic stable target_feature test \
    track_caller unsafe unstable warn ";

/// Annotations of the usual test libraries, which mean the same in each of them.
const TEST_ANNOTATIONS: &str = " After AfterAll AfterClass AfterEach Before BeforeAll BeforeClass \
    BeforeEach Disabled Ignore Test ";

fn is_in(list: &str, name: &str) -> bool {
    list.split(' ').any(|it| it == name)
}

/// Whether an attribute, given without its brackets, or each one that `cfg_attr` adds is known.
fn is_builtin(attribute: &str) -> bool {
    let is_name = |c: char| c.is_alphanumeric() || c == '_';
    let first = attribute.split(|c| !is_name(c)).next().unwrap_or_default();
    if first != "cfg_attr" {
        return is_in(BUILTIN_ATTRIBUTES, first);
    }
    let mut depth = 0;
    let parts = attribute.split(|c| {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
        c == ',' && depth == 1
    });
    // The first part is the condition.
    parts.skip(1).all(|part| is_builtin(part.trim_start()))
}

impl Imports<'_, '_> {
    pub(super) fn java(&mut self) {
        for at in self.tree.of_kind("import_declaration") {
            let children = Lowering::named_children(self.tree.nodes[at]);
            let path = children.iter().find(|it| it.kind() == "scoped_identifier");
            let of_all = children.iter().any(|it| it.kind() == "asterisk");
            if let Some(&path) = path.filter(|_| !of_all) {
                let path = self.text(path);
                let name = path.rsplit('.').next().unwrap_or_default().trim();
                self.add(name, None, Some(stable_symbol_hash(path)));
            }
        }
    }

    /// The text of an annotation says neither what `@Before` nor what `SIZE` in it is.
    pub(super) fn annotations(&self) -> Vec<UnreadSource> {
        let mut uses = Vec::new();
        let around = self.java_package();
        for at in self.tree.of_kinds(["annotation", "marker_annotation"]) {
            for name in self.tree.named_in(at) {
                let node = self.tree.nodes[name];
                if !matches!(node.kind(), "identifier" | "type_identifier") {
                    continue;
                }
                let above = self.tree.nodes[self.tree.items[name].parent as usize];
                let is = |field| above.child_by_field_name(field) == Some(node);
                let is_member = match above.kind() {
                    "element_value_pair" => is("key"),
                    "field_access" => is("field"),
                    "scoped_identifier" => is("name"),
                    _ => false,
                };
                let text = self.text(node);
                if is_member || is_in(INERT_ANNOTATIONS, text) || is_in(TEST_ANNOTATIONS, text) {
                    continue;
                }
                let import = self.names.get(text).and_then(|import| import.path);
                let is_type = above.kind().ends_with("annotation")
                    || text.starts_with(char::is_uppercase) && text.contains(char::is_lowercase);
                let (kind, text) = match import {
                    Some(path) => (UnreadKind::Meaning, path),
                    None if is_type => (
                        UnreadKind::Meaning,
                        stable_symbol_hash(&format!("{around}.{text}")),
                    ),
                    None => (UnreadKind::Place, ImportBase::FILE.code()),
                };
                uses.push(UnreadSource {
                    start_byte: node.start_byte() as u32,
                    kind,
                    text,
                });
            }
        }
        uses
    }

    /// Where a type comes from that no import names.
    fn java_package(&self) -> String {
        let mut package = String::new();
        let mut of_all = Vec::new();
        for at in self
            .tree
            .of_kinds(["package_declaration", "import_declaration"])
        {
            let node = self.tree.nodes[at];
            let children = Lowering::named_children(node);
            let path = children
                .iter()
                .find(|it| matches!(it.kind(), "scoped_identifier" | "identifier"));
            let path = path.map_or("", |&path| self.text(path));
            if node.kind() == "package_declaration" {
                package = path.to_string();
            } else if children.iter().any(|it| it.kind() == "asterisk") {
                of_all.push(path);
            }
        }
        of_all.sort_unstable();
        for path in of_all {
            package = format!("{path}.*, {package}");
        }
        package
    }

    /// `#[retry(3)]` in front of a function can replace it. The function gets the text.
    pub(super) fn attributes(&self) -> Vec<UnreadSource> {
        let mut uses = Vec::new();
        for at in self.tree.of_kind("attribute_item") {
            let node = self.tree.nodes[at];
            let text = self.text(node).trim_start_matches(['#', '[']);
            let is_name = |c: char| c.is_alphanumeric() || c == '_';
            let words = || text.split(|c| !is_name(c)).filter(|word| !word.is_empty());
            if is_builtin(text) {
                continue;
            }
            let after =
                std::iter::successors(node.next_named_sibling(), |it| it.next_named_sibling());
            let mut after = after.filter(|it| {
                !matches!(
                    it.kind(),
                    "attribute_item" | "line_comment" | "block_comment"
                )
            });
            let Some(function) = after.next().filter(|it| it.kind() == "function_item") else {
                continue;
            };
            let hash = text
                .split_whitespace()
                .fold(0, |hash, part| unread_hash(hash, stable_symbol_hash(part)));
            let paths = words().filter_map(|word| self.names.get(word)?.path);
            uses.push(UnreadSource {
                start_byte: function.start_byte() as u32,
                kind: UnreadKind::Meaning,
                text: paths.fold(hash, unread_hash),
            });
        }
        uses
    }
}
