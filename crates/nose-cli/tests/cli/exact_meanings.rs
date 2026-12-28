//! Exact claims about pairs of functions that look alike, `aa` and `bb`, in two files or in one.
//! The names in them decide whether they do the same.
use super::*;

/// `=== same: why`, a file with `aa`, `---`, a file with `bb`. Without `---` one file has both.
struct Pair<'a> {
    is_same: bool,
    apart: bool,
    title: &'a str,
    aa: &'a str,
    bb: Option<&'a str>,
}

fn pairs(text: &str) -> Vec<Pair<'_>> {
    let text = text.strip_prefix("=== ").unwrap();
    let cases = text.split("\n=== ");
    let pairs = cases.map(|case| {
        let (title, sources) = case.split_once('\n').unwrap();
        let (aa, bb) = match sources.split_once("\n---\n") {
            Some((aa, bb)) => (aa, Some(bb)),
            None => (sources, None),
        };
        Pair {
            is_same: title.starts_with("same: "),
            apart: title.ends_with(", in two directories"),
            title,
            aa,
            bb,
        }
    });
    pairs.collect()
}

/// Whether the location is the function `name` or something around it.
fn has_function(location: &serde_json::Value, source: &str, name: &str) -> bool {
    let is_head = |line: &str| line.contains(&format!("{name}("));
    let head = source.lines().position(is_head).unwrap() as u64 + 1;
    let line = |key: &str| location[key].as_u64().unwrap();
    (line("start_line")..line("end_line")).contains(&head)
}

fn check(extension: &str, text: &str) {
    let project = TempProject::new(&format!("exact_meanings_{extension}"));
    let pairs = pairs(text);
    let path = |index: usize, pair: &Pair, side: usize| {
        let directory = if pair.apart { ["x/", "y/"][side] } else { "" };
        let file = ["aa", "bb"][if pair.bb.is_some() { side } else { 0 }];
        format!("case{index}/{directory}{file}.{extension}")
    };
    for (index, pair) in pairs.iter().enumerate() {
        project.write(&path(index, pair, 0), pair.aa);
        if let Some(bb) = pair.bb {
            project.write(&path(index, pair, 1), bb);
        }
    }
    let report = project.query_semantic_min_json();
    let families = query_families(&report);
    let wrong: Vec<&str> = pairs
        .iter()
        .enumerate()
        .filter(|&(index, pair)| {
            let holds = |family: &serde_json::Value, side: usize| {
                let path = path(index, pair, side);
                let (source, name) = [(pair.aa, "aa"), (pair.bb.unwrap_or(pair.aa), "bb")][side];
                let locations = family["locations"].as_array().unwrap();
                locations.iter().any(|location| {
                    location["file"].as_str().unwrap().ends_with(&path)
                        && has_function(location, source, name)
                })
            };
            let is_claimed = families
                .iter()
                .any(|family| family["witness"] == "exact" && holds(family, 0) && holds(family, 1));
            is_claimed != pair.is_same
        })
        .map(|(_, pair)| pair.title)
        .collect();
    assert!(wrong.is_empty(), "{extension}: {wrong:#?}");
}

macro_rules! languages {
    ($($test:ident: $extension:literal,)*) => {$(
        #[test]
        fn $test() {
            let text = include_str!(concat!("../fixtures/exact_meanings/", stringify!($test), ".txt"));
            check($extension, text);
        }
    )*};
}

languages! {
    c: "c",
    go: "go",
    java: "java",
    py: "py",
    rb: "rb",
    rust: "rs",
    swift: "swift",
    ts: "ts",
}
