use super::*;

pub(crate) fn library_api_contract_evidence(
    id: u32,
    call_span: Span,
    contract_id: LibraryApiContractId,
    callee: LibraryApiCalleeContract,
    arity: u16,
    dependencies: Vec<EvidenceId>,
) -> EvidenceRecord {
    nose_semantics::test_support::builtin_library_api_test_evidence_with_dependencies(
        id,
        call_span,
        nose_semantics::test_support::LibraryApiTestContract {
            id: contract_id,
            callee,
            arity,
        },
        EvidenceStatus::Asserted,
        dependencies,
    )
}

fn library_api_contract_evidence_with_pack(
    id: u32,
    call_span: Span,
    contract_id: LibraryApiContractId,
    callee: LibraryApiCalleeContract,
    arity: u16,
    dependencies: Vec<EvidenceId>,
    provenance: (&str, &str),
) -> EvidenceRecord {
    nose_semantics::test_support::library_api_test_evidence_with_dependencies(
        id,
        call_span,
        nose_semantics::test_support::LibraryApiTestContract {
            id: contract_id,
            callee,
            arity,
        },
        EvidenceStatus::Asserted,
        dependencies,
        provenance,
    )
}

/// Asserted evidence of a call under the pack and producer that own its contract.
macro_rules! library_api_evidence {
    ($($name:ident: $contract:ty, $pack:ident, $producer:ident;)*) => {$(
        pub(crate) fn $name(
            id: u32,
            call_span: Span,
            contract: $contract,
            arity: u16,
            dependencies: Vec<EvidenceId>,
        ) -> EvidenceRecord {
            let (contract_id, callee) = (contract.id, contract.callee);
            let provenance = ($pack, $producer);
            library_api_contract_evidence_with_pack(
                id, call_span, contract_id, callee, arity, dependencies, provenance,
            )
        }
    )*};
    ($($name:ident, $pack:ident, $producer:ident;)*) => {$(
        pub(crate) fn $name(
            id: u32,
            call_span: Span,
            contract_id: LibraryApiContractId,
            callee: LibraryApiCalleeContract,
            arity: u16,
            dependencies: Vec<EvidenceId>,
        ) -> EvidenceRecord {
            let provenance = ($pack, $producer);
            library_api_contract_evidence_with_pack(
                id, call_span, contract_id, callee, arity, dependencies, provenance,
            )
        }
    )*};
}

library_api_evidence! {
    js_like_builtin_collection_constructor_evidence, JS_LIKE_BUILTIN_COLLECTION_CONSTRUCTOR_PACK_ID, JS_LIKE_BUILTIN_COLLECTION_CONSTRUCTOR_PRODUCER_ID;
    js_like_builtin_static_index_membership_evidence, JS_LIKE_BUILTIN_STATIC_INDEX_MEMBERSHIP_PACK_ID, JS_LIKE_BUILTIN_STATIC_INDEX_MEMBERSHIP_PRODUCER_ID;
    js_like_builtin_array_evidence, JS_LIKE_BUILTIN_ARRAY_PACK_ID, JS_LIKE_BUILTIN_ARRAY_PRODUCER_ID;
    rust_stdlib_integer_method_evidence, RUST_STDLIB_INTEGER_METHOD_PACK_ID, RUST_STDLIB_INTEGER_METHOD_PRODUCER_ID;
    rust_sequence_hof_adapter_evidence, SEQUENCE_HOF_ADAPTER_PROTOCOL_PACK_ID, SEQUENCE_HOF_ADAPTER_PROTOCOL_PRODUCER_ID;
    java_stdlib_math_evidence, JAVA_STDLIB_MATH_PACK_ID, JAVA_STDLIB_MATH_PRODUCER_ID;
    map_get_protocol_evidence, MAP_GET_PROTOCOL_PACK_ID, MAP_GET_PROTOCOL_PRODUCER_ID;
    map_key_view_protocol_evidence, MAP_KEY_VIEW_PROTOCOL_PACK_ID, MAP_KEY_VIEW_PROTOCOL_PRODUCER_ID;
    java_guava_immutable_collection_factory_evidence, JAVA_GUAVA_IMMUTABLE_COLLECTION_FACTORY_PACK_ID, JAVA_GUAVA_IMMUTABLE_COLLECTION_FACTORY_PRODUCER_ID;
}

