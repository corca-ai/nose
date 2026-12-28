//! What the default list leaves out must not take a copy with it that belongs there.
use super::support::*;

/// Two functions share twelve lines. Around those, every other line differs.
fn python(name: &str, other: &str) -> String {
    let varying = |lines: std::ops::Range<u32>| -> String {
        let pair = |line| format!("    {other}.step_{line}('{name}')\n    print('same {line}')\n");
        lines.map(pair).collect()
    };
    let shared = |line| format!("    store.put('key {line}', values)\n");
    let shared = (0..12).map(shared).collect::<String>();
    let (before, after) = (varying(0..8), varying(8..16));
    format!("def {name}(values, store, {other}):\n{before}{shared}{after}")
}

fn families(dir: &Path, more: &[&str]) -> Vec<serde_json::Value> {
    let mut args = vec!["query", dir.to_str().unwrap(), "top=0", "--format", "json"];
    args.extend(more);
    let result: serde_json::Value = serde_json::from_str(&run_raw(&args)).unwrap();
    result["families"].as_array().unwrap().clone()
}

#[test]
fn a_shallow_family_does_not_hide_the_block_its_copies_share() {
    let project = TempProject::new("shallow_hides_nothing");
    project.write("a.py", &python("first", "reader"));
    project.write("b.py", &python("second", "client"));
    let all = families(project.path(), &["all"]);
    let whole = |family: &&serde_json::Value| family["locations"][0]["start"] == 1;
    let surface = all.iter().find(whole).map(|family| &family["surface"]);
    assert_eq!(surface, Some(&"shallow".into()), "{all:#?}");
    let shown = families(project.path(), &[]);
    let has_block = shown.iter().any(|family| {
        let places = family["locations"].as_array().unwrap();
        places.len() == 2
            && places.iter().all(|place| {
                let (start, end) = (&place["start"], &place["end"]);
                start.as_u64().unwrap() <= 18 && end.as_u64().unwrap() >= 29
            })
    });
    assert!(has_block, "{shown:#?}");
}

/// A method and its body have the same lines, and only one of the two families is kept.
#[test]
fn a_cached_run_keeps_the_same_one_of_two_families_at_the_same_lines() {
    let project = TempProject::new("method_or_body");
    let java = |class: &str, a: &str, b: &str| {
        format!(
            "class {class} {{\n    int {a};\n    int {b};\n\n    \
             {class}({class} other) {{\n        this.{a} = other.{a};\n        \
             this.{b} = other.{b};\n    }}\n\n    \
             {class}(int {a}, int {b}) {{\n        this.{a} = {a};\n        \
             this.{b} = {b};\n    }}\n}}\n"
        )
    };
    project.write("Range.java", &java("Range", "low", "high"));
    project.write("Point.java", &java("Point", "left", "top"));
    project.write("Size.java", &java("Size", "width", "height"));
    let cache = make_temp_dir("method_or_body_cache");
    let clean = families(project.path(), &["all"]);
    assert!(!clean.is_empty());
    for _ in 0..2 {
        let cached = ["all", "--cache-dir", cache.to_str().unwrap()];
        assert_eq!(families(project.path(), &cached), clean);
    }
}
