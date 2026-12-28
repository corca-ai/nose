use super::*;

#[test]
fn version_flag_works() {
    let out = run(&["--version"]);
    assert!(out.starts_with("nose "), "version line: {out}");
}

#[test]
fn capabilities_command_emits_machine_readable_contract() {
    let out = run(&["capabilities"]);
    let json: serde_json::Value =
        serde_json::from_str(&out).expect("capabilities must emit valid JSON");

    assert_eq!(json["schema_version"], 8);
    assert_eq!(json["tool"]["name"], "nose");
    assert_eq!(json["tool"]["version"], env!("CARGO_PKG_VERSION"));
    assert!(
        json["platform"]["os"]
            .as_str()
            .is_some_and(|s| !s.is_empty()),
        "platform.os should be non-empty: {out}"
    );
    assert!(
        json["platform"]["arch"]
            .as_str()
            .is_some_and(|s| !s.is_empty()),
        "platform.arch should be non-empty: {out}"
    );
    assert!(
        json["platform"]["family"]
            .as_str()
            .is_some_and(|s| !s.is_empty()),
        "platform.family should be non-empty: {out}"
    );
    assert_eq!(json["interfaces"]["capabilities_json"], true);
    assert_eq!(json["interfaces"]["version_json"], false);
    assert_eq!(json["interfaces"]["doctor_json"], false);
}

#[test]
fn capabilities_docs_example_matches_command_contract() {
    let out = run(&["capabilities"]);
    let actual: serde_json::Value =
        serde_json::from_str(&out).expect("capabilities must emit valid JSON");
    let doc_example = capabilities_doc_example();
    let normalized_actual = normalize_capabilities_for_docs(actual, &doc_example);

    assert_eq!(
        normalized_actual, doc_example,
        "docs/capabilities.md JSON example drifted from `nose capabilities`"
    );
}

#[test]
fn capabilities_command_lists_stable_commands_and_schemas() {
    let out = run(&["capabilities"]);
    let json: serde_json::Value =
        serde_json::from_str(&out).expect("capabilities must emit valid JSON");

    assert_eq!(
        json_array_strings(&json["commands"], "stable"),
        vec![
            "cache",
            "capabilities",
            "il",
            "query",
            "regions",
            "semantic-pack",
            "stats"
        ]
    );
    assert!(json_array_strings(&json["commands"], "deprecated").is_empty());
    assert_eq!(json["schemas"]["capabilities"][0], 8);
    assert_eq!(
        json["schemas"]["cache_status"],
        serde_json::json!(["nose.cache-status/v1"])
    );
    assert_eq!(
        json["schemas"]["cache_prune"],
        serde_json::json!(["nose.cache-prune/v1"])
    );
    assert_eq!(
        json["schemas"]["cache_clear"],
        serde_json::json!(["nose.cache-clear/v1"])
    );
    assert_eq!(json["schemas"]["query_json"], serde_json::json!([8, 10]));
    assert_eq!(
        json["schemas"]["query_watch_jsonl"],
        serde_json::json!(["nose.query-watch/v1"])
    );
    assert_eq!(
        json["schemas"]["semantic_packs"],
        serde_json::json!(["nose.semantic-pack.v0", "nose.semantic-pack.v1"])
    );
    assert_eq!(
        json["schemas"]["semantic_pack_locks"],
        serde_json::json!(["nose.semantic-pack-lock.v1"])
    );
    assert_eq!(
        json["schemas"]["semantic_pack_lock_status"],
        serde_json::json!([1])
    );
    assert_eq!(json["schemas"]["semantic_pack_conformance"][0], 4);
    assert_eq!(json["schemas"]["semantic_pack_inventory"][0], 1);
    assert_eq!(json["schemas"]["semantic_pack_adoption_gates"][0], 2);
    assert_eq!(json["schemas"]["semantic_pack_compatibility"][0], 2);
}

