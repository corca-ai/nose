use super::*;

fn rust_integer_method_call_il(method: &str, arg_count: usize) -> (Il, Interner, NodeId, NodeId) {
    let interner = Interner::new();
    let mut b = IlBuilder::new(FileId(0));
    let receiver = b.add(NodeKind::Var, Payload::Cid(0), sp(120), &[]);
    let callee = b.add(
        NodeKind::Field,
        Payload::Name(interner.intern(method)),
        sp(121),
        &[receiver],
    );
    let args = (0..arg_count)
        .map(|idx| {
            b.add(
                NodeKind::Lit,
                Payload::LitInt(idx as i64),
                sp(122 + idx as u32),
                &[],
            )
        })
        .collect::<Vec<_>>();
    let mut children = Vec::with_capacity(args.len() + 1);
    children.push(callee);
    children.extend(args);
    let call = b.add(NodeKind::Call, Payload::None, sp(130), &children);
    let root = b.add(NodeKind::Func, Payload::None, sp(131), &[call]);
    (finish_il(b, root, Lang::Rust), interner, call, receiver)
}

fn push_integer_receiver_dependency(il: &mut Il, receiver: NodeId) {
    il.push_evidence(evidence(
        0,
        EvidenceAnchor::node(il.node(receiver).span, il.kind(receiver)),
        EvidenceKind::Domain(DomainEvidence::Integer),
        EvidenceStatus::Asserted,
    ));
}

fn java_math_call_il(method: &str, arg_count: usize) -> (Il, Interner, NodeId, NodeId) {
    let interner = Interner::new();
    let mut b = IlBuilder::new(FileId(0));
    let math = b.add(
        NodeKind::Var,
        Payload::Name(interner.intern("Math")),
        sp(140),
        &[],
    );
    let callee = b.add(
        NodeKind::Field,
        Payload::Name(interner.intern(method)),
        sp(141),
        &[math],
    );
    let args = (0..arg_count)
        .map(|idx| {
            b.add(
                NodeKind::Var,
                Payload::Cid(idx as u32),
                sp(142 + idx as u32),
                &[],
            )
        })
        .collect::<Vec<_>>();
    let mut children = Vec::with_capacity(args.len() + 1);
    children.push(callee);
    children.extend(args);
    let call = b.add(NodeKind::Call, Payload::None, sp(143), &children);
    let root = b.add(NodeKind::Func, Payload::None, sp(144), &[call]);
    (finish_il(b, root, Lang::Java), interner, call, math)
}

fn push_java_math_receiver_dependency(il: &mut Il, math: NodeId) {
    il.push_evidence(language_core_symbol_record(
        0,
        EvidenceAnchor::node(il.node(math).span, NodeKind::Var),
        SymbolEvidenceKind::UnshadowedGlobal {
            name_hash: stable_symbol_hash("Math"),
        },
        EvidenceStatus::Asserted,
        &[],
        Lang::Java,
    ));
}

fn push_java_math_arg_dependencies(il: &mut Il, call: NodeId, first_id: u32) -> Vec<u32> {
    let args = il.children(call)[1..].to_vec();
    args.into_iter()
        .enumerate()
        .map(|(idx, arg)| {
            let id = first_id + idx as u32;
            il.push_evidence(evidence(
                id,
                EvidenceAnchor::node(il.node(arg).span, il.kind(arg)),
                EvidenceKind::Domain(DomainEvidence::Integer),
                EvidenceStatus::Asserted,
            ));
            id
        })
        .collect()
}

fn push_java_math_dependencies(il: &mut Il, call: NodeId, math: NodeId) -> Vec<u32> {
    push_java_math_receiver_dependency(il, math);
    let mut dependencies = vec![0];
    dependencies.extend(push_java_math_arg_dependencies(il, call, 1));
    dependencies
}

#[test]
fn admitted_rust_scalar_integer_method_requires_integer_method_builtin_pack_provenance() {
    let contract =
        library_scalar_integer_method_contract(Lang::Rust, "clamp", 2).expect("clamp contract");

    let (mut il, interner, call, receiver) = rust_integer_method_call_il("clamp", 2);
    push_integer_receiver_dependency(&mut il, receiver);
    let record = rust_stdlib_integer_method_record(
        1,
        il.node(call).span,
        contract.id,
        contract.callee,
        2,
        EvidenceStatus::Asserted,
        &[0],
    );
    let occurrence = admitted_with_provenance(&mut il, record, |il| {
        admitted_scalar_integer_method_at_call(il, &interner, call)
    });
    assert_eq!(
        occurrence.contract.id,
        LibraryApiContractId::ScalarIntegerMethod(ScalarIntegerMethod::Clamp)
    );
    assert_eq!(occurrence.receiver, Some(receiver));
    assert_eq!(occurrence.arg_count, 2);
}

