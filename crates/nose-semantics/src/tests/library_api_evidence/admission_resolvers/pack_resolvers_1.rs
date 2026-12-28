use super::*;

fn rust_result_predicate_call_il(method: &str) -> (Il, Interner, NodeId, NodeId) {
    let interner = Interner::new();
    let mut b = IlBuilder::new(FileId(0));
    let receiver = b.add(NodeKind::Var, Payload::Cid(0), sp(621), &[]);
    let callee = b.add(
        NodeKind::Field,
        Payload::Name(interner.intern(method)),
        sp(622),
        &[receiver],
    );
    let call = b.add(NodeKind::Call, Payload::None, sp(623), &[callee]);
    let root = b.add(NodeKind::Func, Payload::None, sp(624), &[call]);
    (finish_il(b, root, Lang::Rust), interner, call, receiver)
}

#[test]
fn admitted_rust_result_predicate_requires_result_receiver_and_pack_provenance() {
    let contract = library_rust_result_predicate_contract(Lang::Rust, "is_ok", 0)
        .expect("Rust Result is_ok contract");
    let (mut wrong_domain, interner, call, receiver) = rust_result_predicate_call_il("is_ok");
    wrong_domain.push_evidence(evidence(
        0,
        EvidenceAnchor::node(wrong_domain.node(receiver).span, NodeKind::Var),
        EvidenceKind::Domain(DomainEvidence::Option),
        EvidenceStatus::Asserted,
    ));
    wrong_domain.push_evidence(rust_stdlib_result_record(
        1,
        wrong_domain.node(call).span,
        contract.id,
        contract.callee,
        0,
        EvidenceStatus::Asserted,
        &[0],
    ));
    assert!(
        admitted_rust_result_predicate_at_call(&wrong_domain, &interner, call).is_none(),
        "Rust Result predicate must not admit an Option receiver dependency"
    );

    let (mut il, interner, call, receiver) = rust_result_predicate_call_il("is_ok");
    il.push_evidence(evidence(
        0,
        EvidenceAnchor::node(il.node(receiver).span, NodeKind::Var),
        EvidenceKind::Domain(DomainEvidence::Result),
        EvidenceStatus::Asserted,
    ));
    let record = rust_stdlib_result_record(
        1,
        il.node(call).span,
        contract.id,
        contract.callee,
        0,
        EvidenceStatus::Asserted,
        &[0],
    );
    let occurrence = admitted_with_provenance(&mut il, record, |il| {
        admitted_rust_result_predicate_at_call(il, &interner, call)
    });
    assert_eq!(occurrence.contract.id, LibraryApiContractId::RustResultIsOk);
    assert_eq!(occurrence.receiver, Some(receiver));
    assert_eq!(occurrence.arg_count, 0);
}

#[test]
fn admitted_rust_option_and_then_resolver_requires_pack_provenance() {
    let contract = library_rust_option_and_then_contract(Lang::Rust, "and_then", 1)
        .expect("Rust Option and_then contract");

    let (mut il, interner, call, receiver) = rust_option_and_then_call_il();
    il.push_evidence(evidence(
        0,
        EvidenceAnchor::node(il.node(receiver).span, NodeKind::Var),
        EvidenceKind::Domain(DomainEvidence::Option),
        EvidenceStatus::Asserted,
    ));
    let record = rust_stdlib_option_record(
        1,
        il.node(call).span,
        contract.id,
        contract.callee,
        1,
        EvidenceStatus::Asserted,
        &[0],
    );
    let occurrence = admitted_with_provenance(&mut il, record, |il| {
        admitted_rust_option_and_then_at_call(il, &interner, call)
    });
    assert_eq!(
        occurrence.contract.id,
        LibraryApiContractId::RustOptionAndThen
    );
    assert_eq!(occurrence.receiver, Some(receiver));
    assert_eq!(occurrence.arg_count, 1);
}

