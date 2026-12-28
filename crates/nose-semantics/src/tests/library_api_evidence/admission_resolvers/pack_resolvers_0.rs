use super::*;

#[test]
fn imported_namespace_receiver_dependency_rejects_conflicting_symbol_identity() {
    let (mut il, interner, call, fmt) = go_fmt_println_call_il();
    let contract =
        library_method_call_contract(Lang::Go, "Println", 1).expect("Go fmt.Println contract");
    let fmt_symbol = SymbolEvidenceKind::ImportedNamespace {
        module_hash: stable_symbol_hash("fmt"),
    };
    il.push_evidence(language_core_symbol_record(
        0,
        EvidenceAnchor::binding(sp(63), stable_symbol_hash("fmt")),
        fmt_symbol,
        EvidenceStatus::Asserted,
        &[],
        Lang::Go,
    ));
    il.push_evidence(language_core_symbol_record(
        1,
        EvidenceAnchor::node(il.node(fmt).span, NodeKind::Var),
        fmt_symbol,
        EvidenceStatus::Asserted,
        &[0],
        Lang::Go,
    ));
    assert_eq!(
        library_api_receiver_dependencies_for_call(&il, &interner, call, contract.callee),
        Some(vec![EvidenceId(1)])
    );

    il.push_evidence(language_core_symbol_record(
        9,
        EvidenceAnchor::node(il.node(fmt).span, NodeKind::Var),
        SymbolEvidenceKind::ImportedNamespace {
            module_hash: stable_symbol_hash("log"),
        },
        EvidenceStatus::Asserted,
        &[],
        Lang::Go,
    ));
    assert!(
        library_api_receiver_dependencies_for_call(&il, &interner, call, contract.callee).is_none(),
        "conflicting same-anchor language-core namespace evidence must close receiver dependency generation"
    );
}

#[test]
fn admitted_library_api_call_resolvers_require_evidence() {
    assert_rust_option_some_requires_pack_provenance(RustOptionSomeAdmission::Call);
}

#[test]
fn admitted_property_node_resolver_requires_api_occurrence_evidence() {
    let contract =
        library_property_builtin_contract(Lang::JavaScript, "length").expect("length contract");
    let (mut il, interner, field, receiver) = js_length_field_il();
    il.push_evidence(evidence(
        0,
        EvidenceAnchor::node(il.node(receiver).span, NodeKind::Var),
        EvidenceKind::Domain(DomainEvidence::Collection),
        EvidenceStatus::Asserted,
    ));
    let record = asserted_library_api_node_record_with_provenance(
        1,
        &il,
        field,
        contract.id,
        contract.callee,
        0,
        &[0],
        PROPERTY_BUILTIN_PROTOCOL_PACK_ID,
        PROPERTY_BUILTIN_PROTOCOL_PRODUCER_ID,
    );
    let resolved = admitted_with_provenance(&mut il, record, |il| {
        admitted_property_builtin_at_field(il, &interner, field)
    });
    assert_eq!(
        resolved.contract.id,
        LibraryApiContractId::PropertyBuiltin(Builtin::Len)
    );
    assert_eq!(resolved.contract.result, Builtin::Len);
    assert_eq!(resolved.node, field);
    assert_eq!(resolved.receiver, Some(receiver));
    assert_eq!(resolved.arg_count, 0);
}

#[test]
fn admitted_rust_option_some_node_resolver_requires_pack_provenance() {
    assert_rust_option_some_requires_pack_provenance(RustOptionSomeAdmission::Node);
}

#[test]
fn admitted_rust_option_none_sentinel_resolver_requires_pack_provenance() {
    let contract = library_rust_option_none_sentinel_contract(Lang::Rust, "None")
        .expect("Rust None sentinel contract");
    let (mut il, interner, none) = rust_none_node_il();
    il.push_evidence(language_core_symbol_record(
        0,
        EvidenceAnchor::node(il.node(none).span, NodeKind::Var),
        SymbolEvidenceKind::UnshadowedGlobal {
            name_hash: stable_symbol_hash("None"),
        },
        EvidenceStatus::Asserted,
        &[],
        Lang::Rust,
    ));
    let record = asserted_library_api_node_record_with_provenance(
        1,
        &il,
        none,
        contract.id,
        contract.callee,
        0,
        &[0],
        RUST_STDLIB_OPTION_PACK_ID,
        RUST_STDLIB_OPTION_PRODUCER_ID,
    );
    let sentinel = admitted_with_provenance(&mut il, record, |il| {
        admitted_rust_option_none_sentinel_at_node(il, &interner, none)
    });
    assert_eq!(sentinel.id, LibraryApiContractId::RustOptionNoneSentinel);
}