fn assert_admitted_java_math_method(method: &str, arg_count: usize, semantic: ScalarIntegerMethod) {
    let (mut il, interner, call, math) = java_math_call_il(method, arg_count);
    let dependencies = push_java_math_dependencies(&mut il, call, math);
    let contract = library_scalar_integer_method_contract(Lang::Java, method, arg_count)
        .expect("Java Math scalar integer contract");
    let record = java_stdlib_math_record(
        10,
        il.node(call).span,
        contract.id,
        contract.callee,
        arg_count as u16,
        EvidenceStatus::Asserted,
        &dependencies,
    );
    let occurrence = admitted_with_provenance(&mut il, record, |il| {
        admitted_scalar_integer_method_at_call(il, &interner, call)
    });
    assert_eq!(
        occurrence.contract.id,
        LibraryApiContractId::ScalarIntegerMethod(semantic)
    );
    assert_eq!(occurrence.receiver, Some(math));
    assert_eq!(occurrence.arg_count, arg_count);
}

#[test]
fn admitted_java_scalar_integer_method_requires_math_builtin_pack_provenance() {
    let contract = library_scalar_integer_method_contract(Lang::Java, "abs", 1)
        .expect("Java Math.abs contract");
    let (mut missing_arg_domain, interner, call, math) = java_math_call_il("abs", 1);
    push_java_math_receiver_dependency(&mut missing_arg_domain, math);
    missing_arg_domain.push_evidence(java_stdlib_math_record(
        1,
        missing_arg_domain.node(call).span,
        contract.id,
        contract.callee,
        1,
        EvidenceStatus::Asserted,
        &[0],
    ));
    assert!(
        admitted_scalar_integer_method_at_call(&missing_arg_domain, &interner, call).is_none(),
        "Java Math evidence without integer-domain argument proof is rejected"
    );

    assert_admitted_java_math_method("abs", 1, ScalarIntegerMethod::Abs);
    assert_admitted_java_math_method("min", 2, ScalarIntegerMethod::Min);
    assert_admitted_java_math_method("max", 2, ScalarIntegerMethod::Max);
}

#[test]
fn java_math_receiver_dependency_rejects_conflicting_symbol_identity() {
    let (mut il, interner, call, math) = java_math_call_il("abs", 1);
    push_java_math_receiver_dependency(&mut il, math);
    let arg_dependencies = push_java_math_arg_dependencies(&mut il, call, 1);
    let contract = library_scalar_integer_method_contract(Lang::Java, "abs", 1)
        .expect("Java Math.abs contract");
    assert_eq!(
        library_api_receiver_dependencies_for_call(&il, &interner, call, contract.callee),
        Some(
            std::iter::once(EvidenceId(0))
                .chain(arg_dependencies.iter().copied().map(EvidenceId))
                .collect()
        )
    );

    il.push_evidence(language_core_symbol_record(
        9,
        EvidenceAnchor::node(il.node(math).span, NodeKind::Var),
        SymbolEvidenceKind::UnshadowedGlobal {
            name_hash: stable_symbol_hash("NotMath"),
        },
        EvidenceStatus::Asserted,
        &[],
        Lang::Java,
    ));
    assert!(
        library_api_receiver_dependencies_for_call(&il, &interner, call, contract.callee).is_none(),
        "conflicting same-anchor language-core symbol evidence must close receiver dependency generation"
    );
}

#[test]
fn forged_java_scalar_integer_method_evidence_does_not_open_unsupported_arity() {
    let contract = library_scalar_integer_method_contract(Lang::Java, "abs", 1)
        .expect("Java Math.abs contract");
    let (mut unsupported_arity, interner, call, math) = java_math_call_il("abs", 2);
    let dependencies = push_java_math_dependencies(&mut unsupported_arity, call, math);
    unsupported_arity.push_evidence(java_stdlib_math_record(
        10,
        unsupported_arity.node(call).span,
        contract.id,
        contract.callee,
        1,
        EvidenceStatus::Asserted,
        &dependencies,
    ));
    assert!(
        admitted_scalar_integer_method_at_call(&unsupported_arity, &interner, call).is_none(),
        "forged Java Math evidence cannot open unsupported source arity"
    );
}
