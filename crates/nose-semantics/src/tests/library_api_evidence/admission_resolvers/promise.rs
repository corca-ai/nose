use super::*;

fn js_promise_then_call_il() -> (Il, Interner, NodeId, NodeId) {
    let interner = Interner::new();
    let mut b = IlBuilder::new(FileId(0));
    let receiver = b.add(NodeKind::Var, Payload::Cid(0), sp(77), &[]);
    let callee = b.add(
        NodeKind::Field,
        Payload::Name(interner.intern("then")),
        sp(78),
        &[receiver],
    );
    let callback = b.add(NodeKind::Lambda, Payload::None, sp(79), &[]);
    let call = b.add(NodeKind::Call, Payload::None, sp(80), &[callee, callback]);
    let root = b.add(NodeKind::Func, Payload::None, sp(81), &[call]);
    (
        finish_il(b, root, Lang::JavaScript),
        interner,
        call,
        receiver,
    )
}

fn js_promise_finally_call_il() -> (Il, Interner, NodeId, NodeId) {
    let interner = Interner::new();
    let mut b = IlBuilder::new(FileId(0));
    let receiver = b.add(NodeKind::Var, Payload::Cid(0), sp(82), &[]);
    let callee = b.add(
        NodeKind::Field,
        Payload::Name(interner.intern("finally")),
        sp(83),
        &[receiver],
    );
    let callback = b.add(NodeKind::Lambda, Payload::None, sp(84), &[]);
    let call = b.add(NodeKind::Call, Payload::None, sp(85), &[callee, callback]);
    let root = b.add(NodeKind::Func, Payload::None, sp(86), &[call]);
    (
        finish_il(b, root, Lang::JavaScript),
        interner,
        call,
        receiver,
    )
}

fn js_promise_resolve_call_il() -> (Il, Interner, NodeId, NodeId, NodeId) {
    let interner = Interner::new();
    let mut b = IlBuilder::new(FileId(0));
    let promise = b.add(
        NodeKind::Var,
        Payload::Name(interner.intern("Promise")),
        sp(82),
        &[],
    );
    let callee = b.add(
        NodeKind::Field,
        Payload::Name(interner.intern("resolve")),
        sp(83),
        &[promise],
    );
    let value = b.add(NodeKind::Lit, Payload::LitInt(1), sp(84), &[]);
    let call = b.add(NodeKind::Call, Payload::None, sp(85), &[callee, value]);
    let root = b.add(NodeKind::Func, Payload::None, sp(86), &[call]);
    (
        finish_il(b, root, Lang::JavaScript),
        interner,
        call,
        callee,
        promise,
    )
}

fn push_promise_resolve_dependencies(il: &mut Il, callee: NodeId, promise: NodeId) {
    il.push_evidence(language_core_symbol_record(
        0,
        EvidenceAnchor::source_span(il.node(callee).span),
        SymbolEvidenceKind::UnshadowedGlobal {
            name_hash: stable_symbol_hash("Promise"),
        },
        EvidenceStatus::Asserted,
        &[],
        Lang::JavaScript,
    ));
    il.push_evidence(evidence_with_dependencies(
        1,
        EvidenceAnchor::node(il.node(callee).span, NodeKind::Field),
        EvidenceKind::Symbol(SymbolEvidenceKind::QualifiedGlobal {
            path_hash: stable_symbol_hash("Promise.resolve"),
        }),
        EvidenceStatus::Asserted,
        vec![EvidenceId(0)],
    ));
    il.push_evidence(language_core_symbol_record(
        2,
        EvidenceAnchor::node(il.node(promise).span, NodeKind::Var),
        SymbolEvidenceKind::UnshadowedGlobal {
            name_hash: stable_symbol_hash("Promise"),
        },
        EvidenceStatus::Asserted,
        &[],
        Lang::JavaScript,
    ));
}

fn admitted_promise_continuation<T>(
    il: &mut Il,
    receiver: NodeId,
    call: NodeId,
    (contract_id, callee): (LibraryApiContractId, LibraryApiCalleeContract),
    admitted: impl Fn(&Il) -> Option<T>,
) -> T {
    il.push_evidence(evidence_with_dependencies(
        0,
        EvidenceAnchor::node(il.node(receiver).span, il.kind(receiver)),
        EvidenceKind::Domain(DomainEvidence::PromiseLike),
        EvidenceStatus::Asserted,
        vec![],
    ));
    let record = js_like_builtin_promise_record(
        1,
        il.node(call).span,
        contract_id,
        callee,
        EvidenceStatus::Asserted,
        &[0],
    );
    admitted_with_provenance(il, record, admitted)
}