#[test]
fn capabilities_command_reports_query_surface() {
    let out = run(&["capabilities"]);
    let json: serde_json::Value =
        serde_json::from_str(&out).expect("capabilities must emit valid JSON");

    assert_eq!(
        json_array_strings(&json["query"], "modes"),
        vec!["syntax", "semantic", "near"]
    );
    assert_eq!(
        json_array_strings(&json["query"], "default_modes"),
        vec!["syntax", "semantic", "near"]
    );
    assert_eq!(
        json_array_strings(&json["query"], "output_formats"),
        vec!["human", "json", "jsonl", "markdown", "sarif"]
    );
    assert_eq!(
        json_array_strings(&json["query"], "sort_keys"),
        vec!["extractability", "value", "sites", "hazard"]
    );
    assert_caller_generated_path_capability(&json);
    assert_eq!(json["query"]["capabilities"]["baseline"], true);
    assert_eq!(
        json["query"]["capabilities"]["baseline_member_digest"],
        true
    );
    assert_eq!(json["query"]["capabilities"]["multi_root"], true);
    assert_eq!(json["query"]["capabilities"]["base_divergence"], true);
    assert_eq!(json["query"]["capabilities"]["query_base_json_v8"], true);
    assert_query_watch_capability(&json);
    assert_eq!(
        json["query"]["capabilities"]["query_base_gate_fail_default"],
        true
    );
    assert_eq!(json["query"]["capabilities"]["query_base_sarif"], true);
    assert_eq!(
        json["query"]["capabilities"]["query_base_structured_ignores"],
        true
    );
    assert_eq!(json["query"]["capabilities"]["semantic_pack_loading"], true);
    assert_eq!(
        json["query"]["capabilities"]["semantic_pack_dependency_evidence"],
        true
    );
    assert_eq!(
        json["query"]["capabilities"]["semantic_pack_locked_near_influence"],
        true
    );
    assert_eq!(
        json["query"]["capabilities"]["semantic_pack_external_claim_exact"],
        true
    );
    assert_eq!(
        json["query"]["capabilities"]["semantic_pack_project_lock"],
        true
    );
    assert_eq!(json["query"]["capabilities"]["structured_ignores"], true);
}

fn assert_query_watch_capability(json: &serde_json::Value) {
    assert_eq!(json["query"]["capabilities"]["query_watch"], true);
    assert_eq!(
        json["query"]["capabilities"]["query_watch_full_snapshot"],
        true
    );
    assert_eq!(json["query"]["capabilities"]["query_watch_jsonl_v1"], true);
}

fn assert_caller_generated_path_capability(json: &serde_json::Value) {
    assert!(json_array_strings(&json["query"], "config_keys").contains(&"cache-max-bytes"));
    assert!(json_array_strings(&json["query"], "config_keys").contains(&"generated-paths"));
    assert_eq!(
        json["query"]["capabilities"]["caller_generated_paths"],
        true
    );
}

#[test]
fn capabilities_command_reports_semantic_pack_il_and_stats_surfaces() {
    let out = run(&["capabilities"]);
    let json: serde_json::Value =
        serde_json::from_str(&out).expect("capabilities must emit valid JSON");

    assert_eq!(
        json["semantic_packs"]["api_versions"],
        serde_json::json!(["nose.semantic-pack.v0", "nose.semantic-pack.v1"])
    );
    assert_semantic_pack_project_lock_capabilities(&json);
    assert_eq!(
        json["semantic_packs"]["external_pack_influence"],
        "metadata-or-locked-near-or-receipt-backed-external-claim-exact"
    );
    assert_eq!(
        json_array_strings(&json["semantic_packs"], "external_influence_blockers"),
        vec![
            "data-only-registration",
            "dependency-backed-evidence-unavailable",
            "explicit-influence-trust-gate-missing",
            "executable-conformance-unavailable",
            "row-conflict"
        ]
    );
    assert_eq!(json["semantic_packs"]["external_pack_execution"], "none");
    assert_eq!(
        json_array_strings(&json["semantic_packs"], "conformance"),
        vec![
            "local-manifest-file",
            "local-manifest-directory",
            "v0-fixture-metadata",
            "v1-kernel-source-analysis",
            "receipt-output"
        ]
    );
    assert_eq!(
        json_array_strings(&json["semantic_packs"], "conformance_output_formats"),
        vec!["human", "json"]
    );
    assert_eq!(
        json_array_strings(&json["semantic_packs"], "inventory"),
        vec!["compiled-builtin"]
    );
    assert_eq!(
        json_array_strings(&json["semantic_packs"], "inventory_output_formats"),
        vec!["human", "json"]
    );
    assert_eq!(
        json_array_strings(&json["semantic_packs"], "adoption_gates"),
        vec!["compiled-builtin"]
    );
    assert_eq!(
        json_array_strings(&json["semantic_packs"], "adoption_gate_output_formats"),
        vec!["human", "json"]
    );
    assert_eq!(
        json_array_strings(&json["semantic_packs"], "compatibility"),
        vec!["policy"]
    );
    assert_eq!(
        json_array_strings(&json["semantic_packs"], "compatibility_output_formats"),
        vec!["human", "json"]
    );
    assert_eq!(
        json_array_strings(&json["semantic_packs"], "loading"),
        vec![
            "compiled-builtin",
            "local-manifest-file",
            "local-manifest-directory",
            "local-project-lock"
        ]
    );
    assert_eq!(
        json_array_strings(&json["semantic_packs"], "trust"),
        vec!["builtin-default", "builtin-optional", "external-opt-in"]
    );
    assert_eq!(
        json["semantic_packs"]["external_packs_enabled_by_default"],
        false
    );
    assert_eq!(
        json_array_strings(&json["il"], "output_formats"),
        vec!["sexpr", "json"]
    );
    assert_eq!(
        json_array_strings(&json["stats"], "output_formats"),
        vec!["human", "json"]
    );
}

