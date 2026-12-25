use crate::lower::{import_binding, import_namespace, Lowering};
use nose_il::{NodeId, NodeKind, Payload};
use tree_sitter::Node as TsNode;

/// Each imported name has a place of its own, so that its evidence says which name it is about.
pub(super) fn lower_static_import(lo: &mut Lowering, node: TsNode) -> Option<NodeId> {
    let span = lo.span(node);
    if has_word(node, "type") {
        return None;
    }
    let source = node.child_by_field_name("source")?;
    let module = lo.text(source).trim_matches(['"', '\'']);
    let clause = named_child(node, "import_clause")?;
    let mut assigns = Vec::new();
    for part in Lowering::named_children(clause) {
        let part_span = lo.span(part);
        match part.kind() {
            "identifier" => {
                let local = lo.text(part);
                let binding = import_binding(lo, part_span, local, module, "default");
                assigns.push(binding);
            }
            "namespace_import" => {
                let local = lo.text(named_child(part, "identifier")?);
                assigns.push(import_namespace(lo, part_span, local, module));
            }
            "named_imports" => {
                for specifier in Lowering::named_children(part) {
                    let Some(name) = specifier.child_by_field_name("name") else {
                        continue;
                    };
                    if has_word(specifier, "type") {
                        continue;
                    }
                    let alias = specifier.child_by_field_name("alias").unwrap_or(name);
                    let (local, exported) = (lo.text(alias), lo.text(name));
                    let span = lo.span(specifier);
                    assigns.push(import_binding(lo, span, local, module, exported));
                }
            }
            _ => {}
        }
    }

    match assigns.len() {
        0 => None,
        1 => assigns.pop(),
        _ => Some(lo.add(NodeKind::Block, Payload::None, span, &assigns)),
    }
}

fn named_child<'t>(node: TsNode<'t>, kind: &str) -> Option<TsNode<'t>> {
    let mut children = Lowering::named_children(node).into_iter();
    children.find(|child| child.kind() == kind)
}

/// Whether the keyword `word` stands in `node` itself, as in `import type { A } from "a"`.
fn has_word(node: TsNode, word: &str) -> bool {
    let mut children = (0..node.child_count() as u32).filter_map(|at| node.child(at));
    children.any(|child| child.kind() == word)
}

pub(super) fn is_exportable_decl(k: &str) -> bool {
    matches!(
        k,
        "function_declaration"
            | "generator_function_declaration"
            | "class_declaration"
            | "abstract_class_declaration"
            | "class"
            | "lexical_declaration"
            | "variable_declaration"
            | "type_alias_declaration"
            | "interface_declaration"
            | "enum_declaration"
    )
}