#[test]
fn admitted_free_function_builtin_resolver_requires_api_occurrence_evidence() {
    let contract = library_free_function_builtin_contract(Lang::Python, "len", 1)
        .expect("Python len contract");
    let (mut il, interner, call, callee) = python_len_builtin_call_il();
    il.push_evidence(language_core_symbol_record(
        0,
        EvidenceAnchor::node(il.node(callee).span, NodeKind::Var),
        SymbolEvidenceKind::UnshadowedGlobal {
            name_hash: stable_symbol_hash("len"),
        },
        EvidenceStatus::Asserted,
        &[],
        Lang::Python,
    ));
    let record = free_function_builtin_protocol_record(
        1,
        il.node(call).span,
        contract,
        1,
        EvidenceStatus::Asserted,
        &[0],
    );
    let occurrence = admitted_with_provenance(&mut il, record, |il| {
        admitted_free_function_builtin_at_call(il, &interner, call)
    });
    assert_eq!(occurrence.contract.id, contract.id);
    assert_eq!(occurrence.contract.result.builtin, Builtin::Len);
    assert_eq!(occurrence.callee, callee);
    assert_eq!(occurrence.receiver, None);
    assert_eq!(occurrence.arg_count, 1);
}

#[test]
fn admitted_free_function_builtin_rejects_broad_symbol_dependency() {
    let (mut il, interner, call, callee) = python_len_builtin_call_il();
    let contract = library_free_function_builtin_contract(Lang::Python, "len", 1)
        .expect("Python len contract");
    il.push_evidence(evidence(
        0,
        EvidenceAnchor::node(il.node(callee).span, NodeKind::Var),
        EvidenceKind::Symbol(SymbolEvidenceKind::UnshadowedGlobal {
            name_hash: stable_symbol_hash("len"),
        }),
        EvidenceStatus::Asserted,
    ));
    il.push_evidence(free_function_builtin_protocol_record(
        1,
        il.node(call).span,
        contract,
        1,
        EvidenceStatus::Asserted,
        &[0],
    ));

    assert!(
        admitted_free_function_builtin_at_call(&il, &interner, call).is_none(),
        "broad first-party unshadowed-global symbol evidence must not license builtin API evidence"
    );
}

#[test]
fn admitted_imported_namespace_function_resolver_requires_pack_provenance() {
    let contract = library_imported_namespace_function_contract(Lang::Python, "prod", 1)
        .expect("Python math.prod contract");

    let (mut il, interner, call, receiver) = python_math_prod_call_il();
    push_python_math_namespace_dependencies(&mut il, receiver);
    let record = python_stdlib_math_record(
        2,
        il.node(call).span,
        contract,
        1,
        EvidenceStatus::Asserted,
        &[1],
    );
    let occurrence = admitted_with_provenance(&mut il, record, |il| {
        admitted_imported_namespace_function_at_call(il, &interner, call)
    });
    let field_callee = il.children(call)[0];
    assert_eq!(occurrence.contract.id, contract.id);
    assert_eq!(occurrence.callee, field_callee);
    assert_eq!(occurrence.receiver, Some(receiver));
    assert_eq!(occurrence.arg_count, 1);

    let (mut wrong_arity, interner, call, receiver) = python_math_prod_call_il_with_arg_count(3);
    push_python_math_namespace_dependencies(&mut wrong_arity, receiver);
    wrong_arity.push_evidence(python_stdlib_math_record(
        2,
        wrong_arity.node(call).span,
        contract,
        3,
        EvidenceStatus::Asserted,
        &[1],
    ));
    assert!(
        admitted_imported_namespace_function_at_call(&wrong_arity, &interner, call).is_none(),
        "Python math.prod evidence with unsupported arity is rejected"
    );
}

#[test]
fn admitted_imported_namespace_function_rejects_broad_namespace_dependency() {
    let (mut il, interner, call, receiver) = python_math_prod_call_il();
    let contract = library_imported_namespace_function_contract(Lang::Python, "prod", 1)
        .expect("Python math.prod contract");
    let namespace_symbol = EvidenceKind::Symbol(SymbolEvidenceKind::ImportedNamespace {
        module_hash: stable_symbol_hash("math"),
    });
    il.push_evidence(evidence(
        0,
        EvidenceAnchor::binding(sp(66), stable_symbol_hash("math")),
        namespace_symbol,
        EvidenceStatus::Asserted,
    ));
    il.push_evidence(evidence_with_dependencies(
        1,
        EvidenceAnchor::node(il.node(receiver).span, NodeKind::Var),
        namespace_symbol,
        EvidenceStatus::Asserted,
        vec![EvidenceId(0)],
    ));
    il.push_evidence(python_stdlib_math_record(
        2,
        il.node(call).span,
        contract,
        1,
        EvidenceStatus::Asserted,
        &[1],
    ));

    assert!(
        admitted_imported_namespace_function_at_call(&il, &interner, call).is_none(),
        "broad first-party namespace occurrence evidence must not license imported API evidence"
    );
}
