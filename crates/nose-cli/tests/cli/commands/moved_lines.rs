//! What a project has accepted stays accepted while the code around it changes.
use super::*;

const COPY: &str = "def order_total(items, limit):\n    total = 0\n    for item in items:\n        if item.price > limit:\n            total += item.price * item.count\n        elif item.price < 0:\n            raise ValueError(\"negative price\")\n    return total\n";

fn nose_in(project: &TempProject, args: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(bin())
        .current_dir(project.path())
        .args(["query", "."])
        .args(args)
        .output()
        .unwrap();
    let text = [out.stdout, out.stderr].concat();
    (out.status.code(), String::from_utf8(text).unwrap())
}

fn two_copies(tag: &str) -> TempProject {
    let project = TempProject::new(tag);
    project.write("orders.py", COPY);
    project.write("carts.py", COPY);
    project
}

fn accept(project: &TempProject) {
    let (status, text) = nose_in(project, &["--baseline", "b.json", "--write-baseline"]);
    assert_eq!(status, Some(0), "{text}");
}

const GATE: [&str; 4] = ["--baseline", "b.json", "--fail-on", "new"];

#[test]
fn a_baseline_follows_accepted_copies_but_reports_a_further_one() {
    let project = two_copies("moved_baseline");
    accept(&project);
    project.write("orders.py", &format!("# A note.\nimport os\n\n{COPY}"));
    let (status, text) = nose_in(&project, &GATE);
    assert_eq!(status, Some(0), "{text}");
    let further = COPY.replace("order_total", "cart_total");
    project.write("orders.py", &format!("# A note.\n{COPY}\n\n{further}"));
    let (status, text) = nose_in(&project, &GATE);
    assert_eq!(status, Some(1), "{text}");
}

#[test]
fn an_ignored_family_stays_ignored_when_its_lines_move() {
    let project = two_copies("moved_ignore");
    let (_, text) = nose_in(&project, &["--format", "json", "top=0"]);
    let json = query_json(&text);
    let id = query_families(&json)[0]["id"].as_str().unwrap().to_owned();
    project.write(
        "nose.ignore.json",
        &format!("{{\"ignores\":[{{\"family_id\":\"{id}\",\"reason\":\"accepted\"}}]}}"),
    );
    for (source, expected) in [
        (COPY.to_owned(), 0),
        (format!("import os\n\n{COPY}"), 0),
        (COPY.replace("negative price", "bad price"), 1),
    ] {
        project.write("orders.py", &source);
        let (status, text) = nose_in(&project, &["--fail-on", "any"]);
        assert_eq!(status, Some(expected), "{source}: {text}");
    }
}

#[test]
fn a_failure_names_the_settings_that_the_baseline_did_not_have() {
    let project = two_copies("moved_settings");
    accept(&project);
    project.write("more.py", COPY);
    let (_, same) = nose_in(&project, &GATE);
    assert!(!same.contains("other settings"), "{same}");
    let (_, other) = nose_in(&project, &[&GATE[..], &["--min-size", "12"]].concat());
    assert!(other.contains("(min-size: 24 → 12)"), "{other}");
}

#[test]
fn a_finding_and_an_error_have_different_exit_statuses() {
    let project = two_copies("moved_status");
    assert_eq!(nose_in(&project, &["--fail-on", "any"]).0, Some(1));
    for error in [&GATE[..], &["--no-such-option"], &["no_such_field=1"]] {
        let (status, text) = nose_in(&project, error);
        assert_eq!(status, Some(2), "{text}");
    }
}

#[test]
fn a_baseline_follows_a_renamed_file_but_reports_a_copied_one() {
    let project = two_copies("moved_file");
    accept(&project);
    let path = |name: &str| project.path().join(name);
    fs::rename(path("orders.py"), path("purchases.py")).unwrap();
    let (status, text) = nose_in(&project, &GATE);
    assert_eq!(status, Some(0), "{text}");
    fs::copy(path("purchases.py"), path("orders.py")).unwrap();
    let (status, text) = nose_in(&project, &GATE);
    assert_eq!(status, Some(1), "{text}");
}

#[test]
fn an_ignore_entry_that_lost_its_family_is_named_when_a_gate_fails() {
    let project = two_copies("moved_unused");
    let entry = "{\"ignores\":[{\"family_id\":\"0123456789abcdef\",\"reason\":\"kept apart\"}]}";
    project.write("nose.ignore.json", entry);
    let (status, text) = nose_in(&project, &["--fail-on", "any"]);
    assert_eq!(status, Some(1), "{text}");
    assert!(text.contains("ignores[0] (kept apart)"), "{text}");
    let (_, text) = nose_in(&project, &[]);
    assert!(!text.contains("kept apart"), "{text}");
}
