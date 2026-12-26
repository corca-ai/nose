use super::*;
use crate::report::edges::Evidence;
use crate::{report::edges::SiteEdgeBuilder, AcceptedEdge, LineSpan, LocInit, SiteEdges};
use nose_il::{UnitDomain, UnitEvidenceFlag};
use std::sync::Arc;

fn loc(file: &str) -> Loc {
    let mut loc = Loc::new(LocInit {
        file: file.into(),
        source_span: LineSpan::new(3, 9),
        lang: "python".into(),
        kind: UnitKind::Method,
        // Later fields only: a conditionally skipped field would shift the row.
        origin: UnitOrigin {
            evidence_flags: UnitEvidenceFlags::empty().with(UnitEvidenceFlag::HasRuntimeBody),
            ..UnitOrigin::unknown()
        },
        name: Some("total".into()),
        sem: 17,
        span_tokens: 42,
    });
    let digest = |seed| ContentDigest::from_bytes([seed; 32]);
    let region = |seed| SourceRegion {
        source_digest: digest(seed),
        start_byte: 5,
        end_byte: 95,
        content_digest: digest(seed + 1),
    };
    loc.source_region = Some(region(200));
    loc.analysis_digest = Some(digest(9));
    loc.shared_source_region = Some(region(100));
    loc.is_fragment = true;
    loc.fragment_kind = Some(FragmentKind::LoopEffect);
    loc.reason_code = Some("loop-effect");
    loc.enclosing_unit = Some(EnclosingUnit {
        file: file.into(),
        start_line: 1,
        end_line: 20,
        kind: UnitKind::Class,
        name: None,
        unit_key: "key".into(),
    });
    loc.in_test_module = true;
    loc.looks_generated = true;
    loc.shared_subdag = Some((4, 5));
    loc
}

fn edges() -> Vec<AcceptedEdges> {
    let evidence = |score, witness_kind| Evidence {
        score,
        witness_kind,
    };
    let mut mixed = SiteEdgeBuilder::new(130);
    for right in 1..130 {
        mixed.insert(0, right, evidence(0.7, "shared-sub-dag"));
    }
    mixed.insert(0, 70, evidence(-0.0, "structural-similarity"));
    mixed.insert(3, 129, evidence(1.0, "exact-value-graph"));
    let mut appended = AcceptedEdges::from_packed(SiteEdges::complete(5, 0.875));
    appended.push(AcceptedEdge {
        left: 0,
        right: 9,
        score: 0.1 + 0.2,
        witness_kind: "shared-sub-dag",
    });
    vec![
        AcceptedEdges::default(),
        AcceptedEdges::from_packed(mixed.into_edges()),
        appended,
    ]
}

fn family(edges: AcceptedEdges) -> RefactorFamily {
    let hole = AbstractionHole {
        index: 1,
        template_index: 2,
        kind: "literal",
        role: "argument",
        left: "int",
        right: "str",
        observed: vec!["int", "str"],
        left_line: 4,
        right_line: 5,
    };
    RefactorFamily {
        value: 0.1 + 0.2,
        members: 2,
        files: 3,
        modules: 4,
        languages: 5,
        mean_score: 1.0 / 3.0,
        mean_lines: 6,
        dup_lines: 7,
        shared_lines: 8,
        params: 9,
        shared_weight: 10.5,
        locations: vec![loc("a.py"), loc("b.py")],
        direct_edges: edges.clone(),
        accepted_coverage: vec![AcceptedCoverage {
            sites: vec![loc("c.py")],
            edges,
        }],
        display_params: Some(11),
        mean_sem: 12.5,
        scope: "mixed",
        discount: 0.25,
        abstraction_witness: Some(AbstractionWitness {
            claim: "claim",
            basis: "basis",
            members_checked: 2,
            reason_code: "reason",
            template_format: "format",
            template: vec!["x".into()],
            holes: vec![hole],
            caveats: vec!["caveat"],
        }),
        semantic_laws: vec![ValueLawProvenance {
            pack_id: "pack".into(),
            pack_hash: "hash".into(),
            law_id: "law".into(),
            channel: "exact".into(),
            proof_status: "proved".into(),
            proof_obligation_id: "id".into(),
        }],
        semantic_pack_near: Vec::new(),
        semantic_pack_external_exact: Vec::new(),
        witness: Some(EquivalenceWitness {
            evidence: WitnessEvidence::StructuralSimilarity {
                mean_value_jaccard: 0.3,
                mean_shape_jaccard: 0.6,
            },
            graded: None,
            graded_pair: None,
        }),
        varying_spots: vec![VaryingSpot {
            param: 1,
            a_lines: None,
            b_lines: Some((2, 3)),
            a_text: String::new(),
            b_text: "b".into(),
        }],
    }
}

#[test]
fn ranked_results_round_trip_every_internal_field_and_edge() {
    let mut origin = loc("d.py");
    origin.origin.domains = UnitDomains::of(UnitDomain::Style);
    let mut families = edges().into_iter().map(family).collect::<Vec<_>>();
    families[0].locations.push(origin);
    // One obligation repeats the family's own sites; the others name different ones.
    let own_sites = families[1].locations.clone();
    families[1].accepted_coverage[0].sites = own_sites;
    let bytes = encode_ranked(&"context", &families, &[]).unwrap();
    let (context, restored, _) = decode_ranked::<String>(&bytes).unwrap();
    assert_eq!(context, "context");
    // The mirrors name every field, so equal re-encodings are equal values.
    assert_eq!(encode_ranked(&context, &restored, &[]).unwrap(), bytes);
    for (actual, expected) in restored.iter().zip(&families) {
        assert_eq!(actual.direct_edges, expected.direct_edges);
        assert_eq!(actual.value.to_bits(), expected.value.to_bits());
        assert_eq!(
            rmp_serde::to_vec_named(actual).unwrap(),
            rmp_serde::to_vec_named(expected).unwrap()
        );
        let (actual, expected) = (&actual.accepted_coverage, &expected.accepted_coverage);
        assert_eq!(actual.len(), expected.len());
        assert!(actual[0].sites == expected[0].sites);
        assert_eq!(actual[0].edges, expected[0].edges);
        assert!(!actual[0].edges.expanded_certificate());
    }
    assert!(decode_ranked::<String>(&bytes[..bytes.len() - 1]).is_none());
}

#[test]
fn unexpanded_relations_store_a_certificate_that_reports_its_own_expansion() {
    let deferred = AcceptedEdges::deferred(true, Some(4), || -> Arc<SiteEdges> {
        panic!("storing a relation must not expand it")
    });
    let bytes = encode_ranked(&0, &[family(deferred)], &[]).unwrap();
    let (_, restored, _) = decode_ranked::<i32>(&bytes).unwrap();
    let edges = &restored[0].direct_edges;
    assert!(!edges.is_empty());
    assert_eq!(edges.known_incident_sites(), Some(0..4));
    assert!(!edges.expanded_certificate());
    let _ = edges.iter().next();
    assert!(edges.expanded_certificate());
}

#[test]
fn presentation_only_witness_data_is_never_stored() {
    let mut family = family(AcceptedEdges::default());
    family.witness.as_mut().unwrap().graded_pair = Some((0, 1));
    assert!(encode_ranked(&0, &[family], &[]).is_none());
}