library_api_evidence! {
    python_builtin_collection_factory_evidence: LibraryCollectionFactoryContract, PYTHON_BUILTIN_COLLECTION_FACTORY_PACK_ID, PYTHON_BUILTIN_COLLECTION_FACTORY_PRODUCER_ID;
    python_stdlib_collection_factory_evidence: LibraryCollectionFactoryContract, PYTHON_STDLIB_COLLECTION_FACTORY_PACK_ID, PYTHON_STDLIB_COLLECTION_FACTORY_PRODUCER_ID;
    python_iterator_builtin_protocol_evidence: LibraryFreeFunctionHofContract, PYTHON_ITERATOR_BUILTIN_PROTOCOL_PACK_ID, PYTHON_ITERATOR_BUILTIN_PROTOCOL_PRODUCER_ID;
    python_iterator_builtin_protocol_builtin_evidence: LibraryFreeFunctionBuiltinContract, PYTHON_ITERATOR_BUILTIN_PROTOCOL_PACK_ID, PYTHON_ITERATOR_BUILTIN_PROTOCOL_PRODUCER_ID;
    java_stdlib_map_factory_evidence: LibraryMapFactoryContract, JAVA_STDLIB_MAP_FACTORY_PACK_ID, JAVA_STDLIB_MAP_FACTORY_PRODUCER_ID;
    java_stdlib_collection_factory_evidence: LibraryCollectionFactoryContract, JAVA_STDLIB_COLLECTION_FACTORY_PACK_ID, JAVA_STDLIB_COLLECTION_FACTORY_PRODUCER_ID;
    swift_stdlib_collection_factory_evidence: LibraryCollectionFactoryContract, SWIFT_STDLIB_COLLECTION_FACTORY_PACK_ID, SWIFT_STDLIB_COLLECTION_FACTORY_PRODUCER_ID;
    swift_stdlib_map_factory_evidence: LibraryMapFactoryContract, SWIFT_STDLIB_COLLECTION_FACTORY_PACK_ID, SWIFT_STDLIB_COLLECTION_FACTORY_PRODUCER_ID;
    java_stdlib_collection_constructor_evidence: LibraryCollectionFactoryContract, JAVA_STDLIB_COLLECTION_CONSTRUCTOR_PACK_ID, JAVA_STDLIB_COLLECTION_CONSTRUCTOR_PRODUCER_ID;
}

mod library_api_push;
pub(crate) use library_api_push::*;

pub(crate) fn eval_proven_collection_op(
    il: &Il,
    interner: &Interner,
    call: NodeId,
) -> Option<ValOp> {
    let mut builder = Builder::new(il, interner);
    let raw = builder.eval(call, &FxHashMap::default());
    builder
        .proven_collection_value(raw)
        .map(|value| builder.nodes[value as usize].op.clone())
}

pub(crate) fn receiver_domain_contains_call_il() -> (Il, Interner, NodeId, Span) {
    let interner = Interner::new();
    let mut b = IlBuilder::new(FileId(0));
    let receiver_span = sp(30);
    let receiver = b.add(
        NodeKind::Var,
        Payload::Name(interner.intern("xs")),
        receiver_span,
        &[],
    );
    let callee = b.add(
        NodeKind::Field,
        Payload::Name(interner.intern("includes")),
        sp(31),
        &[receiver],
    );
    let item = b.add(
        NodeKind::Var,
        Payload::Name(interner.intern("item")),
        sp(32),
        &[],
    );
    let call = b.add(NodeKind::Call, Payload::None, sp(33), &[callee, item]);
    let root = b.add(NodeKind::Block, Payload::None, sp(29), &[call]);
    let il = finish_test_il(b, root, Lang::TypeScript);
    (il, interner, call, receiver_span)
}

pub(crate) fn eval_op(il: &Il, interner: &Interner, node: NodeId) -> ValOp {
    let mut builder = Builder::new(il, interner);
    let value = builder.eval(node, &FxHashMap::default());
    builder.nodes[value as usize].op.clone()
}
