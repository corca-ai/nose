use super::super::accepted_source::AcceptedSource;
use super::*;

/// Where the places `accepted` of the source `before` are said to be in the source `after`, in
/// which the places `now` are reported. Each letter is a line.
fn follow(name: &str, before: &str, accepted: &[Lines], after: &str, now: &[Lines]) -> Vec<Lines> {
    let source = AcceptedSource::new(name);
    let write = |lines: &str| source.write(lines.chars().map(String::from));
    write(before);
    let mut baseline = source.accept(&[accepted]);
    write(after);
    let mut sources = SourceDigests::default();
    follow_moved_source(&mut baseline, &[source.family(now)], &mut sources);
    let members = &baseline.entries[0].members;
    let lines = members.iter().map(|member| &member.key);
    lines
        .map(|key| (key.start_line.unwrap(), key.end_line.unwrap()))
        .collect()
}

#[test]
fn accepted_places_follow_their_source() {
    let accepted = [(1, 2), (4, 5)];
    for (after, now, expected, why) in [
        ("abxab", [(1, 2), (4, 5)], [(1, 2), (4, 5)], "nothing moved"),
        ("yabxab", [(2, 3), (5, 6)], [(2, 3), (5, 6)], "a line above"),
        (
            "abxyab",
            [(1, 2), (5, 6)],
            [(1, 2), (5, 6)],
            "a line between",
        ),
        (
            "yyyabxab",
            [(4, 5), (7, 8)],
            [(7, 8), (4, 5)],
            "onto the other's lines",
        ),
        (
            "ybbxab",
            [(5, 6), (5, 6)],
            [(5, 6), (4, 5)],
            "one copy edited",
        ),
    ] {
        let mut found = follow("follow", "abxab", &accepted, after, &now);
        found.sort_unstable();
        let mut expected = expected.to_vec();
        expected.sort_unstable();
        assert_eq!(found, expected, "{why}");
    }
}

#[test]
fn one_place_does_not_stand_for_two_copies() {
    let found = follow("one", "abx", &[(1, 2)], "yabxab", &[(2, 3), (5, 6)]);
    assert_eq!(found, [(2, 3)]);
}

#[test]
fn a_copy_that_is_now_reported_in_part_moves_with_its_neighbours() {
    let found = follow(
        "part",
        "abcxde",
        &[(1, 3), (5, 6)],
        "yabcxde",
        &[(3, 4), (6, 7)],
    );
    assert_eq!(found, [(2, 4), (6, 7)]);
}
