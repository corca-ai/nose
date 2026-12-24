use super::calls::lower_chain_base;
use super::expressions::lower_expr;
use super::shadowing::js_binding_shadows_at;
use super::syntax::compact_js_expr;
use crate::lower::Lowering;
use nose_il::{
    stable_symbol_hash, EvidenceAnchor, EvidenceKind, GuardEvidenceKind, NodeId, NodeKind, Payload,
};
use nose_semantics::{qualified_global_symbol_contract, static_global_symbol_contract};
use tree_sitter::Node as TsNode;

pub(super) fn lower_own_property_guard_call(lo: &mut Lowering, node: TsNode) -> Option<NodeId> {
    let callee = node.child_by_field_name("function")?;
    let callee_text = compact_js_expr(lo.text(callee));
    let contract = qualified_global_symbol_contract(lo.lang, &callee_text)?;
    if !matches!(
        contract.path,
        "Object.hasOwn" | "Object.prototype.hasOwnProperty.call"
    ) {
        return None;
    }
    if contract.requires_unshadowed_root && js_binding_shadows_at(lo, node, contract.root) {
        return None;
    }
    let args = node.child_by_field_name("arguments")?;
    let args: Vec<TsNode> = Lowering::named_children(args);
    if args.len() != 2 || args.iter().any(|arg| arg.kind() == "spread_element") {
        return None;
    }
    let span = lo.span(node);
    let receiver = lower_expr(lo, args[0]);
    let key = lower_expr(lo, args[1]);
    let own = lo.str_content("own", span);
    let present = lo.str_content("present", span);
    let tag = lo.sym("own_property_guard");
    let guard = lo.add(
        NodeKind::Seq,
        Payload::Name(tag),
        span,
        &[receiver, key, own, present],
    );
    let api_dependency = lo.record_qualified_global_symbol(span, NodeKind::Seq, contract.path);
    lo.record_evidence_with_dependencies(
        EvidenceAnchor::sequence(span),
        EvidenceKind::Guard(GuardEvidenceKind::JsOwnProperty {
            api_path_hash: stable_symbol_hash(contract.path),
        }),
        "own_property_guard_js_api",
        vec![api_dependency],
    );
    Some(guard)
}

pub(super) fn lower_callee_expr(lo: &mut Lowering, node: TsNode) -> NodeId {
    match node.kind() {
        "identifier" | "undefined" => lower_js_static_global_or_var(lo, node),
        _ => lower_expr(lo, node),
    }
}

pub(super) fn lower_member_object(lo: &mut Lowering, node: TsNode) -> NodeId {
    match node.kind() {
        "identifier" | "undefined" => lower_js_static_global_or_var(lo, node),
        _ => lower_expr(lo, node),
    }
}

pub(super) fn lower_member_expr(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let obj = node
        .child_by_field_name("object")
        .map(|o| {
            let object = lower_member_object(lo, o);
            lower_chain_base(lo, node, o, object)
        })
        .unwrap_or_else(|| lo.empty_block(span));
    let prop = node
        .child_by_field_name("property")
        .map(|p| lo.text(p))
        .unwrap_or("");
    let sym = lo.sym(prop);
    let field = lo.add(NodeKind::Field, Payload::Name(sym), span, &[obj]);
    let path = compact_js_expr(lo.text(node));
    if let Some(contract) = qualified_global_symbol_contract(lo.lang, &path) {
        let root_unshadowed =
            !contract.requires_unshadowed_root || !js_binding_shadows_at(lo, node, contract.root);
        if root_unshadowed {
            lo.record_qualified_global_symbol(span, NodeKind::Field, contract.path);
        }
    }
    field
}

pub(super) fn lower_constructor_expr(lo: &mut Lowering, node: TsNode) -> NodeId {
    match node.kind() {
        "identifier" | "undefined" => lower_js_static_global_or_var(lo, node),
        _ => lower_expr(lo, node),
    }
}

pub(super) fn lower_js_static_global_or_var(lo: &mut Lowering, node: TsNode) -> NodeId {
    let name = lo.text(node);
    let span = lo.span(node);
    if js_static_global_unshadowed_at(lo, node, name) {
        lo.unshadowed_global_var(name, span)
    } else {
        crate::lower::name_place(lo, &lo.scoped_name(node), span)
    }
}

fn js_static_global_unshadowed_at(lo: &Lowering, node: TsNode, name: &str) -> bool {
    let Some(contract) = static_global_symbol_contract(lo.lang, name) else {
        return false;
    };
    if !contract.requires_unshadowed {
        return true;
    }
    !js_binding_shadows_at(lo, node, contract.name)
}
