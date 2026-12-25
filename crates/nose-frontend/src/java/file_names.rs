//! What a Java file declares, imports and assigns by name, read in one walk per file.

use super::*;
use crate::lower::flat_tree::FlatTree;
use crate::lower::NameAt;
use std::sync::OnceLock;

pub(crate) struct JavaFileNames {
    pub(super) declared: JavaDeclaredTypes,
    pub(super) types: JavaTypeNames,
    /// The plain names that the file assigns outside the scope of a local variable.
    pub(super) assigned: Vec<NameAt>,
}

impl JavaFileNames {
    /// The names of the file that holds `node`.
    pub(super) fn of<'l>(lo: &'l Lowering, node: TsNode) -> &'l Self {
        let names = lo.java_file_names.get_or_init(|| {
            Box::new(match lo.tree {
                Some(tree) => Self::read(lo, tree),
                None => Self::read(lo, &FlatTree::new(file_root(node))),
            })
        });
        names
    }

    fn read(lo: &Lowering, tree: &FlatTree) -> Self {
        let root = tree.nodes[0];
        let mut declared = JavaDeclaredTypes::default();
        let mut types = TypeNamesReader::new(lo, root);
        let mut assigned = Vec::new();
        // The nodes around the current one that end the scope of a name, with their depths.
        let mut blocks: Vec<(usize, TsNode)> = Vec::new();
        let roles = roles();
        tree.visit_named(|around, node| {
            let role = roles[node.kind_id() as usize];
            if role == 0 {
                return;
            }
            let depth = around.len();
            while blocks.last().is_some_and(|(outer, _)| *outer >= depth) {
                blocks.pop();
            }
            if role & DECLARES_NAMES != 0 {
                declared.add(lo, node, blocks.last().map_or(root, |(_, block)| *block));
            }
            if role & NAMES_TYPES != 0 {
                types.add(lo, node, around);
            }
            if role & ASSIGNS != 0 {
                let target = match node.kind() {
                    "assignment_expression" => node.child_by_field_name("left"),
                    _ => first_named_non_comment(node),
                };
                if let Some(name) = target.filter(|it| it.kind() == "identifier") {
                    assigned.push(NameAt::assigned(name.start_byte(), lo.sym(lo.text(name))));
                }
            }
            if role & ENDS_A_SCOPE != 0 {
                blocks.push((depth, node));
            }
        });
        declared.finish();
        assigned.retain(|name| !declared.is_local(name.name, name.start));
        Self {
            declared,
            types: types.finish(),
            assigned,
        }
    }
}

const DECLARES_NAMES: u8 = 1;
const NAMES_TYPES: u8 = 2;
const ASSIGNS: u8 = 4;
const ENDS_A_SCOPE: u8 = 8;

/// What each node kind of the grammar means here, by kind id. Most nodes of a file mean nothing,
/// and their kind need not be read as a string.
fn roles() -> &'static [u8] {
    static ROLES: OnceLock<Vec<u8>> = OnceLock::new();
    ROLES.get_or_init(|| {
        let language: tree_sitter::Language = tree_sitter_java::LANGUAGE.into();
        let role = |id| language.node_kind_for_id(id).map_or(0, role);
        (0..=u16::MAX).map(role).collect()
    })
}

fn role(kind: &str) -> u8 {
    let mut role = 0;
    if declares_names(kind) {
        role |= DECLARES_NAMES;
    }
    if names_types(kind) {
        role |= NAMES_TYPES;
    }
    if matches!(kind, "assignment_expression" | "update_expression") {
        role |= ASSIGNS;
    }
    if ends_a_scope(kind) {
        role |= ENDS_A_SCOPE;
    }
    role
}
