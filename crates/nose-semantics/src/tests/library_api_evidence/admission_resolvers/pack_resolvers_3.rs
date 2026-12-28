use super::*;

#[test]
fn admitted_java_map_factory_resolver_requires_pack_provenance() {
    assert_java_map_factory_requires_pack_provenance(JavaMapFactoryAdmission::Call);
}

#[test]
fn admitted_java_guava_map_factory_resolver_requires_guava_pack_provenance() {
    let (il, interner, call, _callee, _receiver) = java_guava_map_factory_call_il();
    assert!(
        admitted_java_map_factory_at_call(&il, &interner, call).is_none(),
        "raw Guava ImmutableMap.of(...) shape alone must not admit map factory semantics"
    );

    let contract = library_java_map_factory_contract(Lang::Java, "ImmutableMap", "of")
        .expect("ImmutableMap.of contract");

    let (mut wrong_pack, interner, call, _callee, receiver) = java_guava_map_factory_call_il();
    push_java_guava_import_dependencies(&mut wrong_pack, receiver);
    wrong_pack.push_evidence(library_api_record_with_provenance_and_arity(
        2,
        wrong_pack.node(call).span,
        contract.id,
        contract.callee,
        2,
        EvidenceStatus::Asserted,
        &[1],
        JAVA_STDLIB_MAP_FACTORY_PACK_ID,
        JAVA_STDLIB_MAP_FACTORY_PRODUCER_ID,
    ));
    assert!(
        admitted_java_map_factory_at_call(&wrong_pack, &interner, call).is_none(),
        "Guava ImmutableMap.of evidence under the stdlib map pack is rejected"
    );

    let (mut admitted, interner, call, callee, receiver) = java_guava_map_factory_call_il();
    push_java_guava_import_dependencies(&mut admitted, receiver);
    admitted.push_evidence(library_api_record_with_provenance_and_arity(
        2,
        admitted.node(call).span,
        contract.id,
        contract.callee,
        2,
        EvidenceStatus::Asserted,
        &[1],
        JAVA_GUAVA_IMMUTABLE_COLLECTION_FACTORY_PACK_ID,
        JAVA_GUAVA_IMMUTABLE_COLLECTION_FACTORY_PRODUCER_ID,
    ));

    let occurrence = admitted_java_map_factory_at_call(&admitted, &interner, call).unwrap();
    assert_eq!(
        occurrence.contract.id,
        LibraryApiContractId::JavaMapFactory(JavaMapFactoryKind::GuavaImmutableMapOf)
    );
    assert_eq!(occurrence.callee, callee);
    assert_eq!(occurrence.receiver, Some(receiver));
    assert_eq!(occurrence.arg_count, 2);
}

#[test]
fn admitted_java_map_entry_resolver_requires_pack_provenance() {
    let contract =
        library_java_map_entry_contract(Lang::Java, "Map", "entry").expect("Map.entry contract");

    let (mut il, interner, call, callee, receiver) = java_map_entry_call_il();
    push_java_map_import_dependencies(&mut il, receiver);
    let record = java_stdlib_map_entry_record(
        2,
        il.node(call).span,
        contract,
        2,
        EvidenceStatus::Asserted,
        &[1],
    );
    let occurrence = admitted_with_provenance(&mut il, record, |il| {
        admitted_java_map_entry_at_call(il, &interner, call)
    });
    assert_eq!(
        occurrence.contract.id,
        LibraryApiContractId::JavaMapEntryFactory
    );
    assert_eq!(occurrence.callee, callee);
    assert_eq!(occurrence.receiver, Some(receiver));
    assert_eq!(occurrence.arg_count, 2);

    let (mut wrong_arity, interner, call, _callee, receiver) =
        java_map_entry_call_il_with_arg_count(3);
    push_java_map_import_dependencies(&mut wrong_arity, receiver);
    wrong_arity.push_evidence(java_stdlib_map_entry_record(
        2,
        wrong_arity.node(call).span,
        contract,
        3,
        EvidenceStatus::Asserted,
        &[1],
    ));
    assert!(
        admitted_java_map_entry_at_call(&wrong_arity, &interner, call).is_none(),
        "Java Map.entry evidence with unsupported arity is rejected"
    );
}

#[test]
fn admitted_js_set_constructor_resolver_requires_pack_provenance() {
    assert_js_collection_constructor_requires_pack_provenance(JsCollectionConstructorKind::Set);
}

#[test]
fn admitted_js_map_constructor_resolver_requires_pack_provenance() {
    assert_js_collection_constructor_requires_pack_provenance(JsCollectionConstructorKind::Map);
}

#[test]
fn admitted_java_collection_constructor_resolver_requires_pack_provenance() {
    let contract = library_java_collection_constructor_contract(Lang::Java, "ArrayList", 0)
        .expect("ArrayList constructor contract");

    let (mut il, interner, call, callee) = java_collection_constructor_call_il();
    push_java_collection_constructor_dependencies(&mut il, call, callee);
    let record = java_stdlib_collection_constructor_record(
        3,
        il.node(call).span,
        contract,
        0,
        EvidenceStatus::Asserted,
        &[0, 2],
    );
    let occurrence = admitted_with_provenance(&mut il, record, |il| {
        admitted_java_collection_constructor_at_call(il, &interner, call)
    });
    assert_eq!(
        occurrence.contract.id,
        LibraryApiContractId::JavaCollectionConstructor(JavaCollectionConstructorKind::EmptyList)
    );
    assert_eq!(occurrence.callee, callee);
    assert_eq!(occurrence.receiver, None);
    assert_eq!(occurrence.arg_count, 0);
}
