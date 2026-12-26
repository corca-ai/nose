//! The indexed binding lookup must agree with the linear rule it replaced.
use super::*;
use crate::evidence::unique_binding_lhs_for_var_reference;

const NAMES: [&str; 3] = ["a", "b", "c"];
/// A module holding a function with a nested lambda, then a second function.
const SCOPES: [(NodeKind, u32, u32); 3] = [
    (NodeKind::Func, 100, 400),
    (NodeKind::Lambda, 200, 300),
    (NodeKind::Func, 500, 800),
];

/// The rule before indexing: scan every assignment and, for each target, every
/// evidence record.
fn linear_rule(il: &Il, interner: &Interner, node: NodeId) -> EvidenceResolution<NodeId> {
    let scope = il.nearest_scope(node);
    let reference = il.node(node);
    let mut found = None;
    for assign in (0..il.nodes.len() as u32).map(NodeId) {
        if il.kind(assign) != NodeKind::Assign {
            continue;
        }
        let assign_scope = il.nearest_scope(assign);
        let free_name = matches!(reference.payload, Payload::Name(_));
        if assign_scope != scope && !(free_name && assign_scope.is_none()) {
            continue;
        }
        if il.node(assign).span.end_byte > reference.span.start_byte {
            continue;
        }
        let Some(&lhs) = il.children(assign).first() else {
            continue;
        };
        if !var_references_same_binding(il, lhs, node)
            && !linear_name_match(il, interner, lhs, reference.payload)
        {
            continue;
        }
        match found {
            Some(existing) if existing != lhs => return EvidenceResolution::Ambiguous,
            _ => found = Some(lhs),
        }
    }
    found.map_or(EvidenceResolution::Missing, EvidenceResolution::Found)
}

fn linear_name_match(il: &Il, interner: &Interner, lhs: NodeId, reference: Payload) -> bool {
    let Payload::Name(name) = reference else {
        return false;
    };
    let hash = stable_symbol_hash(interner.resolve(name));
    node_name_hash(il, interner, lhs) == Some(hash)
        || il.evidence.iter().any(|record| {
            record.anchor == EvidenceAnchor::binding(il.node(lhs).span, hash)
                && matches!(record.kind, EvidenceKind::Domain(_))
                && record.status == EvidenceStatus::Asserted
                && record.dependencies.iter().all(|&id| {
                    il.evidence_record_by_id(id)
                        .is_some_and(|dep| dep.status == EvidenceStatus::Asserted)
                })
        })
}

/// Deterministic linear congruential generator; the fixture needs variety, not quality.
struct Rng(u32);

impl Rng {
    fn below(&mut self, bound: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) % bound
    }
}

fn bytes(start: u32, end: u32) -> Span {
    Span::new(FileId(0), start, end, 1, 1)
}

fn random_var(b: &mut IlBuilder, rng: &mut Rng, names: &[Symbol], span: Span) -> NodeId {
    // Cid 3 has no `cid_names` entry.
    let payload = match rng.below(2) {
        0 => Payload::Name(names[rng.below(3) as usize]),
        _ => Payload::Cid(rng.below(4)),
    };
    b.add(NodeKind::Var, payload, span, &[])
}

fn random_il(rng: &mut Rng, names: &[Symbol]) -> (Il, Vec<NodeId>, Vec<NodeId>) {
    let mut b = IlBuilder::new(FileId(0));
    let (mut targets, mut references, mut statements) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..6 {
        let start = rng.below(90) * 10;
        let statement = bytes(start, start + 8);
        // Import statements give several targets the span of the whole statement.
        let shared_span = rng.below(3) == 0;
        for slot in 0..if shared_span { 3 } else { 1 } {
            let span = if shared_span {
                statement
            } else {
                bytes(start, start + 1)
            };
            let target = match rng.below(4) {
                0 => b.add(NodeKind::Seq, Payload::Name(names[slot]), span, &[]),
                _ => random_var(&mut b, rng, names, span),
            };
            targets.push(target);
            statements.push(b.add(NodeKind::Assign, Payload::None, statement, &[target]));
        }
    }
    for _ in 0..12 {
        let start = rng.below(100) * 10;
        references.push(random_var(&mut b, rng, names, bytes(start, start + 1)));
    }
    for (kind, start, end) in SCOPES {
        statements.push(b.add(kind, Payload::None, bytes(start, end), &[]));
    }
    statements.extend(&references);
    let root = b.add(NodeKind::Module, Payload::None, bytes(0, 1000), &statements);
    let meta = FileMeta {
        path: "t".into(),
        lang: Lang::TypeScript,
    };
    let il = b.finish(root, meta, Vec::new(), names.to_vec());
    (il, targets, references)
}

fn push_random_binding_evidence(il: &mut Il, rng: &mut Rng, targets: &[NodeId]) {
    let target = targets[rng.below(targets.len() as u32) as usize];
    let hash = stable_symbol_hash(NAMES[rng.below(3) as usize]);
    let status = match rng.below(4) {
        0 => EvidenceStatus::Ambiguous,
        _ => EvidenceStatus::Asserted,
    };
    let id = il.evidence.len() as u32;
    // The dependency may be asserted, ambiguous, or missing.
    let dependencies = match rng.below(3) {
        0 => vec![EvidenceId(rng.below(id + 2))],
        _ => Vec::new(),
    };
    let dependencies = dependencies.into_iter().filter(|dep| dep.0 != id).collect();
    il.push_evidence(evidence_with_dependencies(
        id,
        EvidenceAnchor::binding(il.node(target).span, hash),
        EvidenceKind::Domain(DomainEvidence::Array),
        status,
        dependencies,
    ));
}

#[test]
fn indexed_binding_lookup_matches_the_linear_rule() {
    let interner = Interner::new();
    let names = NAMES.map(|name| interner.intern(name));
    let mut rng = Rng(7);
    let (mut missing, mut found, mut ambiguous, mut changed_by_push) = (0, 0, 0, 0);
    for case in 0..400 {
        let (mut il, targets, references) = random_il(&mut rng, &names);
        let mut previous = Vec::new();
        // Later rounds push evidence after the lookup indexes were built.
        for round in 0..4 {
            let mut resolutions = Vec::new();
            for &reference in &references {
                let actual = unique_binding_lhs_for_var_reference(&il, &interner, reference);
                assert_eq!(
                    actual,
                    linear_rule(&il, &interner, reference),
                    "case {case}, round {round}, {:?}",
                    il.node(reference)
                );
                match actual {
                    EvidenceResolution::Missing => missing += 1,
                    EvidenceResolution::Found(_) => found += 1,
                    EvidenceResolution::Ambiguous => ambiguous += 1,
                }
                resolutions.push(actual);
            }
            if round > 0 && resolutions != previous {
                changed_by_push += 1;
            }
            previous = resolutions;
            push_random_binding_evidence(&mut il, &mut rng, &targets);
        }
    }
    // Guard against a fixture that never reaches the interesting outcomes.
    assert!(missing > 100 && found > 100 && ambiguous > 100 && changed_by_push > 20);
}
