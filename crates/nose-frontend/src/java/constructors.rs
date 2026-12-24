use super::*;

const JAVA_CONCURRENT_MODULE: &str = "java.util.concurrent";
const COMPLETABLE_FUTURE_TYPE: &str = "CompletableFuture";
const COMPLETABLE_FUTURE_QUALIFIED: &str = "java.util.concurrent.CompletableFuture";

pub(super) fn lower_empty_java_collection_constructor(
    lo: &mut Lowering,
    node: TsNode,
    args: &[NodeId],
    span: Span,
) -> Option<NodeId> {
    let ty = node.child_by_field_name("type")?;
    let type_span = lo.span(ty);
    let type_name = java_constructor_type_name(lo.text(ty));
    let contract = library_java_collection_constructor_contract(lo.lang, &type_name, args.len())?;
    let LibraryApiCalleeContract::JavaUtilConstructor { type_ref } = contract.callee else {
        return None;
    };
    let uses_simple_type = type_name == type_ref.simple_type();
    if uses_simple_type {
        let names = java_type_names(lo, node);
        let import = names.import_resolution(type_ref.module(), type_ref.simple_type());
        if !(import.exact || import.wildcard)
            || import.conflict
            || names.declares(type_ref.simple_type())
        {
            return None;
        }
    }
    match contract.result {
        LibraryCollectionFactoryResult::EmptySequence => Some(lower_java_construct_call(
            lo, &type_name, type_span, args, span,
        )),
        _ => None,
    }
}

pub(super) fn lower_java_completable_future_constructor(
    lo: &mut Lowering,
    node: TsNode,
    args: &[NodeId],
    span: Span,
) -> Option<NodeId> {
    let ty = node.child_by_field_name("type")?;
    let type_span = lo.span(ty);
    let type_name = java_constructor_type_name(lo.text(ty));
    match type_name.as_str() {
        COMPLETABLE_FUTURE_QUALIFIED => {}
        COMPLETABLE_FUTURE_TYPE => {
            let names = java_type_names(lo, node);
            let import = names.import_resolution(JAVA_CONCURRENT_MODULE, COMPLETABLE_FUTURE_TYPE);
            if import.conflict
                || !(import.exact || import.wildcard)
                || names.declares(COMPLETABLE_FUTURE_TYPE)
            {
                return None;
            }
            if import.exact {
                lo.record_evidence(
                    EvidenceAnchor::binding(type_span, stable_symbol_hash(COMPLETABLE_FUTURE_TYPE)),
                    EvidenceKind::Symbol(SymbolEvidenceKind::ImportedBinding {
                        module_hash: stable_symbol_hash(JAVA_CONCURRENT_MODULE),
                        exported_hash: stable_symbol_hash(COMPLETABLE_FUTURE_TYPE),
                    }),
                    "java_completable_future_constructor_import",
                );
            }
        }
        _ => return None,
    }

    Some(lower_java_construct_call(
        lo, &type_name, type_span, args, span,
    ))
}

pub(super) fn lower_java_construct_call(
    lo: &mut Lowering,
    type_name: &str,
    type_span: Span,
    args: &[NodeId],
    span: Span,
) -> NodeId {
    let callee = lo.add(
        NodeKind::Var,
        Payload::Name(lo.sym(type_name)),
        type_span,
        &[],
    );
    let mut kids = Vec::with_capacity(args.len() + 1);
    kids.push(callee);
    kids.extend_from_slice(args);
    lo.record_source_fact(span, SourceFactKind::Call(SourceCallKind::Construct));
    lo.add(NodeKind::Call, Payload::None, span, &kids)
}

pub(super) fn java_constructor_type_name(text: &str) -> String {
    text.split('<')
        .next()
        .unwrap_or(text)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect()
}

/// The class that `new T<…>(…)` instantiates: type arguments do not exist at run time.
pub(super) fn java_erased_type_name(text: &str) -> String {
    let mut depth = 0usize;
    text.chars()
        .filter(|&c| {
            match c {
                '<' => depth += 1,
                '>' => {
                    depth = depth.saturating_sub(1);
                    return false;
                }
                _ => {}
            }
            depth == 0 && !c.is_whitespace()
        })
        .collect()
}
