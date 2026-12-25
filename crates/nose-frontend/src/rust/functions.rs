use super::*;
use crate::lower::NameUse;
use crate::tree_sitter_ext::child_at;

pub(super) fn lower_func(lo: &mut Lowering, node: TsNode, method: bool) -> NodeId {
    let source = lo.src;
    // Only a `static mut` can be assigned without a declaration in the function.
    let stores_outside = item_index::mentions_unsafe(lo);
    let name_use =
        |around: TsNode, name: TsNode, field: Option<&str>| match name_use(around, name, field) {
            NameUse::Assigned if !stores_outside => NameUse::Other,
            NameUse::Declared if !name.utf8_text(source).is_ok_and(is_binding_name) => {
                NameUse::Other
            }
            name_use => name_use,
        };
    let rules = crate::lower::NameRules {
        may_bind: None,
        name_use,
        scope_of: pattern_scope,
    };
    crate::lower::with_scoped_names(lo, node, &rules, |lo| lower_callable(lo, node, method))
}
/// Whether `child` of `node` is a plain name that is assigned or bound there.
pub(super) fn name_use(node: TsNode, child: TsNode, field: Option<&str>) -> NameUse {
    // `v if v > 3`: the guard stands in the pattern node.
    if field == Some("condition") {
        return NameUse::Other;
    }
    match (node.kind(), child.kind(), field) {
        ("assignment_expression" | "compound_assignment_expr", "identifier", Some("left")) => {
            NameUse::Assigned
        }
        (_, "identifier" | "shorthand_field_identifier", Some("pattern")) => NameUse::Declared,
        (parent, "identifier" | "shorthand_field_identifier", _)
            if parent.ends_with("_pattern") || parent == "closure_parameters" =>
        {
            NameUse::Declared
        }
        _ => NameUse::Other,
    }
}
fn lower_callable(lo: &mut Lowering, node: TsNode, method: bool) -> NodeId {
    let is_async = rust_function_has_async_modifier(node);
    let span = lo.span(node);
    let binds = std::cell::RefCell::new(Vec::new());
    let params = |lo: &mut Lowering, params: TsNode, out: &mut Vec<NodeId>| {
        lower_params(lo, params, out, Some(&mut binds.borrow_mut()));
    };
    let func = crate::lower::function_unit(lo, node, method, params, |lo, body| {
        let body = lower_fn_body(lo, body);
        let body = block_after(lo, binds.take(), body);
        if is_async {
            lo.protocol_boundary(
                span,
                SourceProtocolKind::AsyncFunction,
                "async_function",
                &[body],
            )
        } else {
            body
        }
    });
    if item_index::in_test_context(lo, node) {
        if let Some(unit) = lo.units.iter_mut().find(|unit| unit.root == func) {
            unit.origin = unit.origin.with_evidence(UnitEvidenceFlag::TestContext);
        }
    }
    func
}
fn rust_function_has_async_modifier(node: TsNode) -> bool {
    (0..node.child_count()).any(|index| {
        child_at(node, index).is_some_and(|child| {
            child.kind() == "async"
                || (child.kind() == "function_modifiers"
                    && crate::lower::node_has_child_kind(child, "async"))
        })
    })
}
/// The assignments that take a parameter such as `(a, b)` apart go to `binds`; they belong in front
/// of the body. Without `binds`, for a closure, each name in the pattern is a parameter.
pub(super) fn lower_params(
    lo: &mut Lowering,
    params: TsNode,
    out: &mut Vec<NodeId>,
    mut binds: Option<&mut Vec<NodeId>>,
) {
    for p in Lowering::named_children(params) {
        let span = lo.span(p);
        match p.kind() {
            "self_parameter" => out.push(lo.add(NodeKind::Param, Payload::None, span, &[])),
            "parameter" => {
                if let Some(pat) = p.child_by_field_name("pattern") {
                    let semantic_text = p.child_by_field_name("type").map(|ty| lo.text(ty));
                    let type_text = semantic_text.unwrap_or_else(|| lo.text(p));
                    if let Some((domain, dependencies)) =
                        rust_tokio_runtime_param_nominal_domain(lo, p, type_text)
                    {
                        if let Some(sym) = ident_of(lo, pat) {
                            let pspan = lo.span(pat);
                            lo.record_param_domain_with_dependencies(pspan, domain, dependencies);
                            out.push(lo.add(NodeKind::Param, Payload::Name(sym), pspan, &[]));
                            continue;
                        }
                    }
                    if let Some(domain) = lo.type_domain_from_text_with_dependencies(type_text) {
                        if let Some(sym) = ident_of(lo, pat) {
                            let pspan = lo.span(pat);
                            if rust_param_domain_is_safe(lo, p, type_text, domain.domain) {
                                lo.record_param_domain_resolution(pspan, domain);
                                out.push(lo.add(NodeKind::Param, Payload::Name(sym), pspan, &[]));
                                continue;
                            }
                        }
                    }
                    match &mut binds {
                        Some(binds) => push_matched_param(lo, pat, out, binds),
                        None => push_pattern_params(lo, pat, out),
                    }
                } else {
                    out.push(lo.add(NodeKind::Param, Payload::None, span, &[]));
                }
            }
            // Closure params (`|a, v|`) are bare identifiers/patterns, not `parameter`
            // nodes — name them so a closure's body binds them (else a `.fold` closure's
            // accumulator/element are free vars and the fold never converges with a loop).
            _ => push_pattern_params(lo, p, out),
        }
    }
}
fn rust_tokio_runtime_param_nominal_domain(
    lo: &Lowering,
    param: TsNode,
    type_text: &str,
) -> Option<(DomainEvidence, Vec<nose_il::EvidenceId>)> {
    rust_tokio_runtime_nominal_type_domain(lo, param, type_text)
}
pub(super) fn rust_tokio_runtime_nominal_type_domain(
    lo: &Lowering,
    node: TsNode,
    type_text: &str,
) -> Option<(DomainEvidence, Vec<nose_il::EvidenceId>)> {
    let head = rust_type_head_preserving_case(type_text)?;
    match head.as_str() {
        "tokio::runtime::Runtime" => {
            if rust_type_reference_scope_shadows_qualified_root(lo, node, "tokio") {
                return None;
            }
            Some((rust_tokio_runtime_nominal_domain("Runtime"), Vec::new()))
        }
        "tokio::runtime::Handle" => {
            if rust_type_reference_scope_shadows_qualified_root(lo, node, "tokio") {
                return None;
            }
            Some((rust_tokio_runtime_nominal_domain("Handle"), Vec::new()))
        }
        _ if !head.contains("::") => {
            let mut matches = Vec::new();
            for exported in ["Runtime", "Handle"] {
                if let Some(dependencies) =
                    rust_imported_runtime_type_dependencies(lo, node, &head, exported)
                {
                    matches.push((rust_tokio_runtime_nominal_domain(exported), dependencies));
                }
            }
            let [(domain, dependencies)] = matches.as_slice() else {
                return None;
            };
            if rust_type_reference_scope_defines_type_name(lo, node, &head) {
                return None;
            }
            Some((*domain, dependencies.clone()))
        }
        _ => None,
    }
}
fn rust_tokio_runtime_nominal_domain(exported: &str) -> DomainEvidence {
    DomainEvidence::Nominal {
        type_hash: nose_il::stable_symbol_hash(&format!("tokio::runtime::{exported}")),
    }
}
fn rust_imported_runtime_type_dependencies(
    lo: &Lowering,
    param: TsNode,
    local: &str,
    exported: &str,
) -> Option<Vec<nose_il::EvidenceId>> {
    let local_hash = nose_il::stable_symbol_hash(local);
    let module_hash = nose_il::stable_symbol_hash("tokio::runtime");
    let exported_hash = nose_il::stable_symbol_hash(exported);
    // Most type references cannot name a runtime import. Exclude those before
    // walking enclosing CST scopes; candidates still undergo every scope check.
    let has_candidate = lo.evidence.iter().any(|record| {
        matches!(record.anchor, nose_il::EvidenceAnchor::Binding { local_hash: anchor, .. }
            if anchor == local_hash)
            && record.status == nose_il::EvidenceStatus::Asserted
            && record.kind
                == nose_il::EvidenceKind::Symbol(nose_il::SymbolEvidenceKind::ImportedBinding {
                    module_hash,
                    exported_hash,
                })
    });
    if !has_candidate || rust_type_reference_scope_shadows_qualified_root(lo, param, "tokio") {
        return None;
    }

    for scope in rust_type_reference_visible_scopes(param) {
        let mut dependencies = Vec::new();
        let mut saw_local_import = false;
        for record in &lo.evidence {
            let nose_il::EvidenceAnchor::Binding {
                local_hash: anchor_hash,
                span,
                ..
            } = record.anchor
            else {
                continue;
            };
            if anchor_hash != local_hash {
                continue;
            }
            if !rust_import_span_is_direct_child_of_scope(lo, scope, span) {
                continue;
            }
            saw_local_import = true;
            let nose_il::EvidenceKind::Symbol(nose_il::SymbolEvidenceKind::ImportedBinding {
                module_hash: actual_module,
                exported_hash: actual_exported,
            }) = record.kind
            else {
                continue;
            };
            if record.status != nose_il::EvidenceStatus::Asserted
                || actual_module != module_hash
                || actual_exported != exported_hash
            {
                return None;
            }
            dependencies.push(record.id);
        }
        if saw_local_import {
            return (!dependencies.is_empty()).then_some(dependencies);
        }
    }
    None
}
fn rust_import_span_is_direct_child_of_scope(lo: &Lowering, scope: TsNode, span: Span) -> bool {
    Lowering::named_children(scope).into_iter().any(|child| {
        let child_span = lo.span(child);
        matches!(child.kind(), "use_declaration" | "extern_crate_declaration")
            && child_span.file == span.file
            && child_span.start_byte <= span.start_byte
            && span.end_byte <= child_span.end_byte
    })
}
fn rust_param_domain_is_safe(
    lo: &Lowering,
    param: TsNode,
    type_text: &str,
    domain: DomainEvidence,
) -> bool {
    domain != DomainEvidence::Result || rust_result_type_reference_is_safe(lo, param, type_text)
}
fn rust_result_type_reference_is_safe(lo: &Lowering, param: TsNode, type_text: &str) -> bool {
    match rust_compact_type_path(type_text).as_deref() {
        Some("result") => !rust_module_scope_defines_type_name(lo, param, "Result"),
        Some("std::result::result" | "core::result::result") => true,
        Some(path) if path.ends_with("::result") => false,
        _ => false,
    }
}
fn rust_compact_type_path(type_text: &str) -> Option<String> {
    let compact: String = type_text
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    let mut ty = compact
        .split('=')
        .next()
        .unwrap_or(compact.as_str())
        .trim_start_matches("::");
    while let Some(rest) = ty.strip_prefix('&') {
        ty = rest.strip_prefix("mut").unwrap_or(rest);
    }
    let head = ty.split(['<', '[', '(']).next().unwrap_or(ty);
    (!head.is_empty()).then(|| head.to_string())
}
pub(super) fn rust_type_head_preserving_case(type_text: &str) -> Option<String> {
    let compact: String = type_text.chars().filter(|c| !c.is_whitespace()).collect();
    let mut ty = compact
        .split('=')
        .next()
        .unwrap_or(compact.as_str())
        .trim_start_matches("::");
    while let Some(rest) = ty.strip_prefix('&') {
        ty = rest.strip_prefix("mut").unwrap_or(rest);
    }
    let head = ty.split(['<', '[', '(']).next().unwrap_or(ty);
    (!head.is_empty()).then(|| head.to_string())
}
fn rust_module_scope_defines_type_name(lo: &Lowering, node: TsNode, name: &str) -> bool {
    rust_enclosing_module_scope(node)
        .is_some_and(|scope| rust_scope_defines_type_name(lo, scope, name))
}
fn rust_type_reference_scope_defines_type_name(lo: &Lowering, node: TsNode, name: &str) -> bool {
    rust_type_reference_visible_scopes(node)
        .into_iter()
        .any(|scope| rust_scope_defines_type_name(lo, scope, name))
}
fn rust_scope_defines_type_name(lo: &Lowering, scope: TsNode, name: &str) -> bool {
    Lowering::named_children(scope)
        .into_iter()
        .any(|child| rust_type_namespace_item_defines(lo, child, name))
}
fn rust_type_reference_scope_shadows_qualified_root(
    lo: &Lowering,
    node: TsNode,
    root: &str,
) -> bool {
    rust_type_reference_visible_scopes(node)
        .into_iter()
        .any(|scope| rust_scope_shadows_qualified_root(lo, scope, root))
}
fn rust_scope_shadows_qualified_root(lo: &Lowering, scope: TsNode, root: &str) -> bool {
    Lowering::named_children(scope).into_iter().any(|child| {
        rust_type_namespace_item_defines(lo, child, root)
            || rust_import_item_shadows_qualified_root(lo, child, root)
    }) || rust_import_evidence_shadows_qualified_root(lo, scope, root)
}
fn rust_import_evidence_shadows_qualified_root(lo: &Lowering, scope: TsNode, root: &str) -> bool {
    let local_hash = nose_il::stable_symbol_hash(root);
    let raw_local_hash = nose_il::stable_symbol_hash(&format!("r#{root}"));
    let root_hash = nose_il::stable_symbol_hash(root);
    lo.evidence.iter().any(|record| {
        let nose_il::EvidenceAnchor::Binding {
            local_hash: anchor_hash,
            span,
            ..
        } = record.anchor
        else {
            return false;
        };
        if record.status != nose_il::EvidenceStatus::Asserted
            || (anchor_hash != local_hash && anchor_hash != raw_local_hash)
            || !rust_import_span_is_direct_child_of_scope(lo, scope, span)
        {
            return false;
        }
        match record.kind {
            nose_il::EvidenceKind::Symbol(nose_il::SymbolEvidenceKind::ImportedNamespace {
                module_hash,
            }) => module_hash != root_hash,
            nose_il::EvidenceKind::Symbol(nose_il::SymbolEvidenceKind::ImportedBinding {
                ..
            }) => true,
            _ => false,
        }
    })
}
fn rust_import_item_shadows_qualified_root(lo: &Lowering, node: TsNode, root: &str) -> bool {
    match node.kind() {
        "use_declaration" => rust_use_alias_shadows_qualified_root(lo.text(node), root),
        "extern_crate_declaration" => rust_extern_crate_shadows_qualified_root(lo.text(node), root),
        _ => false,
    }
}
fn rust_use_alias_shadows_qualified_root(text: &str, root: &str) -> bool {
    if text.contains('{') || text.contains('}') || text.contains('*') {
        return false;
    }
    let words = text.split_whitespace().collect::<Vec<_>>();
    let Some(use_index) = words.iter().position(|word| *word == "use") else {
        return false;
    };
    rust_alias_words_shadow_qualified_root(&words[use_index + 1..], root)
}
fn rust_extern_crate_shadows_qualified_root(text: &str, root: &str) -> bool {
    let words = text.split_whitespace().collect::<Vec<_>>();
    let Some(crate_index) = words
        .windows(2)
        .position(|window| window[0] == "extern" && window[1] == "crate")
    else {
        return false;
    };
    rust_alias_words_shadow_qualified_root(&words[crate_index + 2..], root)
}
fn rust_alias_words_shadow_qualified_root(words: &[&str], root: &str) -> bool {
    let Some(as_index) = words.iter().position(|word| *word == "as") else {
        return false;
    };
    let Some(local) = words.get(as_index + 1) else {
        return false;
    };
    let local = rust_normalize_import_identifier(rust_trim_import_token(local));
    let aliased_path = rust_normalize_import_path(&rust_import_path_words(&words[..as_index]));
    local == root && aliased_path.trim_start_matches("::") != root
}
fn rust_import_path_words(words: &[&str]) -> String {
    words
        .iter()
        .map(|word| rust_trim_import_token(word))
        .collect::<String>()
}
fn rust_trim_import_token(token: &str) -> &str {
    token.trim_matches(';')
}
fn rust_normalize_import_identifier(identifier: &str) -> &str {
    identifier.strip_prefix("r#").unwrap_or(identifier)
}
fn rust_normalize_import_path(path: &str) -> String {
    path.split("::")
        .map(rust_normalize_import_identifier)
        .collect::<Vec<_>>()
        .join("::")
}
pub(super) fn rust_enclosing_module_scope(mut node: TsNode) -> Option<TsNode> {
    while let Some(parent) = node.parent() {
        if parent.kind() == "source_file"
            || (parent.kind() == "declaration_list"
                && parent.parent().is_some_and(|p| p.kind() == "mod_item"))
        {
            return Some(parent);
        }
        node = parent;
    }
    None
}
fn rust_type_reference_visible_scopes(mut node: TsNode) -> Vec<TsNode> {
    let mut scopes = Vec::new();
    while let Some(parent) = node.parent() {
        match parent.kind() {
            "block" | "source_file" => {
                push_unique_ts_node(&mut scopes, parent);
                if parent.kind() == "source_file" {
                    break;
                }
            }
            "declaration_list" if parent.parent().is_some_and(|p| p.kind() == "mod_item") => {
                push_unique_ts_node(&mut scopes, parent);
                break;
            }
            _ => {}
        }
        node = parent;
    }
    scopes
}
fn push_unique_ts_node<'tree>(nodes: &mut Vec<TsNode<'tree>>, node: TsNode<'tree>) {
    if nodes.iter().all(|existing| existing.id() != node.id()) {
        nodes.push(node);
    }
}
fn rust_type_namespace_item_defines(lo: &Lowering, node: TsNode, name: &str) -> bool {
    if !matches!(
        node.kind(),
        "struct_item" | "enum_item" | "union_item" | "type_item" | "trait_item" | "mod_item"
    ) {
        return false;
    }
    node.child_by_field_name("name")
        .or_else(|| {
            Lowering::named_children(node)
                .into_iter()
                .find(|child| matches!(child.kind(), "identifier" | "type_identifier"))
        })
        .is_some_and(|name_node| rust_normalize_import_identifier(lo.text(name_node)) == name)
}
/// One parameter for the whole `pattern`, and the assignments of its parts.
fn push_matched_param(
    lo: &mut Lowering,
    pattern: TsNode,
    out: &mut Vec<NodeId>,
    binds: &mut Vec<NodeId>,
) {
    if ident_of(lo, pattern).is_some() {
        return push_pattern_params(lo, pattern, out);
    }
    let span = lo.span(pattern);
    let value = lo.matched_var(pattern, span);
    let assigns = rust_bind_pattern(lo, pattern, value, span);
    let name = match assigns.is_empty() {
        true => Payload::None,
        false => lo.b.payload(value),
    };
    binds.extend(assigns);
    out.push(lo.add(NodeKind::Param, name, span, &[]));
}
fn push_pattern_params(lo: &mut Lowering, pat: TsNode, out: &mut Vec<NodeId>) {
    match pat.kind() {
        "tuple_pattern" | "tuple_expression" => {
            // `_` is an anonymous token; it still holds its place in `|(_, v)|`.
            for child in (0..pat.child_count()).filter_map(|index| child_at(pat, index)) {
                if child.kind() == "_" {
                    out.push(lo.add(NodeKind::Param, Payload::None, lo.span(child), &[]));
                } else if child.is_named() && !crate::lower::is_trivia(child.kind()) {
                    push_pattern_params(lo, child, out);
                }
            }
        }
        _ => {
            let span = lo.span(pat);
            match ident_of(lo, pat) {
                Some(sym) => out.push(lo.add(NodeKind::Param, Payload::Name(sym), span, &[])),
                None => out.push(lo.add(NodeKind::Param, Payload::None, span, &[])),
            }
        }
    }
}
/// Lower a function body block, wrapping its tail expression in a `Return` — in
/// Rust the block's final expression *is* the return value, so this converges with
/// an explicit `return` (and with other languages' explicit returns).
pub(super) fn lower_fn_body(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let children = Lowering::named_children(node);
    let n = children.len();
    let mut stmts = Vec::new();
    for (idx, child) in children.into_iter().enumerate() {
        let k = child.kind();
        if idx + 1 == n && k == "expression_statement" && !lo.text(child).trim_end().ends_with(';')
        {
            let expr = first_named_non_comment(child).unwrap_or(child);
            let e = lower_expr(lo, expr);
            stmts.push(lo.add(NodeKind::Return, Payload::None, lo.span(child), &[e]));
        } else if idx + 1 == n && is_tail_expr(k) {
            let e = lower_expr(lo, child);
            stmts.push(lo.add(NodeKind::Return, Payload::None, lo.span(child), &[e]));
        } else if let Some(id) = lower_item(lo, child) {
            stmts.push(id);
        }
    }
    lo.add(NodeKind::Block, Payload::None, span, &stmts)
}
