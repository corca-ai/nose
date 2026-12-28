use crate::lower::{first_named_non_comment, Lowering, TsNode};
use nose_il::{DomainEvidence, EvidenceAnchor, EvidenceKind, Lang, NodeKind, TypeEvidenceKind};

pub(super) fn record(lo: &mut Lowering, param: TsNode) {
    if lo.lang != Lang::TypeScript {
        return;
    }
    let Some(annotation) = param.child_by_field_name("type") else {
        return;
    };
    if first_named_non_comment(annotation)
        .is_none_or(|ty| ty.kind() != "generic_type" || ty.has_error())
    {
        return;
    }
    let text = lo
        .text(annotation)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>();
    let Some((name, key)) = key_annotation(&text) else {
        return;
    };
    if shadowed(lo, param, name) {
        return;
    }
    lo.record_evidence(
        EvidenceAnchor::node(lo.span(param), NodeKind::Param),
        EvidenceKind::Type(TypeEvidenceKind::KeyedCollectionKey { key }),
        "typescript_primitive_key_parameter",
    );
}

fn key_annotation(text: &str) -> Option<(&str, DomainEvidence)> {
    let (name, args) = text.strip_prefix(':')?.strip_suffix('>')?.split_once('<')?;
    let key = match name {
        "Map" | "ReadonlyMap" => args.split_once(',')?.0,
        "Set" | "ReadonlySet" => args,
        _ => return None,
    };
    Some((
        name,
        match key {
            "boolean" => DomainEvidence::Boolean,
            "number" => DomainEvidence::Number,
            "string" => DomainEvidence::String,
            _ => return None,
        },
    ))
}

// Type declarations, imports and generic parameters can shadow standard names,
// including declarations after the function. Check the whole source tree.
fn shadowed(lo: &Lowering, node: TsNode, name: &str) -> bool {
    let tree = node.tree();
    let mut names = tree.of_kinds(["identifier", "type_identifier"]);
    names.any(|at| {
        let node = tree.node(at);
        let parent = node.parent().map(|p| p.kind()).unwrap_or("");
        lo.text(node) == name && !matches!(parent, "generic_type" | "new_expression")
    })
}
