use super::*;

fn iterator_identity_call_il(lang: Lang, method: &str) -> (Il, Interner, NodeId, NodeId) {
    iterator_identity_call_il_with_args(lang, method, 0)
}

fn iterator_identity_call_il_with_args(
    lang: Lang,
    method: &str,
    arg_count: usize,
) -> (Il, Interner, NodeId, NodeId) {
    let interner = Interner::new();
    let mut b = IlBuilder::new(FileId(0));
    let receiver = b.add(NodeKind::Var, Payload::Cid(0), sp(150), &[]);
    let callee = b.add(
        NodeKind::Field,
        Payload::Name(interner.intern(method)),
        sp(151),
        &[receiver],
    );
    let args = (0..arg_count)
        .map(|idx| {
            b.add(
                NodeKind::Lit,
                Payload::LitInt(idx as i64),
                sp(152 + idx as u32),
                &[],
            )
        })
        .collect::<Vec<_>>();
    let mut children = Vec::with_capacity(args.len() + 1);
    children.push(callee);
    children.extend(args);
    let call = b.add(NodeKind::Call, Payload::None, sp(160), &children);
    let root = b.add(NodeKind::Func, Payload::None, sp(153), &[call]);
    (finish_il(b, root, lang), interner, call, receiver)
}

fn push_protocol_receiver_dependency(il: &mut Il, receiver: NodeId) {
    il.push_evidence(evidence(
        0,
        EvidenceAnchor::node(il.node(receiver).span, il.kind(receiver)),
        EvidenceKind::Domain(DomainEvidence::Collection),
        EvidenceStatus::Asserted,
    ));
}

#[test]
fn admitted_iterator_identity_adapter_requires_protocol_pack_provenance() {
    let contract = library_iterator_identity_adapter_contract(Lang::Rust, "iter", 0)
        .expect("Rust iter contract");

    let (mut il, interner, call, receiver) = iterator_identity_call_il(Lang::Rust, "iter");
    push_protocol_receiver_dependency(&mut il, receiver);
    let record = iterator_identity_adapter_record(
        1,
        il.node(call).span,
        contract.id,
        contract.callee,
        0,
        EvidenceStatus::Asserted,
        &[0],
    );
    let occurrence = admitted_with_provenance(&mut il, record, |il| {
        admitted_iterator_identity_adapter_at_call(il, &interner, call)
    });
    assert_eq!(
        occurrence.contract.id,
        LibraryApiContractId::IteratorIdentityAdapter
    );
    assert_eq!(occurrence.receiver, Some(receiver));
    assert_eq!(occurrence.arg_count, 0);
}

#[test]
fn forged_iterator_identity_adapter_evidence_does_not_open_unsupported_shapes() {
    let contract = library_iterator_identity_adapter_contract(Lang::Rust, "iter", 0)
        .expect("Rust iter contract");

    let (mut unsupported_arity, interner, call, receiver) =
        iterator_identity_call_il_with_args(Lang::Rust, "iter", 1);
    push_protocol_receiver_dependency(&mut unsupported_arity, receiver);
    unsupported_arity.push_evidence(iterator_identity_adapter_record(
        1,
        unsupported_arity.node(call).span,
        contract.id,
        contract.callee,
        1,
        EvidenceStatus::Asserted,
        &[0],
    ));
    assert!(
        admitted_iterator_identity_adapter_at_call(&unsupported_arity, &interner, call).is_none(),
        "protocol-pack evidence does not open unsupported iterator adapter arities"
    );

    let (mut unsupported_language, interner, call, receiver) =
        iterator_identity_call_il(Lang::JavaScript, "collect");
    push_protocol_receiver_dependency(&mut unsupported_language, receiver);
    unsupported_language.push_evidence(iterator_identity_adapter_record(
        1,
        unsupported_language.node(call).span,
        contract.id,
        contract.callee,
        0,
        EvidenceStatus::Asserted,
        &[0],
    ));
    assert!(
        admitted_iterator_identity_adapter_at_call(&unsupported_language, &interner, call)
            .is_none(),
        "protocol-pack evidence does not open non-owned language/method shapes"
    );
}

#[test]
fn admitted_java_stream_identity_adapter_uses_same_protocol_pack() {
    let contract = library_iterator_identity_adapter_contract(Lang::Java, "stream", 0)
        .expect("Java stream contract");
    let (mut il, interner, call, receiver) = iterator_identity_call_il(Lang::Java, "stream");
    push_protocol_receiver_dependency(&mut il, receiver);
    il.push_evidence(iterator_identity_adapter_record(
        1,
        il.node(call).span,
        contract.id,
        contract.callee,
        0,
        EvidenceStatus::Asserted,
        &[0],
    ));
    let occurrence = admitted_iterator_identity_adapter_at_call(&il, &interner, call).unwrap();
    assert_eq!(
        occurrence.contract.id,
        LibraryApiContractId::IteratorIdentityAdapter
    );
    assert_eq!(occurrence.receiver, Some(receiver));
    assert_eq!(occurrence.arg_count, 0);
}
