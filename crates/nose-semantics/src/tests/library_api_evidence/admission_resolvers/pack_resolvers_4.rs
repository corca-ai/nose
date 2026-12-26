use super::*;

#[test]
fn admitted_rust_vec_new_factory_resolver_requires_pack_provenance() {
    let contract =
        library_rust_vec_new_factory_contract(Lang::Rust, "Vec::new").expect("Vec::new contract");

    let (mut il, interner, call, callee) = rust_vec_new_call_il();
    il.push_evidence(language_core_symbol_record(
        0,
        EvidenceAnchor::node(il.node(callee).span, NodeKind::Var),
        SymbolEvidenceKind::UnshadowedGlobal {
            name_hash: stable_symbol_hash("Vec::new"),
        },
        EvidenceStatus::Asserted,
        &[],
        Lang::Rust,
    ));
    let record = rust_stdlib_vec_record(
        1,
        il.node(call).span,
        contract,
        0,
        EvidenceStatus::Asserted,
        &[0],
    );
    let occurrence = admitted_with_provenance(&mut il, record, |il| {
        admitted_rust_vec_new_factory_at_call(il, &interner, call)
    });
    assert_eq!(
        occurrence.contract.id,
        LibraryApiContractId::RustVecNewFactory
    );
    assert_eq!(occurrence.callee, callee);
    assert_eq!(occurrence.receiver, None);
    assert_eq!(occurrence.arg_count, 0);
}

#[test]
fn admitted_rust_vec_macro_factory_resolver_requires_pack_provenance() {
    let contract =
        library_rust_vec_macro_factory_contract(Lang::Rust, "vec").expect("vec! contract");

    let (mut il, interner, call, callee) = rust_vec_macro_call_il();
    il.push_evidence(evidence(
        0,
        EvidenceAnchor::source_span(il.node(call).span),
        EvidenceKind::Source(SourceFactKind::Call(SourceCallKind::MacroInvocation)),
        EvidenceStatus::Asserted,
    ));
    il.push_evidence(language_core_symbol_record(
        1,
        EvidenceAnchor::node(il.node(callee).span, NodeKind::Var),
        SymbolEvidenceKind::UnshadowedGlobal {
            name_hash: stable_symbol_hash("vec"),
        },
        EvidenceStatus::Asserted,
        &[],
        Lang::Rust,
    ));
    let record = rust_stdlib_vec_record(
        2,
        il.node(call).span,
        contract,
        1,
        EvidenceStatus::Asserted,
        &[0, 1],
    );
    let occurrence = admitted_with_provenance(&mut il, record, |il| {
        admitted_rust_vec_macro_factory_at_call(il, &interner, call)
    });
    assert_eq!(
        occurrence.contract.id,
        LibraryApiContractId::RustVecMacroFactory
    );
    assert_eq!(occurrence.callee, callee);
    assert_eq!(occurrence.receiver, None);
    assert_eq!(occurrence.arg_count, 1);
}

#[test]
fn admitted_imported_collection_factory_resolver_requires_pack_provenance() {
    let contract =
        library_imported_collection_factory_contract(Lang::Python, "collections", "deque")
            .expect("Python collections.deque factory contract");
    let imported_binding = EvidenceKind::Symbol(SymbolEvidenceKind::ImportedBinding {
        module_hash: stable_symbol_hash("collections"),
        exported_hash: stable_symbol_hash("deque"),
    });

    let (mut il, interner, call, callee) = python_deque_factory_call_il();
    il.push_evidence(evidence(
        0,
        EvidenceAnchor::binding(sp(61), stable_symbol_hash("Values")),
        imported_binding,
        EvidenceStatus::Asserted,
    ));
    il.push_evidence(evidence_with_dependencies(
        1,
        EvidenceAnchor::node(il.node(callee).span, NodeKind::Var),
        imported_binding,
        EvidenceStatus::Asserted,
        vec![EvidenceId(0)],
    ));
    let record = python_stdlib_collection_factory_record(
        2,
        il.node(call).span,
        contract,
        EvidenceStatus::Asserted,
        &[1],
    );
    let occurrence = admitted_with_provenance(&mut il, record, |il| {
        admitted_imported_collection_factory_at_call(il, &interner, call)
    });
    assert_eq!(
        occurrence.contract.id,
        LibraryApiContractId::PythonImportedCollectionFactory
    );
    assert_eq!(occurrence.callee, callee);
    assert_eq!(occurrence.receiver, None);
    assert_eq!(occurrence.arg_count, 1);
}

#[test]
fn admitted_ruby_set_factory_resolver_requires_pack_provenance() {
    let contract =
        library_ruby_set_factory_contract(Lang::Ruby, "Set", "new", 1).expect("Set.new contract");

    let (mut il, interner, call, receiver) = ruby_set_factory_call_il();
    push_ruby_set_require_dependencies(&mut il, receiver);
    let record = ruby_stdlib_set_record(
        3,
        il.node(call).span,
        contract,
        EvidenceStatus::Asserted,
        &[0, 2],
    );
    let occurrence = admitted_with_provenance(&mut il, record, |il| {
        admitted_ruby_set_factory_at_call(il, &interner, call)
    });
    let field_callee = il.children(call)[0];
    assert_eq!(occurrence.contract.id, LibraryApiContractId::RubySetFactory);
    assert_eq!(occurrence.callee, field_callee);
    assert_eq!(occurrence.receiver, Some(receiver));
    assert_eq!(occurrence.arg_count, 1);
}
