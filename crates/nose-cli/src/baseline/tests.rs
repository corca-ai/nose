use super::*;
use nose_detect::{FragmentKind, Loc};
use nose_il::UnitKind;

pub(crate) fn fragment_family(starts: &[u32]) -> RefactorFamily {
    RefactorFamily {
        value: 1.0,
        members: starts.len(),
        files: 1,
        modules: 1,
        languages: 1,
        mean_score: 1.0,
        mean_lines: 1,
        dup_lines: starts.len().saturating_sub(1) as u32,
        shared_lines: 1,
        params: 0,
        shared_weight: 1.0,
        locations: starts.iter().copied().map(fragment_loc).collect(),
        direct_edges: Default::default(),
        accepted_coverage: Vec::new(),
        cover: Default::default(),
        display_params: None,
        mean_sem: 1.0,
        scope: "prod",
        discount: 1.0,
        abstraction_witness: None,
        witness: None,
        varying_spots: Vec::new(),
        semantic_laws: Vec::new(),
        semantic_pack_near: Vec::new(),
        semantic_pack_external_exact: Vec::new(),
    }
}

fn fragment_loc(start_line: u32) -> Loc {
    Loc {
        source_region: None,
        analysis_digest: None,
        shared_source_region: None,
        convention_path: None,
        file: "src/main/java/example/DateUtils.java".to_owned(),
        start_line,
        end_line: start_line,
        lang: "java".to_owned(),
        kind: UnitKind::Block,
        origin: Default::default(),
        name: None,
        sem: 1,
        span_lines: 1,
        copied_body: None,
        span_tokens: 4,
        is_fragment: true,
        fragment_kind: Some(FragmentKind::ExprEffect),
        reason_code: Some(FragmentKind::ExprEffect.reason_code()),
        enclosing_unit: None,
        in_test_module: false,
        looks_generated: false,
        shared_subdag: None,
        semantic_pack_near: Vec::new(),
        semantic_pack_external_exact: Vec::new(),
    }
}

#[test]
fn family_key_distinguishes_same_file_fragment_families_by_span() {
    let first = fragment_family(&[866, 902, 937]);
    let second = fragment_family(&[867, 903, 938]);

    assert_ne!(
        family_id(&first),
        family_id(&second),
        "families with the same file/name members but different reported spans need unique ids"
    );
}

#[test]
fn baseline_member_kind_names_match_wire_serialization() {
    for kind in [
        UnitKind::Function,
        UnitKind::Method,
        UnitKind::Class,
        UnitKind::Block,
    ] {
        assert_eq!(
            unit_kind_name(kind),
            serde_json::to_value(kind).unwrap().as_str().unwrap()
        );
    }
    for kind in [
        FragmentKind::DirectReturn,
        FragmentKind::DirectThrow,
        FragmentKind::IndexAssignEffect,
        FragmentKind::SelfFieldAssign,
        FragmentKind::ExprEffect,
        FragmentKind::ConditionalGuard,
        FragmentKind::LoopEffect,
        FragmentKind::SelfFieldBody,
    ] {
        assert_eq!(
            fragment_kind_name(kind),
            serde_json::to_value(kind).unwrap().as_str().unwrap()
        );
    }
}

#[test]
fn borrowed_member_keys_match_owned_baseline_identity() {
    let family = fragment_family(&[937, 866, 902]);
    let loc = &family.locations[0];
    let owned = member_key_from_location(loc);

    assert_eq!(
        member_id(loc),
        format_key(member_key_hash(&owned)),
        "fast member ids must stay identical to the owned baseline key"
    );

    let mut members = member_keys(&family);
    members.sort_unstable();
    let mut h = crate::fnv::OFFSET_BASIS;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            h = crate::fnv::mix(h, b as u64);
        }
        h = crate::fnv::mix(h, 0xff);
    };
    for member in &members {
        BorrowedMemberKey::from_member_key(member).mix_into(&mut mix);
    }
    assert_eq!(
        family_key(&family),
        h,
        "fast family ids must preserve owned member ordering and hashing"
    );
}
