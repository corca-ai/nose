use super::super::{family_id, tests::fragment_family};
use super::*;
use nose_il::SourceDocument;

/// Families of one-line places, given as (line, source).
fn families(places: &[&[(u32, &str)]]) -> Vec<RefactorFamily> {
    let mut families: Vec<_> = places
        .iter()
        .map(|places| {
            let lines: Vec<u32> = places.iter().map(|place| place.0).collect();
            let mut family = fragment_family(&lines);
            for (loc, (_, text)) in family.locations.iter_mut().zip(*places) {
                loc.source_region = SourceDocument::new(text.as_bytes().to_vec()).line_region(1, 1);
                assert!(loc.source_region.is_some());
            }
            family
        })
        .collect();
    number_occurrences(&mut families);
    families
}

fn ids(places: &[&[(u32, &str)]]) -> Vec<String> {
    families(places).iter().map(family_id).collect()
}

#[test]
fn an_id_stays_when_its_places_move() {
    let before = ids(&[&[(10, "a"), (20, "a")], &[(30, "b"), (40, "c")]]);
    let after = ids(&[&[(11, "a"), (25, "a")], &[(35, "b"), (45, "c")]]);
    assert_eq!(before, after);
}

#[test]
fn a_line_number_in_a_name_is_not_part_of_the_id() {
    let named = |line: u32| {
        let mut families = families(&[&[(line, "a"), (line + 9, "a")]]);
        for loc in &mut families[0].locations {
            loc.name = Some(format!("setup:{}", loc.start_line - 1));
        }
        number_occurrences(&mut families);
        family_id(&families[0])
    };
    assert_eq!(named(10), named(13));
}

#[test]
fn an_id_changes_with_the_source_and_with_a_further_copy() {
    let before = ids(&[&[(10, "a"), (20, "a")]]);
    assert_ne!(before, ids(&[&[(10, "a"), (20, "b")]]));
    assert_ne!(before, ids(&[&[(10, "a"), (20, "a"), (30, "a")]]));
}

#[test]
fn equal_places_of_a_file_have_different_ids() {
    let families = families(&[&[(10, "a"), (20, "b")], &[(30, "a"), (40, "b")]]);
    assert_ne!(family_id(&families[0]), family_id(&families[1]));
    let members = families.iter().flat_map(|family| &family.locations);
    let members: std::collections::HashSet<_> = members.map(member_id).collect();
    assert_eq!(members.len(), 4);
}

#[test]
fn an_id_of_an_older_version_is_computed_as_before() {
    // From nose 0.22.1.
    let family = fragment_family(&[866, 902, 937]);
    assert_eq!(format_key(legacy_family_key(&family)), "2cc39f7bf4c3f2af");
}
