use super::*;
use crate::type_domain_aliases::ResolvedTypeDomain;
use rustc_hash::FxHashMap;

/// The receiver domain of each field that a type declares, or `None` when two declarations
/// define the name.
pub(crate) type JavaFieldDomains = FxHashMap<nose_il::Symbol, Option<ResolvedTypeDomain>>;

/// Lower something inside the type declaration `node`, with its fields available to `this.f`.
pub(super) fn with_type_fields<T>(
    lo: &mut Lowering,
    node: TsNode,
    lower: impl FnOnce(&mut Lowering) -> T,
) -> T {
    let fields = java_field_domains(lo, node);
    lo.java_type_fields.push(fields);
    let lowered = lower(lo);
    lo.java_type_fields.pop();
    lowered
}

fn java_field_domains(lo: &Lowering, type_node: TsNode) -> JavaFieldDomains {
    let mut fields = JavaFieldDomains::default();
    let Some(body) = type_node.child_by_field_name("body") else {
        return fields;
    };
    for decl in Lowering::named_children(body) {
        if !matches!(decl.kind(), "field_declaration" | "constant_declaration") {
            continue;
        }
        let mut names: Vec<nose_il::Symbol> = Lowering::named_children(decl)
            .into_iter()
            .filter(|child| child.kind() == "variable_declarator")
            .filter_map(|declarator| declarator.child_by_field_name("name"))
            .map(|name| lo.sym(lo.text(name)))
            .collect();
        names.sort_unstable();
        names.dedup();
        let domain = java_receiver_declaration_domain(lo, decl);
        for name in names {
            fields
                .entry(name)
                .and_modify(|known| *known = None)
                .or_insert_with(|| domain.clone());
        }
    }
    fields
}

pub(super) fn record_java_this_field_receiver_domain(
    lo: &mut Lowering,
    node: TsNode,
    field_id: NodeId,
) {
    if lo.b.kind(field_id) != NodeKind::Field || !java_field_access_base_is_this(node) {
        return;
    }
    let Some(field_name) = node
        .child_by_field_name("field")
        .map(|field| lo.sym(lo.text(field)))
    else {
        return;
    };
    let Some(Some(domain)) = lo
        .java_type_fields
        .last()
        .and_then(|fields| fields.get(&field_name))
        .cloned()
    else {
        return;
    };
    lo.record_node_domain_with_dependencies(
        lo.b.node(field_id).span,
        NodeKind::Field,
        domain.domain,
        domain.dependencies,
    );
}

fn java_field_access_base_is_this(node: TsNode) -> bool {
    node.child_by_field_name("object")
        .is_some_and(|base| base.kind() == "this")
}