fn assert_semantic_pack_project_lock_capabilities(json: &serde_json::Value) {
    assert_eq!(
        json["semantic_packs"]["lock_api_versions"],
        serde_json::json!(["nose.semantic-pack-lock.v1"])
    );
    assert_eq!(
        json_array_strings(&json["semantic_packs"], "project_lock"),
        vec!["create", "status"]
    );
    assert_eq!(
        json_array_strings(&json["semantic_packs"], "project_lock_output_formats"),
        vec!["human", "json"]
    );
}

#[test]
fn broken_pipe_exits_cleanly() {
    // `nose query … | head` (or quitting a pager) closes the read end of stdout while
    // nose is still writing. That write then fails with `BrokenPipe`, which `println!`
    // turns into a panic — the `failed printing to stdout` crash users hit. The Unix
    // convention is to stop quietly; main()'s panic hook must catch this and exit 0.
    // We reproduce it by closing the pipe's read end outright, so every write to the
    // now-readerless pipe gets EPIPE.
    let dir = std::env::temp_dir().join(format!("nose_pipe_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    // A handful of large, distinct clone families -> plenty of markdown output, so the child
    // keeps writing past any buffering and reliably hits the dead pipe.
    for i in 0..40 {
        let body = |delta: &str| {
            let mut s = format!("def fam{i}(xs):\n    acc{i} = 0\n");
            for k in 0..120 {
                s.push_str(&format!("    acc{i} = acc{i} + xs[{k}] * {i}\n"));
            }
            s.push_str(&format!("    acc{i} = acc{i} {delta}\n    return acc{i}\n"));
            s
        };
        for (sub, delta) in [("a", "+ 1"), ("b", "- 1")] {
            let d = dir.join(sub);
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join(format!("f{i}.py")), body(delta)).unwrap();
        }
    }

    let mut child = Command::new(bin())
        .args([
            "query",
            dir.to_str().unwrap(),
            "all",
            "top=40",
            "--mode",
            "near:0.5",
            "--format",
            "markdown",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn nose");
    // Close the read end immediately — the moral equivalent of `| head` exiting early.
    drop(child.stdout.take());
    let out = child.wait_with_output().expect("wait for nose");
    let _ = fs::remove_dir_all(&dir);

    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.contains("panicked") && !stderr.contains("Broken pipe"),
        "broken pipe must not panic, got stderr:\n{stderr}"
    );
    assert!(
        out.status.success(),
        "broken pipe should exit cleanly (0), got {:?}\nstderr:\n{stderr}",
        out.status
    );
}

#[test]
fn deeply_nested_file_does_not_overflow() {
    // Pathological generated input must fail with a resource-limit diagnostic
    // before recursive lowering, without aborting the process on stack overflow.
    let dir = std::env::temp_dir().join(format!("nose_deep_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let depth = 40_000;
    let body = format!("const x = {}1{};\n", "[".repeat(depth), "]".repeat(depth));
    fs::write(dir.join("deep.js"), body).unwrap();
    let output = Command::new(bin())
        .args(["query", dir.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr)
        .contains("source syntax depth exceeds analysis limit"));
    let _ = fs::remove_dir_all(&dir);
}

/// Generated code has functions like these. Work that grows with the square of their length takes
/// minutes here instead of a few seconds.
#[test]
fn a_long_function_is_analyzed_in_time() {
    let project = TempProject::new("long_functions");
    let lines =
        |count: usize, line: &dyn Fn(usize) -> String| -> String { (0..count).map(line).collect() };
    let tests = lines(8000, &|k| {
        format!("\tif g(i) {{\n\t\tr = {}\n\t}}\n", k % 5)
    });
    let constants = lines(2000, &|k| format!("const K{k} float64 = {k}\n"));
    let sums = lines(2000, &|k| format!("\tr += x * K{k}\n"));
    project.write(
        "tests.go",
        &format!("package p\nfunc F(i int) int {{\n\tr := 0\n{tests}\treturn r\n}}\n"),
    );
    project.write(
        "constants.go",
        &format!("package q\n{constants}func F(x float64) float64 {{\n\tr := 0.0\n{sums}\treturn r\n}}\n"),
    );
    let guards = lines(6000, &|k| {
        format!("    if not check(a.x{k}):\n        return 'bad{k}'\n")
    });
    project.write(
        "guards.py",
        &format!("def validate(a):\n{guards}    return a\n"),
    );
    let data = "9f86d081884c7d65".repeat(20_000);
    project.write(
        "data.html",
        &format!("<script type=text/plain>{data}</script>"),
    );
    project.write(
        "braces.vue",
        &format!("<template><p>{}</p></template>", "{{ ".repeat(80_000)),
    );
    let start = std::time::Instant::now();
    project.query_semantic_min_json();
    assert!(start.elapsed().as_secs() < 90, "took {:?}", start.elapsed());
}

fn capabilities_doc_example() -> serde_json::Value {
    let docs_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("repo root")
        .join("docs/capabilities.md");
    let markdown = fs::read_to_string(&docs_path)
        .unwrap_or_else(|err| panic!("read {}: {err}", docs_path.display()));
    let example_section = markdown_section(&markdown, "## Example")
        .unwrap_or_else(|| panic!("missing Example section in {}", docs_path.display()));
    let json = fenced_json_block(example_section)
        .unwrap_or_else(|| panic!("missing JSON example in {}", docs_path.display()));
    serde_json::from_str(&json)
        .unwrap_or_else(|err| panic!("parse {} JSON example: {err}", docs_path.display()))
}

fn markdown_section<'a>(markdown: &'a str, heading: &str) -> Option<&'a str> {
    let start = markdown.find(heading)?;
    let rest = &markdown[start + heading.len()..];
    let end = rest
        .find("\n## ")
        .or_else(|| rest.find("\n# "))
        .unwrap_or(rest.len());
    Some(&rest[..end])
}

fn fenced_json_block(markdown: &str) -> Option<String> {
    let mut lines = markdown.lines();
    for line in lines.by_ref() {
        if line.trim() == "```json" {
            break;
        }
    }
    let mut json = String::new();
    for line in lines {
        if line.trim() == "```" {
            return Some(json);
        }
        json.push_str(line);
        json.push('\n');
    }
    None
}

fn normalize_capabilities_for_docs(
    mut actual: serde_json::Value,
    doc_example: &serde_json::Value,
) -> serde_json::Value {
    assert_eq!(doc_example["tool"]["version"], "<version>");
    actual["tool"]["version"] = doc_example["tool"]["version"].clone();
    for key in ["os", "arch", "family"] {
        assert!(
            doc_example["platform"][key]
                .as_str()
                .is_some_and(|value| !value.is_empty()),
            "docs capabilities platform.{key} example should be a non-empty string"
        );
        actual["platform"][key] = doc_example["platform"][key].clone();
    }
    actual
}

#[test]
fn recursive_hof_callback_fragment_does_not_overflow() {
    // Regression for the rxjs parser abort: when extracting sub-function units inside a
    // recursive helper, the value graph must not register the enclosing function as a pure inline
    // target and inline the helper through its own reduce callback forever.
    let dir = std::env::temp_dir().join(format!("nose_recursive_hof_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("recursive.ts"),
        "export function recInLambda(xs: any[]): number {\n  return xs.reduce((acc, x) => recInLambda(x), 0);\n}\n",
    )
    .unwrap();
    let out = run(&[
        "query",
        dir.to_str().unwrap(),
        "--mode",
        "semantic",
        "--format",
        "json",
        "top=0",
    ]);
    let json = query_json(&out);
    assert_eq!(json["schema_version"], 10);
    let _ = fs::remove_dir_all(&dir);
}
