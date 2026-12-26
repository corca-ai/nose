use super::*;

pub(super) fn strict_exact_call_args_safe(
    il: &Il,
    interner: &Interner,
    facts: &StrictFacts,
    node: NodeId,
) -> bool {
    il.children(node)
        .iter()
        .skip(1)
        .all(|&arg| strict_exact_safe_tree(il, interner, facts, arg))
}

pub(super) fn strict_exact_callee_identity(
    il: &Il,
    interner: &Interner,
    facts: &StrictFacts,
    call: NodeId,
    callee: NodeId,
) -> bool {
    let target_status = call_target_evidence_status_at_call(il, interner, call);
    // A method that the class inherits hides a static import.
    let is_hidden = |name| facts::is_hidden_import(il, interner, name);
    if il.var_name(callee).is_some_and(is_hidden) {
        return outer_callee(il, facts, callee);
    }
    match il.kind(callee) {
        NodeKind::Var => match target_status {
            CallTargetEvidenceStatus::Rejected => false,
            CallTargetEvidenceStatus::Admitted(CallTargetEvidenceKind::ImportedFunction {
                ..
            })
            | CallTargetEvidenceStatus::Admitted(CallTargetEvidenceKind::ImportedMember {
                ..
            }) => true,
            CallTargetEvidenceStatus::Admitted(CallTargetEvidenceKind::DirectFunction {
                ..
            }) => {
                facts.direct_function_target_at_call(il, interner, call)
                    || outer_callee(il, facts, callee)
            }
            CallTargetEvidenceStatus::Admitted(
                CallTargetEvidenceKind::DirectMethod { .. }
                | CallTargetEvidenceKind::DynamicDispatch { .. },
            ) => outer_callee(il, facts, callee),
            CallTargetEvidenceStatus::Missing => {
                known_var(il, facts, callee)
                    || facts.direct_function_target_at_call(il, interner, call)
                    || outer_callee(il, facts, callee)
            }
        },
        NodeKind::Field => {
            let exact_receiver = il.children(callee).first().is_some_and(|&receiver| {
                strict_exact_callee_receiver_identity(il, facts, receiver)
                    || strict_exact_safe_tree(il, interner, facts, receiver)
            });
            if !matches!(il.node(callee).payload, Payload::Name(_)) {
                return false;
            }
            match target_status {
                CallTargetEvidenceStatus::Rejected => false,
                CallTargetEvidenceStatus::Admitted(CallTargetEvidenceKind::ImportedMember {
                    ..
                }) => true,
                CallTargetEvidenceStatus::Admitted(CallTargetEvidenceKind::DirectMethod {
                    ..
                }) => exact_receiver && facts.direct_method_target_at_call(il, interner, call),
                CallTargetEvidenceStatus::Admitted(CallTargetEvidenceKind::DynamicDispatch {
                    ..
                }) => exact_receiver,
                CallTargetEvidenceStatus::Admitted(
                    CallTargetEvidenceKind::DirectFunction { .. }
                    | CallTargetEvidenceKind::ImportedFunction { .. },
                ) => false,
                CallTargetEvidenceStatus::Missing => exact_receiver,
            }
        }
        // `f(x)(y)` and `handlers[i](x)` call the value that the inner expression gives.
        NodeKind::Call | NodeKind::Index => {
            matches!(target_status, CallTargetEvidenceStatus::Missing)
                && strict_exact_safe_tree(il, interner, facts, callee)
        }
        _ => false,
    }
}

/// A local variable, or a name bound once to a value that is known.
fn known_var(il: &Il, facts: &StrictFacts, node: NodeId) -> bool {
    match il.node(node).payload {
        Payload::Cid(_) => true,
        Payload::Name(name) => facts.exact_value_name(name),
        _ => false,
    }
}

fn outer_callee(il: &Il, facts: &StrictFacts, node: NodeId) -> bool {
    matches!(il.node(node).payload, Payload::Name(name) if facts.outer.called(name))
}

fn strict_exact_callee_receiver_identity(il: &Il, facts: &StrictFacts, node: NodeId) -> bool {
    match il.kind(node) {
        NodeKind::Var => known_var(il, facts, node) || outer_callee(il, facts, node),
        NodeKind::Field => {
            matches!(il.node(node).payload, Payload::Name(_))
                && il.children(node).first().is_some_and(|&receiver| {
                    strict_exact_callee_receiver_identity(il, facts, receiver)
                })
        }
        _ => false,
    }
}
