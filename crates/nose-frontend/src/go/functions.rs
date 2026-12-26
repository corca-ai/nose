use super::*;

pub(super) fn lower_func(lo: &mut Lowering, node: TsNode, method: bool) -> NodeId {
    if node.child_by_field_name("body").is_none() {
        // Its code is in another language, so the package gives the name its meaning.
        let span = lo.span(node);
        return lo.raw("function_without_body", span, &[]);
    }
    with_outer_names(lo, node, |lo| {
        crate::lower::function_unit(lo, node, method, lower_params, lower_block)
    })
}
pub(super) fn lower_params(lo: &mut Lowering, params: TsNode, out: &mut Vec<NodeId>) {
    let method = params
        .parent()
        .filter(|it| it.kind() == "method_declaration");
    let receiver = method.and_then(|it| it.child_by_field_name("receiver"));
    if let Some(receiver) = receiver.filter(|it| it.id() != params.id()) {
        // `func (q *Queue) Len(all bool)` is `func Len(q *Queue, all bool)` with another call.
        lower_params(lo, receiver, out);
    }
    for decl in Lowering::named_children(params) {
        // a parameter_declaration may bind several names sharing one type
        let mut cur = decl.walk();
        let names: Vec<TsNode> = decl.children_by_field_name("name", &mut cur).collect();
        if names.is_empty() {
            // unnamed parameter (type only) or variadic — emit one anonymous Param
            let span = lo.span(decl);
            out.push(lo.add(NodeKind::Param, Payload::None, span, &[]));
        } else {
            let domain = lo.type_domain_from_text_with_dependencies(lo.text(decl));
            for n in names {
                let span = lo.span(n);
                let sym = lo.sym(&lo.scoped_name(n));
                if let Some(domain) = &domain {
                    lo.record_param_domain_resolution(span, domain.clone());
                }
                out.push(lo.add(NodeKind::Param, Payload::Name(sym), span, &[]));
            }
        }
    }
}
/// What `return` alone gives back: the results that the function declares with names.
pub(super) fn lower_named_results(lo: &mut Lowering, node: TsNode) -> Vec<NodeId> {
    let is_function = |it: &TsNode| {
        matches!(
            it.kind(),
            "function_declaration" | "method_declaration" | "func_literal"
        )
    };
    let function = std::iter::successors(node.parent(), TsNode::parent).find(is_function);
    let results = function.and_then(|it| it.child_by_field_name("result"));
    let Some(results) = results.filter(|it| it.kind() == "parameter_list") else {
        return Vec::new();
    };
    let span = lo.span(node);
    let mut names = Vec::new();
    for declared in Lowering::named_children(results) {
        let mut cursor = declared.walk();
        for name in declared.children_by_field_name("name", &mut cursor) {
            let name = lo.scoped_name(name);
            names.push(lo.var(&name, span));
        }
    }
    names
}
pub(super) fn lower_var_decl(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let mut assigns = Vec::new();
    let is_const = node.kind() == "const_declaration";
    let is_shared = !is_const && lo.global_decls.is_empty();
    let mut const_ordinal = 0usize;
    let mut previous_const_values: Vec<TsNode> = Vec::new();
    for spec in Lowering::named_children(node) {
        if !matches!(spec.kind(), "var_spec" | "const_spec" | "var_spec_list") {
            continue;
        }
        let sspan = lo.span(spec);
        let mut cur = spec.walk();
        let names: Vec<TsNode> = spec
            .children_by_field_name("name", &mut cur)
            .filter(TsNode::is_named)
            .collect();
        let mut values = spec
            .child_by_field_name("value")
            .map(expr_list_items)
            .unwrap_or_default();
        if is_const && values.is_empty() {
            values.clone_from(&previous_const_values);
        }
        // `var a, b = f()` takes each name from the one call.
        let one_call = names.len() > 1 && values.len() == 1;
        for (index, n) in names.into_iter().enumerate() {
            let nspan = lo.span(n);
            let name = lo.text(n);
            let lhs = match is_shared && name != "_" {
                // Any file of the package can store to it, so it is no constant.
                true => crate::lower::outer_place(lo, lo.sym(name), nspan),
                false => lo.var(&lo.scoped_name(n), nspan),
            };
            let r = values
                .get(if one_call { 0 } else { index })
                .map(|&value| {
                    if one_call {
                        let call = lower_expr(lo, value);
                        nth_result(lo, nspan, call, index)
                    } else if is_const {
                        lower_expr_with_iota(lo, value, Some(const_ordinal))
                    } else {
                        lower_expr(lo, value)
                    }
                })
                .unwrap_or_else(|| lo.add(NodeKind::Lit, Payload::Lit(LitClass::Null), nspan, &[]));
            assigns.push(lo.add(NodeKind::Assign, Payload::None, sspan, &[lhs, r]));
        }
        if is_const {
            previous_const_values = values;
            const_ordinal += 1;
        }
    }
    if assigns.len() == 1 {
        assigns[0]
    } else {
        lo.add(NodeKind::Block, Payload::None, span, &assigns)
    }
}
