use super::*;

fn js_array_from_call_il() -> (Il, Interner, NodeId, NodeId, NodeId) {
    let interner = Interner::new();
    let mut b = IlBuilder::new(FileId(0));
    let array = b.add(
        NodeKind::Var,
        Payload::Name(interner.intern("Array")),
        sp(87),
        &[],
    );
    let callee = b.add(
        NodeKind::Field,
        Payload::Name(interner.intern("from")),
        sp(88),
        &[array],
    );
    let value = b.add(NodeKind::Var, Payload::Cid(0), sp(89), &[]);
    let call = b.add(NodeKind::Call, Payload::None, sp(90), &[callee, value]);
    let root = b.add(NodeKind::Func, Payload::None, sp(91), &[call]);
    (
        finish_il(b, root, Lang::JavaScript),
        interner,
        call,
        callee,
        array,
    )
}

fn push_array_from_dependencies(il: &mut Il, callee: NodeId, array: NodeId) {
    il.push_evidence(language_core_symbol_record(
        0,
        EvidenceAnchor::source_span(il.node(callee).span),
        SymbolEvidenceKind::UnshadowedGlobal {
            name_hash: stable_symbol_hash("Array"),
        },
        EvidenceStatus::Asserted,
        &[],
        Lang::JavaScript,
    ));
    il.push_evidence(evidence_with_dependencies(
        1,
        EvidenceAnchor::node(il.node(callee).span, NodeKind::Field),
        EvidenceKind::Symbol(SymbolEvidenceKind::QualifiedGlobal {
            path_hash: stable_symbol_hash("Array.from"),
        }),
        EvidenceStatus::Asserted,
        vec![EvidenceId(0)],
    ));
    il.push_evidence(language_core_symbol_record(
        2,
        EvidenceAnchor::node(il.node(array).span, NodeKind::Var),
        SymbolEvidenceKind::UnshadowedGlobal {
            name_hash: stable_symbol_hash("Array"),
        },
        EvidenceStatus::Asserted,
        &[],
        Lang::JavaScript,
    ));
}

#[test]
fn admitted_array_from_resolver_requires_array_builtin_pack_provenance() {
    let contract = library_map_key_view_wrapper_contract(Lang::JavaScript, "Array", "from", 1)
        .expect("Array.from contract");

    let (mut il, interner, call, callee, array) = js_array_from_call_il();
    push_array_from_dependencies(&mut il, callee, array);
    let record = js_like_builtin_array_record(
        3,
        il.node(call).span,
        contract.id,
        contract.callee,
        EvidenceStatus::Asserted,
        &[1, 2],
    );
    let resolved = admitted_with_provenance(&mut il, record, |il| {
        admitted_map_key_view_wrapper_at_call(il, &interner, call)
    });
    assert_eq!(
        resolved.contract.id,
        LibraryApiContractId::MapKeyViewWrapper
    );
    assert_eq!(resolved.receiver, Some(array));
}
