//! `const { setTimeout } = require("timers/promises")`.
use super::declarations::{is_const_lexical_declaration, object_pattern_projections};
use super::shadowing::js_binding_shadows_at;
use super::syntax::static_string_key;
use crate::lower::Lowering;
use nose_il::{
    stable_symbol_hash, EvidenceAnchor, EvidenceKind, NodeKind, Span, SymbolEvidenceKind,
};
use tree_sitter::Node as TsNode;

pub(super) fn record_commonjs_node_timers_promise_import_bindings(
    lo: &mut Lowering,
    declaration: TsNode,
    pattern: TsNode,
    value: TsNode,
    binding_span: Span,
) {
    if !is_const_lexical_declaration(declaration) {
        return;
    }
    let Some(projections) = object_pattern_projections(lo, pattern) else {
        return;
    };
    let Some((module, require_callee)) = static_require_module(lo, value) else {
        return;
    };
    if !is_node_timers_promise_module(&module) || js_require_shadowed_at(lo, require_callee) {
        return;
    }

    let require_dependency = lo.record_evidence(
        EvidenceAnchor::node(lo.span(require_callee), NodeKind::Var),
        EvidenceKind::Symbol(SymbolEvidenceKind::UnshadowedGlobal {
            name_hash: stable_symbol_hash("require"),
        }),
        "symbol_commonjs_require_unshadowed",
    );
    for (_, exported, local) in projections {
        if !is_node_timers_promise_export(&exported) {
            continue;
        }
        let _ = crate::lower::import_binding_evidence_only_with_dependencies(
            lo,
            binding_span,
            &local,
            &module,
            &exported,
            vec![require_dependency],
        );
    }
}

fn static_require_module<'a>(lo: &Lowering<'a>, value: TsNode<'a>) -> Option<(String, TsNode<'a>)> {
    if value.kind() != "call_expression" {
        return None;
    }
    let callee = value.child_by_field_name("function")?;
    if callee.kind() != "identifier" || lo.text(callee) != "require" {
        return None;
    }
    let args = value.child_by_field_name("arguments")?;
    let args = Lowering::named_children(args);
    let [arg] = args.as_slice() else {
        return None;
    };
    let module = static_string_key(lo, *arg)?;
    Some((module, callee))
}

fn js_require_shadowed_at(lo: &Lowering, require_callee: TsNode) -> bool {
    js_binding_shadows_at(lo, require_callee, "require")
}

fn is_node_timers_promise_module(module: &str) -> bool {
    matches!(module, "node:timers/promises" | "timers/promises")
}

fn is_node_timers_promise_export(exported: &str) -> bool {
    matches!(exported, "setTimeout" | "setImmediate")
}
