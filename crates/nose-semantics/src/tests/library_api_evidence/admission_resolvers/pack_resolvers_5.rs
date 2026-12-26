use super::*;

#[test]
fn admitted_static_collection_adapter_resolver_requires_import_backed_api_occurrence_evidence() {
    let contract = library_static_collection_adapter_contract(Lang::Java, "Arrays", "stream", 1)
        .expect("Java Arrays.stream contract");

    let (mut il, interner, call, receiver) = java_arrays_stream_call_il();
    let imported_binding = EvidenceKind::Symbol(SymbolEvidenceKind::ImportedBinding {
        module_hash: stable_symbol_hash("java.util"),
        exported_hash: stable_symbol_hash("Arrays"),
    });
    il.push_evidence(evidence(
        0,
        EvidenceAnchor::binding(sp(66), stable_symbol_hash("Arrays")),
        imported_binding,
        EvidenceStatus::Asserted,
    ));
    il.push_evidence(evidence_with_dependencies(
        1,
        EvidenceAnchor::node(il.node(receiver).span, NodeKind::Var),
        imported_binding,
        EvidenceStatus::Asserted,
        vec![EvidenceId(0)],
    ));
    let record = java_stdlib_static_collection_adapter_record(
        2,
        il.node(call).span,
        contract,
        1,
        EvidenceStatus::Asserted,
        &[1],
    );
    let occurrence = admitted_with_provenance(&mut il, record, |il| {
        admitted_static_collection_adapter_at_call(il, &interner, call)
    });
    assert_eq!(occurrence.contract.id, contract.id);
    assert_eq!(occurrence.receiver, Some(receiver));
    assert_eq!(occurrence.arg_count, 1);

    let (mut wrong_arity, interner, call, receiver) = java_arrays_stream_call_il_with_arg_count(2);
    wrong_arity.push_evidence(evidence(
        0,
        EvidenceAnchor::binding(sp(66), stable_symbol_hash("Arrays")),
        imported_binding,
        EvidenceStatus::Asserted,
    ));
    wrong_arity.push_evidence(evidence_with_dependencies(
        1,
        EvidenceAnchor::node(wrong_arity.node(receiver).span, NodeKind::Var),
        imported_binding,
        EvidenceStatus::Asserted,
        vec![EvidenceId(0)],
    ));
    wrong_arity.push_evidence(java_stdlib_static_collection_adapter_record(
        2,
        wrong_arity.node(call).span,
        contract,
        2,
        EvidenceStatus::Asserted,
        &[1],
    ));
    assert!(
        admitted_static_collection_adapter_at_call(&wrong_arity, &interner, call).is_none(),
        "Java Arrays.stream evidence with unsupported arity is rejected"
    );
}
