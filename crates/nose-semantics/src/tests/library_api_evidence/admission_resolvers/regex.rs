use super::*;

fn js_regex_test_call_il() -> (Il, Interner, NodeId, NodeId, NodeId) {
    let interner = Interner::new();
    let mut b = IlBuilder::new(FileId(0));
    let regex = b.add(
        NodeKind::Lit,
        Payload::LitStr(stable_symbol_hash("/x/")),
        sp(92),
        &[],
    );
    let callee = b.add(
        NodeKind::Field,
        Payload::Name(interner.intern("test")),
        sp(93),
        &[regex],
    );
    let subject = b.add(
        NodeKind::Var,
        Payload::Name(interner.intern("subject")),
        sp(94),
        &[],
    );
    let call = b.add(NodeKind::Call, Payload::None, sp(95), &[callee, subject]);
    let root = b.add(NodeKind::Func, Payload::None, sp(96), &[call]);
    (
        finish_il(b, root, Lang::JavaScript),
        interner,
        call,
        callee,
        regex,
    )
}

fn push_regex_literal_dependency(il: &mut Il, regex: NodeId) {
    il.push_evidence(evidence_with_dependencies(
        0,
        EvidenceAnchor::source_span(il.node(regex).span),
        EvidenceKind::Source(SourceFactKind::Literal(SourceLiteralKind::Regex)),
        EvidenceStatus::Asserted,
        vec![],
    ));
}

#[test]
fn admitted_regex_test_resolver_requires_regex_builtin_pack_provenance() {
    let contract =
        library_regex_test_contract(Lang::JavaScript, "test", 1).expect("regex test contract");

    let (mut il, interner, call, callee, regex) = js_regex_test_call_il();
    push_regex_literal_dependency(&mut il, regex);
    let record = js_like_builtin_regex_record(
        1,
        il.node(call).span,
        contract.id,
        contract.callee,
        EvidenceStatus::Asserted,
        &[0],
    );
    let occurrence = admitted_with_provenance(&mut il, record, |il| {
        admitted_regex_test_at_call(il, &interner, call)
    });
    assert_eq!(occurrence.contract.id, LibraryApiContractId::RegexTest);
    assert_eq!(occurrence.callee, callee);
    assert_eq!(occurrence.receiver, Some(regex));
    assert_eq!(occurrence.arg_count, 1);
}
