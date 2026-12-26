use super::*;

#[test]
fn admitted_collection_factory_resolver_requires_api_occurrence_evidence() {
    let contract = library_free_name_collection_factory_contract(Lang::Python, "list")
        .expect("Python list factory contract");

    let (mut il, interner, call, callee) = python_list_factory_call_il();
    il.push_evidence(language_core_symbol_record(
        0,
        EvidenceAnchor::node(il.node(callee).span, NodeKind::Var),
        SymbolEvidenceKind::UnshadowedGlobal {
            name_hash: stable_symbol_hash("list"),
        },
        EvidenceStatus::Asserted,
        &[],
        Lang::Python,
    ));
    let record = python_builtin_collection_factory_record(
        1,
        il.node(call).span,
        contract,
        EvidenceStatus::Asserted,
        &[0],
    );
    let occurrence = admitted_with_provenance(&mut il, record, |il| {
        admitted_free_name_collection_factory_at_call(il, &interner, call)
    });
    assert_eq!(
        occurrence.contract.id,
        LibraryApiContractId::PythonBuiltinCollectionFactory
    );
    assert_eq!(occurrence.callee, callee);
    assert_eq!(occurrence.receiver, None);
    assert_eq!(occurrence.arg_count, 1);
}

#[test]
fn admitted_rust_std_collection_factory_resolver_requires_pack_provenance() {
    let contract = library_free_name_collection_factory_contract(
        Lang::Rust,
        "std::collections::HashSet::from",
    )
    .expect("Rust std::collections HashSet::from contract");

    let (mut il, interner, call, callee) = rust_std_collection_factory_call_il();
    il.push_evidence(language_core_symbol_record(
        0,
        EvidenceAnchor::node(il.node(callee).span, NodeKind::Var),
        SymbolEvidenceKind::UnshadowedGlobal {
            name_hash: stable_symbol_hash("std::collections::HashSet::from"),
        },
        EvidenceStatus::Asserted,
        &[],
        Lang::Rust,
    ));
    let record = rust_stdlib_collection_factory_record(
        1,
        il.node(call).span,
        contract,
        EvidenceStatus::Asserted,
        &[0],
    );
    let occurrence = admitted_with_provenance(&mut il, record, |il| {
        admitted_free_name_collection_factory_at_call(il, &interner, call)
    });
    assert_eq!(
        occurrence.contract.id,
        LibraryApiContractId::RustStdCollectionFactory
    );
    assert_eq!(occurrence.callee, callee);
    assert_eq!(occurrence.receiver, None);
    assert_eq!(occurrence.arg_count, 1);
}

#[test]
fn admitted_rust_std_map_factory_resolver_requires_pack_provenance() {
    assert_rust_std_map_factory_requires_pack_provenance(RustStdMapFactoryAdmission::Call);
}

#[test]
fn admitted_java_collection_factory_resolver_requires_pack_provenance() {
    assert_java_collection_factory_requires_pack_provenance(JavaCollectionFactoryAdmission::Call);
}
