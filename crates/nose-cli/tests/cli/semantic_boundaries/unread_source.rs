use super::*;

const SMALL: [&str; 4] = ["--min-size", "1", "--min-lines", "1"];

fn sizes(report: &serde_json::Value, witness: &str) -> Vec<usize> {
    query_families(report)
        .iter()
        .filter(|family| family["witness"] == witness)
        .map(|family| family["locations"].as_array().unwrap().len())
        .collect()
}

/// The body never shows what a signature says about types, defaults and `*rest`.
#[test]
fn an_exact_claim_compares_what_a_signature_says() {
    let python = |head: &str| {
        format!("{head}\n    c = a * 3 + b\n    d = c - a * 7\n    return c * d + b\n")
    };
    let java = |head: &str| {
        format!("{head} {{ long c = a * 3 + b; long d = c - a * 7; return c * d + b; }} }}\n")
    };
    let cases = [
        (
            "py",
            python("def f(a, b=2):"),
            python("def g(a, b=9):"),
            false,
        ),
        (
            "py",
            python("def f(a, b=2):"),
            python("def g(a, b=2):"),
            true,
        ),
        ("py", python("def f(a, *b):"), python("def g(a, b):"), false),
        (
            "java",
            java("class A { long f(int a, int b)"),
            java("class B { long g(long a, long b)"),
            false,
        ),
        (
            "java",
            java("class A { long f(int a, int b)"),
            java("class B { public long g(final int a, int b)"),
            true,
        ),
        // Nothing depends on `e`, as nothing would without it.
        (
            "java",
            java("class A { long f(int a, int b, long e)"),
            java("class B { long g(int a, int b, float e)"),
            true,
        ),
        (
            "java",
            java("class A { long f(int a, int b, long e)"),
            java("class B { long g(int a, long b, long e)"),
            false,
        ),
    ];
    let looped = |ty: &str, step: &str| {
        format!("class A {{ int f(int a, {ty} b) {{ int s = 0; while (s < a) {{ s {step}; }} return s * 3 + a; }} }}")
    };
    let cases = cases.into_iter().chain(
        ["= b", "+= b", "= g(b)", "= s * b"]
            .map(|step| ("java", looped("int", step), looped("long", step), false)),
    );
    for (index, (extension, left, right, exact)) in cases.enumerate() {
        let project = TempProject::new(&format!("signature_{index}"));
        project.write(&format!("a.{extension}"), &left);
        project.write(&format!("b.{extension}"), &right);
        let report = project.query_json("semantic", &SMALL);
        // A loop alone, without the types around it, is the same text on both sides.
        let claimed = query_families(&report).iter().any(|family| {
            let locations = family["locations"].as_array().unwrap();
            family["witness"] == "exact" && locations.iter().all(|l| l["name"].is_string())
        });
        assert_eq!(claimed, exact, "{left}{right}{report}");
    }
}

#[test]
fn a_copy_with_renamed_helpers_and_members_is_similar() {
    let copy = |helper: &str, member: &str| {
        format!(
            "def total(rows):\n    out = []\n    for row in rows:\n        if row.{member} > 3:\n            out.append({helper}(row.{member}, 2))\n        else:\n            out.append(row.{member})\n    return out\n"
        )
    };
    let project = TempProject::new("renamed_copy");
    project.write("a.py", &copy("scale", "size"));
    project.write("b.py", &copy("resize", "width"));
    let report = project.query_json("near", &SMALL);
    assert!(sizes(&report, "similar").contains(&2), "{report}");
    assert!(sizes(&project.query_json("semantic", &SMALL), "exact").is_empty());
}

#[test]
fn a_similar_copy_does_not_hide_a_proven_pair() {
    let project = TempProject::new("proven_beside_similar");
    for (name, factor) in [("one", 7), ("two", 7), ("three", 8)] {
        let source = format!(
            "def {name}(a, b):\n    c = a * 3 + b\n    d = c - a * {factor}\n    e = c * d + b\n    return e - a\n"
        );
        project.write(&format!("{name}.py"), &source);
    }
    let output = run(&[
        "query",
        project.path().to_str().unwrap(),
        "all",
        "top=0",
        "--min-size",
        "1",
        "--min-lines",
        "1",
        "--format",
        "json",
    ]);
    let report = query_json(&output);
    assert_eq!(sizes(&report, "exact"), [2], "{report}");
    assert_eq!(sizes(&report, "similar"), [3], "{report}");
}
