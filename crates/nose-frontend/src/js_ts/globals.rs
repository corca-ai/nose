use super::expressions::lower_expr;
use super::syntax::compact_js_expr;
use crate::lower::Lowering;
use nose_il::{
    contains_js_identifier, find_js_identifier, is_js_identifier_continue, stable_symbol_hash,
    EvidenceAnchor, EvidenceKind, GuardEvidenceKind, NodeId, NodeKind, Payload,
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

/// Whether the source before byte `end` binds `ident`. `None` means that this
/// prefix is not valid UTF-8.
pub(super) fn file_prefix_has_binding_ident(
    lo: &Lowering,
    end: usize,
    ident: &str,
) -> Option<bool> {
    let text = lo.valid_text;
    let prefix = text.get(..end)?;
    let symbol = lo.sym(ident);
    let cached = lo.js_file_binding_cache.borrow().get(&symbol).copied();
    let first_end = cached.unwrap_or_else(|| {
        let found = first_js_binding_end(text, ident);
        lo.js_file_binding_cache.borrow_mut().insert(symbol, found);
        found
    });
    // A longer prefix keeps every match, with one exception: a prefix that cuts
    // `PromiseLike` after `Promise` matches, and the longer one does not.
    if prefix.ends_with(ident) && text[end..].starts_with(is_js_identifier_continue) {
        let file_can_bind = first_end.is_some() || text.len() < lo.src.len();
        return Some(file_can_bind && first_js_binding_end(prefix, ident).is_some());
    }
    Some(first_end.is_some_and(|first| first <= end))
}

pub(super) fn js_binding_shadows_at(lo: &Lowering, node: TsNode, ident: &str) -> bool {
    let end = node.start_byte();
    let Some(file_prefix) = lo.src.get(..end) else {
        return false;
    };
    let file_binding = file_prefix_has_binding_ident(lo, end, ident);
    if file_binding == Some(true) {
        return true;
    }

    // A successful file-prefix scan covers each enclosing function body.
    // If decoding failed, a narrower function prefix can still be valid UTF-8.
    let scan_function_prefix = file_binding.is_none();
    let mut current = node;
    while let Some(parent) = current.parent() {
        if matches!(
            parent.kind(),
            "function_declaration" | "function" | "function_expression" | "arrow_function"
        ) {
            let start = parent.start_byte();
            if let Some(prefix) = file_prefix.get(start..) {
                let prefix = lo
                    .valid_text
                    .get(start..end)
                    .unwrap_or_else(|| std::str::from_utf8(prefix).unwrap_or(""));
                let header = prefix.find('{').map(|idx| &prefix[..idx]).unwrap_or(prefix);
                if contains_js_identifier(header, ident)
                    || (scan_function_prefix && first_js_binding_end(prefix, ident).is_some())
                {
                    return true;
                }
            }
        }
        current = parent;
    }
    false
}

/// End offset of the first binding of `ident`: the length of the shortest prefix
/// that contains the whole match.
fn first_js_binding_end(text: &str, ident: &str) -> Option<usize> {
    ["const", "let", "var", "function", "class"]
        .iter()
        .filter_map(|kw| keyword_binding_end(text, kw, ident))
        .chain(import_binding_end(text, ident))
        .min()
}

fn keyword_binding_end(text: &str, keyword: &str, ident: &str) -> Option<usize> {
    // The first match also ends first: a destructuring pattern that runs past a
    // later binding contains that binding's name.
    text.match_indices(keyword).find_map(|(idx, _)| {
        let before = text[..idx].chars().next_back();
        if before.is_some_and(is_js_identifier_continue) {
            return None;
        }
        let rest = &text[idx + keyword.len()..];
        if !rest.starts_with(char::is_whitespace) {
            return None;
        }
        let rest = rest.trim_start();
        let name_start = if starts_with_js_ident(rest, ident) {
            0
        } else {
            destructured_ident_start(rest, ident)?
        };
        Some(text.len() - rest.len() + name_start + ident.len())
    })
}

fn destructured_ident_start(text: &str, ident: &str) -> Option<usize> {
    if !text.starts_with(['{', '[']) {
        return None;
    }
    let pattern = text.split_once('=').map(|(lhs, _)| lhs).unwrap_or(text);
    find_js_identifier(pattern, ident)
}

fn import_binding_end(text: &str, ident: &str) -> Option<usize> {
    let end_in = |rest: &str, start: usize| text.len() - rest.len() + start + ident.len();
    let mut earliest_rest = None;
    let mut default_import = None;
    for (idx, _) in text.match_indices("import") {
        let before = text[..idx].chars().next_back();
        if before.is_some_and(is_js_identifier_continue) {
            continue;
        }
        let rest = text[idx + "import".len()..].trim_start();
        earliest_rest.get_or_insert(rest);
        if starts_with_js_ident(rest, ident) {
            default_import = Some(end_in(rest, 0));
            break;
        }
    }

    // The legacy prefix check deliberately treats these spellings anywhere
    // after an import keyword as a binding. Search the largest such suffix
    // once instead of allocating four needles and rescanning a shrinking file
    // suffix for every import declaration.
    let named_import = earliest_rest.and_then(|rest| {
        rest.match_indices(ident).find_map(|(idx, _)| {
            let before = &rest[..idx];
            let named = before.ends_with("{ ")
                || before.ends_with('{')
                || before.ends_with(", ")
                || before.ends_with(" as ");
            named.then(|| end_in(rest, idx))
        })
    });
    default_import.into_iter().chain(named_import).min()
}

fn starts_with_js_ident(text: &str, ident: &str) -> bool {
    text.starts_with(ident)
        && !text[ident.len()..]
            .chars()
            .next()
            .is_some_and(is_js_identifier_continue)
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
        .map(|o| lower_member_object(lo, o))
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
        lo.var(name, span)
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

#[cfg(test)]
mod tests {
    use super::import_binding_end;

    #[test]
    fn import_binding_scan_preserves_supported_spellings() {
        for source in [
            "import Promise from 'pkg'",
            "import { Promise } from 'pkg'",
            "import {Promise} from 'pkg'",
            "import { value, Promise } from 'pkg'",
            "import { value as Promise } from 'pkg'",
        ] {
            assert!(import_binding_end(source, "Promise").is_some(), "{source}");
        }
    }

    #[test]
    fn import_binding_scan_checks_later_default_imports_and_boundaries() {
        assert!(
            import_binding_end("import value from 'a'; import Promise from 'b'", "Promise")
                .is_some()
        );
        assert!(import_binding_end(
            "const reimport = true; import PromiseLike from 'b'",
            "Promise"
        )
        .is_none());
        assert!(import_binding_end("const Promise = 1", "Promise").is_none());
    }
}
