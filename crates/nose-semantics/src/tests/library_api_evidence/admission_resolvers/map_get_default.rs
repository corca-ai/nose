use super::*;

fn map_get_default_call_il(
    lang: Lang,
    method: &str,
    arg_count: usize,
) -> (Il, Interner, NodeId, NodeId) {
    let (il, interner, call, _callee, receiver) =
        receiver_method_call_il(lang, method, arg_count, 152);
    (il, interner, call, receiver)
}

fn push_map_receiver_dependency(il: &mut Il, receiver: NodeId) {
    il.push_evidence(evidence(
        0,
        EvidenceAnchor::node(il.node(receiver).span, il.kind(receiver)),
        EvidenceKind::Domain(DomainEvidence::Map),
        EvidenceStatus::Asserted,
    ));
}

fn assert_admitted_map_get_default(lang: Lang, method: &str, expected_args: MethodBuiltinArgs) {
    let (mut il, interner, call, receiver) = map_get_default_call_il(lang, method, 2);
    push_map_receiver_dependency(&mut il, receiver);
    let contract =
        library_map_get_default_contract(lang, method, 2).expect("map-get-default contract");
    let record = map_get_default_protocol_record(
        1,
        il.node(call).span,
        contract,
        EvidenceStatus::Asserted,
        &[0],
    );
    let occurrence = admitted_with_provenance(&mut il, record, |il| {
        admitted_library_method_call_at_call(il, &interner, call)
    });
    assert_eq!(
        occurrence.contract.id,
        LibraryApiContractId::MethodCall(MethodSemanticContract::Builtin(Builtin::GetOrDefault))
    );
    assert_eq!(occurrence.contract.result.args, expected_args);
    assert_eq!(
        occurrence.contract.result.receiver,
        MethodReceiverContract::ExactMap
    );
    assert_eq!(occurrence.receiver, Some(receiver));
    assert_eq!(occurrence.arg_count, 2);
}

#[test]
fn admitted_map_get_default_requires_protocol_pack_provenance() {
    assert_admitted_map_get_default(Lang::Python, "get", MethodBuiltinArgs::MapGetDefault);
    assert_admitted_map_get_default(
        Lang::Ruby,
        "fetch",
        MethodBuiltinArgs::MapGetDefaultOrZeroArgLambda,
    );
    assert_admitted_map_get_default(Lang::Java, "getOrDefault", MethodBuiltinArgs::MapGetDefault);
}

#[test]
fn forged_map_get_default_evidence_does_not_open_unsupported_arity() {
    let contract = library_map_get_default_contract(Lang::Java, "getOrDefault", 2)
        .expect("Java map-get-default contract");
    let (mut unsupported_arity, interner, call, receiver) =
        map_get_default_call_il(Lang::Java, "getOrDefault", 1);
    push_map_receiver_dependency(&mut unsupported_arity, receiver);
    unsupported_arity.push_evidence(map_get_default_protocol_record(
        1,
        unsupported_arity.node(call).span,
        contract,
        EvidenceStatus::Asserted,
        &[0],
    ));
    assert!(
        admitted_library_method_call_at_call(&unsupported_arity, &interner, call).is_none(),
        "forged map-get-default evidence cannot open unsupported source arity"
    );
}