#[test]
fn admitted_promise_finally_resolver_requires_future_receiver_proof() {
    let contract =
        library_promise_finally_contract(Lang::JavaScript, "finally", 1).expect("contract");
    let (mut il, interner, call, receiver) = js_promise_finally_call_il();
    let evidence = (contract.id, contract.callee);
    let resolved = admitted_promise_continuation(&mut il, receiver, call, evidence, |il| {
        admitted_promise_finally_at_call(il, &interner, call)
    });
    assert_eq!(resolved.contract.id, LibraryApiContractId::PromiseFinally);
    assert_eq!(resolved.receiver, Some(receiver));
}

#[test]
fn admitted_promise_then_resolver_requires_future_receiver_proof() {
    let contract = library_promise_then_contract(Lang::JavaScript, "then", 1).expect("contract");
    let (mut il, interner, call, receiver) = js_promise_then_call_il();
    let evidence = (contract.id, contract.callee);
    let resolved = admitted_promise_continuation(&mut il, receiver, call, evidence, |il| {
        admitted_promise_then_at_call(il, &interner, call)
    });
    assert_eq!(resolved.contract.id, LibraryApiContractId::PromiseThen);
    assert_eq!(resolved.receiver, Some(receiver));
}

#[test]
fn admitted_promise_then_can_consume_safe_api_result_domain_record() {
    let interner = Interner::new();
    let mut b = IlBuilder::new(FileId(0));
    let receiver = b.add(NodeKind::Var, Payload::Cid(0), sp(87), &[]);
    let first_field = b.add(
        NodeKind::Field,
        Payload::Name(interner.intern("then")),
        sp(88),
        &[receiver],
    );
    let first_callback = b.add(NodeKind::Lambda, Payload::None, sp(89), &[]);
    let first_call = b.add(
        NodeKind::Call,
        Payload::None,
        sp(90),
        &[first_field, first_callback],
    );
    let second_field = b.add(
        NodeKind::Field,
        Payload::Name(interner.intern("then")),
        sp(91),
        &[first_call],
    );
    let second_callback = b.add(NodeKind::Lambda, Payload::None, sp(92), &[]);
    let second_call = b.add(
        NodeKind::Call,
        Payload::None,
        sp(93),
        &[second_field, second_callback],
    );
    let root = b.add(NodeKind::Func, Payload::None, sp(94), &[second_call]);
    let mut il = finish_il(b, root, Lang::JavaScript);
    let contract =
        library_promise_then_contract(Lang::JavaScript, "then", 1).expect("Promise.then contract");

    il.push_evidence(evidence_with_dependencies(
        0,
        EvidenceAnchor::node(il.node(receiver).span, il.kind(receiver)),
        EvidenceKind::Domain(DomainEvidence::PromiseLike),
        EvidenceStatus::Asserted,
        vec![],
    ));
    il.push_evidence(js_like_builtin_promise_record(
        1,
        il.node(first_call).span,
        contract.id,
        contract.callee,
        EvidenceStatus::Asserted,
        &[0],
    ));
    il.push_evidence(js_like_builtin_promise_record(
        2,
        il.node(second_call).span,
        contract.id,
        contract.callee,
        EvidenceStatus::Asserted,
        &[1],
    ));

    assert!(
        il.evidence.iter().all(|record| !matches!(
            record.kind,
            EvidenceKind::Domain(DomainEvidence::PromiseLike)
                if record.anchor
                    == EvidenceAnchor::node(il.node(first_call).span, il.kind(first_call))
        )),
        "this test covers the LibraryApi result-domain fallback, not emitted call-node DomainEvidence"
    );
    assert!(
        admitted_promise_then_at_call(&il, &interner, first_call).is_some(),
        "first Promise.then occurrence must be admitted before it can prove a result domain"
    );
    let resolved = admitted_promise_then_at_call(&il, &interner, second_call)
        .expect("safe Promise.then result-domain API record admits chained then");
    assert_eq!(resolved.contract.id, LibraryApiContractId::PromiseThen);
    assert_eq!(resolved.receiver, Some(first_call));
}

#[test]
fn admitted_promise_resolve_resolver_requires_qualified_global_proof() {
    let contract = library_promise_resolve_contract(Lang::JavaScript, "Promise", "resolve", 1)
        .expect("Promise.resolve contract");

    let (mut il, interner, call, callee, promise) = js_promise_resolve_call_il();
    push_promise_resolve_dependencies(&mut il, callee, promise);
    let record = js_like_builtin_promise_record(
        3,
        il.node(call).span,
        contract.id,
        contract.callee,
        EvidenceStatus::Asserted,
        &[1, 2],
    );
    let resolved = admitted_with_provenance(&mut il, record, |il| {
        admitted_promise_resolve_at_call(il, &interner, call)
    });
    assert_eq!(
        resolved.contract.id,
        LibraryApiContractId::PromiseFactory(PromiseFactoryKind::Resolve)
    );
    assert_eq!(resolved.receiver, Some(promise));
}
