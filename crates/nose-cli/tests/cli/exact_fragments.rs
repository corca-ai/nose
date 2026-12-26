use super::*;

/// The size gates that let only exact fragments through.
const ONLY_FRAGMENTS: [&str; 4] = ["--min-lines", "100", "--min-size", "100"];

/// A file of a group, with its lines if the group says which.
type Place<'a> = (&'a str, Option<(u64, u64)>);

fn is_at(location: &serde_json::Value, (file, lines): Place<'_>) -> bool {
    location["file"].as_str().unwrap().ends_with(file)
        && lines.is_none_or(|(start, end)| {
            location["start_line"] == start && location["end_line"] == end
        })
}

/// `=== title | rule | ..`, claims, and then `--- file` with its source for each file:
///
/// - `same a b [2-9 | long] without c`: one family of blocks holds `a` and `b`, at these lines or
///   with a block of more than two lines, and has nothing of `c`;
/// - `apart a [2-9] b [2-9]`: no family holds both, `apart a function b function`: no functions;
/// - `unguarded a`: no conditional guard of `a` is reported.
struct Group<'a> {
    title: &'a str,
    rules: Vec<&'a str>,
    claims: Vec<Vec<&'a str>>,
    files: Vec<(&'a str, &'a str)>,
}

fn groups(text: &str) -> Vec<Group<'_>> {
    let groups = text.strip_prefix("=== ").unwrap().split("\n=== ");
    let groups = groups.map(|group| {
        let mut parts = group.split("\n--- ");
        let mut head = parts.next().unwrap().lines();
        let mut title = head.next().unwrap().split(" | ");
        Group {
            title: title.next().unwrap(),
            rules: title.collect(),
            claims: head.map(|line| line.split(' ').collect()).collect(),
            files: parts.map(|part| part.split_once('\n').unwrap()).collect(),
        }
    });
    groups.collect()
}

fn lines(range: &str) -> Option<(u64, u64)> {
    let (start, end) = range.split_once('-')?;
    Some((start.parse().ok()?, end.parse().ok()?))
}

fn holds(group: &Group<'_>, claim: &[&str], families: &[serde_json::Value]) -> bool {
    let has = |family: &serde_json::Value, place| {
        json_locations(family)
            .iter()
            .any(|location| is_at(location, place))
    };
    let length = |location: &serde_json::Value| {
        let line = |key: &str| location[key].as_u64().unwrap();
        line("end_line") - line("start_line") + 1
    };
    match *claim {
        ["same", a, b, ref range @ .., "without", c] => {
            let range = range.first().copied().unwrap_or("");
            let same = |family: &&serde_json::Value| {
                let locations = json_locations(family);
                has(family, (a, lines(range)))
                    && has(family, (b, lines(range)))
                    && !has(family, (c, None))
                    && locations.iter().all(|location| location["kind"] == "Block")
                    && (range != "long" || locations.iter().any(|location| length(location) > 2))
                    && (!group.rules.contains(&"guards") || locations.iter().all(is_guard))
            };
            let most = group.rules.iter().find_map(|rule| {
                let rule = rule.strip_prefix("at most ")?;
                rule.strip_suffix(" lines")?.parse().ok()
            });
            families.iter().find(same).is_some_and(|family| {
                let mut both = json_locations(family)
                    .iter()
                    .filter(|location| is_at(location, (a, None)) || is_at(location, (b, None)));
                both.all(|location| most.is_none_or(|most| length(location) <= most))
            })
        }
        ["apart", a, "function", b, "function"] => !families.iter().any(|family| {
            let is_function = |file| {
                json_locations(family)
                    .iter()
                    .any(|location| is_at(location, (file, None)) && location["kind"] == "Function")
            };
            is_function(a) && is_function(b)
        }),
        ["apart", a, b] => !families
            .iter()
            .any(|family| has(family, (a, None)) && has(family, (b, None))),
        ["apart", a, at_a, b, at_b] => !families
            .iter()
            .any(|family| has(family, (a, lines(at_a))) && has(family, (b, lines(at_b)))),
        ["unguarded", a] => !families.iter().any(|family| {
            let mut locations = json_locations(family).iter();
            locations.any(|location| is_at(location, (a, None)) && is_guard(location))
        }),
        _ => panic!("unknown claim {claim:?}"),
    }
}

fn is_guard(location: &serde_json::Value) -> bool {
    location["fragment_kind"] == "conditional-guard"
}

fn json_locations(family: &serde_json::Value) -> &[serde_json::Value] {
    family["locations"].as_array().unwrap()
}

/// One query for the groups that share their size gates; the files of all groups have own names.
fn check(name: &str, text: &str) {
    let (whole, fragments): (Vec<_>, Vec<_>) = groups(text)
        .into_iter()
        .partition(|group| group.rules.contains(&"whole functions too"));
    let mut wrong = Vec::new();
    for (groups, gates) in [(whole, &[][..]), (fragments, &ONLY_FRAGMENTS[..])] {
        if groups.is_empty() {
            continue;
        }
        let dir = make_temp_dir(&format!("nose_exact_fragments_{name}"));
        for group in &groups {
            write_files(&dir, &group.files);
        }
        let query = ["query", dir.to_str().unwrap(), "--mode", "semantic"];
        let out = run(&[&query[..], gates, &["--format", "json", "top=0"]].concat());
        let report = query_json(&out);
        for group in &groups {
            let claims = group.claims.iter();
            let broken = claims.filter(|claim| !holds(group, claim, query_families(&report)));
            wrong.extend(broken.map(|claim| format!("{}: {}", group.title, claim.join(" "))));
        }
        let _ = fs::remove_dir_all(dir);
    }
    assert!(wrong.is_empty(), "{name}: {wrong:#?}");
}

macro_rules! fragments {
    ($($test:ident,)*) => {$(
        #[test]
        fn $test() {
            let text = include_str!(concat!("../fixtures/exact_fragments/", stringify!($test), ".txt"));
            check(stringify!($test), text);
        }
    )*};
}

fragments! {
    conditional_effects,
    foreach_append,
    foreach_index,
    index_and_throw,
    java_this_field,
    ordered_append,
    ordered_conditional_branches,
    ordered_effect_branches,
    ordered_loop_conditional_branches,
    return_fragments,
}

#[test]
fn feature_extraction_keeps_dense_small_functions_and_exact_fragments_but_not_small_control_blocks()
{
    let dir = std::env::temp_dir().join(format!("nose_dense_gate_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("a.py"),
        "def dense(xs):\n    return sum(x for x in xs if x > 0)\n\n\
def blocky(xs):\n    total = 0\n    if xs:\n        total = total + xs[0]\n    return total\n",
    )
    .unwrap();

    let out = run(&[
        "features",
        dir.to_str().unwrap(),
        "--min-lines",
        "20",
        "--min-tokens",
        "60",
    ]);
    let json: serde_json::Value = serde_json::from_str(&out).expect("features JSON");
    let units = json["units"].as_array().expect("features units array");
    assert!(
        units
            .iter()
            .any(|unit| unit["kind"] == "Function" && unit["name"] == "dense"),
        "behaviorally dense functions keep the semantic size-gate escape: {out}"
    );
    let block_units: Vec<&serde_json::Value> = units
        .iter()
        .filter(|unit| unit["kind"] == "Block")
        .collect();
    assert!(
        block_units
            .iter()
            .all(|unit| unit["start_line"] == 2 && unit["end_line"] == 2),
        "small control-flow blocks should stay behind the syntactic gate; exact return fragments may pass: {out}"
    );
    let _ = fs::remove_dir_all(&dir);
}
