use super::*;

fn edge_body(name: &str, acc: &str, it: &str) -> String {
    format!(
        "def {name}(items):\n    {acc} = 0\n    for {it} in items:\n        if {it} > 0:\n            {acc} = {acc} + {it} * {it}\n    return {acc}\n"
    )
}

fn edge_project(tag: &str) -> PathBuf {
    let dir = make_temp_dir(tag);
    write_files(
        &dir,
        &[
            ("a/f.py", &edge_body("first", "total", "x")),
            ("b/f.py", &edge_body("second", "acc", "v")),
        ],
    );
    init_git_repo(&dir);
    dir
}

fn query_base_json(dir: &Path) -> serde_json::Value {
    let out = nose_query_base(dir, &["--format", "json"]);
    assert!(
        out.status.success(),
        "query base JSON should succeed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("query base JSON")
}

#[test]
fn query_base_ignores_an_edit_to_one_of_several_vendored_copies() {
    // The same edit between two maintained copies is flagged.
    for (tag, first, second, expected) in [
        ("maintained", "a/f.py", "b/f.py", 1),
        ("vendored", "a/vendor/f.py", "b/vendor/f.py", 0),
    ] {
        let dir = make_temp_dir(&format!("query_base_vendored_{tag}"));
        write_files(
            &dir,
            &[
                (first, &edge_body("first", "total", "x")),
                (second, &edge_body("second", "acc", "v")),
            ],
        );
        init_git_repo(&dir);
        let edited = edge_body("first", "total", "x").replace("x * x", "x * x + 1");
        fs::write(dir.join(first), edited).unwrap();

        let json = query_base_json(&dir);
        assert_eq!(json["summary"]["divergences"], expected, "{tag}: {json}");
    }
}

#[test]
fn query_base_pure_rename_without_content_change_stays_quiet() {
    let dir = edge_project("query_base_pure_rename");
    git_in(&dir, &["mv", "a/f.py", "a/moved.py"]);

    let json = query_base_json(&dir);
    assert_eq!(
        json["summary"]["divergences"], 0,
        "pure moves do not create base or new-copy gate findings: {json}"
    );
    let gated = nose_query_base(&dir, &["--fail"]);
    assert!(
        gated.status.success(),
        "pure moves must not trip the default gate"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn query_base_edited_rename_keeps_a_stable_base_target() {
    let dir = edge_project("query_base_edited_rename");
    git_in(&dir, &["mv", "a/f.py", "a/moved.py"]);
    let moved = dir.join("a/moved.py");
    let source = fs::read_to_string(&moved).unwrap();
    fs::write(
        &moved,
        source.replace(
            "    return total",
            "    total = total + 1\n    return total",
        ),
    )
    .unwrap();

    let first = query_base_json(&dir);
    let item = first_query_base_item(&first);
    assert_site_files(item, "changed", &["a/f.py"]);
    assert_site_files(item, "not_updated", &["b/f.py"]);
    let target = &item["targets"][0];
    assert_eq!(
        target["changed"]["file"], "a/f.py",
        "base identity: {first}"
    );
    assert_eq!(target["skipped"]["file"], "b/f.py", "base target: {first}");
    let target_id = target["target_id"].clone();

    let second = query_base_json(&dir);
    assert_eq!(
        second["items"][0]["targets"][0]["target_id"], target_id,
        "a rerun and temporary-worktree change must not alter target identity"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn query_base_deleted_copy_is_strict_base_divergence() {
    let dir = edge_project("query_base_deleted_copy");
    fs::remove_file(dir.join("a/f.py")).unwrap();

    let json = query_base_json(&dir);
    let item = find_item_by_lane_and_files(&json, "base-divergence", "changed", &["a/f.py"]);
    assert_eq!(item["lane"], "base-divergence");
    assert_eq!(item["tier"], "strict");
    assert_eq!(item["gate"]["fail_default"], true);
    assert_site_files(item, "changed", &["a/f.py"]);
    assert_site_files(item, "not_updated", &["b/f.py"]);
    assert_eq!(
        item["changed"][0]["semantic_change"]["status"], "unavailable",
        "a missing current unit cannot become a complete semantic witness: {json}"
    );
    assert!(
        item["changed"][0]["semantic_change"]["caveats"]
            .as_array()
            .is_some_and(|caveats| caveats
                .iter()
                .any(|caveat| caveat == "missing-current-unit")),
        "missing current unit is explicit: {json}"
    );

    let gated = nose_query_base(&dir, &["--fail"]);
    assert!(
        !gated.status.success(),
        "deleting one prod copy is a strict base divergence under the current policy"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn query_base_semantic_witness_maps_a_deleted_computation() {
    let dir = make_temp_dir("query_base_semantic_deletion");
    let body = |name: &str, acc: &str, item: &str| {
        format!(
            "def {name}(items):\n    {acc} = 0\n    for {item} in items:\n        {acc} = {acc} + {item}\n    {acc} = {acc} + 1\n    return {acc}\n"
        )
    };
    write_files(
        &dir,
        &[
            ("a.py", &body("first", "total", "value")),
            ("b.py", &body("second", "sum", "entry")),
        ],
    );
    init_git_repo(&dir);
    let a = dir.join("a.py");
    let source = fs::read_to_string(&a).unwrap();
    fs::write(&a, source.replace("    total = total + 1\n", "")).unwrap();

    let json = query_base_json(&dir);
    let item = find_item_by_lane_and_files(&json, "base-divergence", "changed", &["a.py"]);
    let witness = &item["changed"][0]["semantic_change"];
    assert_eq!(witness["status"], "complete", "witness: {json}");
    assert_eq!(witness["change_kind"], "deletion", "witness: {json}");
    assert!(
        witness["coverage"]["mapped_shared_nodes"]
            .as_u64()
            .is_some_and(|count| count > 0),
        "deleted semantics map to the skipped sibling: {json}"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn query_base_pure_insertion_after_member_boundary_stays_quiet() {
    let dir = edge_project("query_base_boundary_insertion");
    let a = dir.join("a/f.py");
    let mut src = fs::read_to_string(&a).unwrap();
    src.push_str("\n# trailing file comment outside the member\n");
    fs::write(&a, src).unwrap();

    let json = query_base_json(&dir);
    assert_eq!(
        json["summary"]["divergences"], 0,
        "an insertion after the member span should not mark the member changed: {json}"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn query_base_pure_insertion_inside_shared_logic_is_strict() {
    let dir = edge_project("query_base_inner_insertion");
    let a = dir.join("a/f.py");
    let src = fs::read_to_string(&a).unwrap();
    fs::write(
        &a,
        src.replace(
            "    return total",
            "    total = total + 1\n    return total",
        ),
    )
    .unwrap();

    let json = query_base_json(&dir);
    let item = first_query_base_item(&json);
    assert_eq!(item["tier"], "strict");
    assert_eq!(item["changed"][0]["touches_shared"], true);
    assert_eq!(item["gate"]["fail_default"], true);

    let gated = nose_query_base(&dir, &["--fail"]);
    assert!(
        !gated.status.success(),
        "inserting inside shared logic trips the strict default gate"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn query_base_missing_base_ref_fails_clearly() {
    let dir = edge_project("query_base_missing_base_ref");
    let out = Command::new(bin())
        .current_dir(&dir)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_OBJECT_DIRECTORY")
        .env_remove("GIT_COMMON_DIR")
        .args([
            "query",
            ".",
            "base=HEAD~1",
            "--min-size",
            "8",
            "--format",
            "json",
        ])
        .output()
        .expect("run query base with missing ref");
    assert!(!out.status.success(), "missing base ref should fail");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("base ref `HEAD~1` is not available locally")
            && stderr.contains("fetch it before running nose"),
        "missing base-ref error should be actionable: {stderr}"
    );

    let _ = fs::remove_dir_all(&dir);
}

/// Tests that start with the same lines and go on differently, with a common line here and there. A
/// helper for all of the function would be mostly parameters, but the start is a real copy.
#[test]
fn a_copied_start_of_different_functions_is_on_the_default_list() {
    let project = TempProject::new("copied_body");
    let function = |name: &str| {
        let own: String = (0..20)
            .map(|k| format!("  {name}{k}.{name}(\"{name}\", {k});\n  t.next();\n"))
            .collect();
        format!(
            "test(\"{name}\", async t => {{\n  const server = await createServer(t);\n  let count = 0;\n  server.post(\"/\", async (request, response) => {{\n    count++;\n    const body = await parse(request);\n    log(body.size, count);\n    response.json(body);\n  }});\n  await server.start(count);\n{own}}});\n"
        )
    };
    for name in ["alpha", "beta", "gamma"] {
        project.write(&format!("{name}.js"), &function(name));
    }
    let json = query_json(&run(&[
        "query",
        project.path().to_str().unwrap(),
        "top=0",
        "--format",
        "json",
    ]));
    let places: Vec<_> = query_families(&json)
        .iter()
        .flat_map(|family| family["locations"].as_array().unwrap())
        .map(|place| {
            (
                place["start"].as_u64().unwrap(),
                place["end"].as_u64().unwrap(),
            )
        })
        .collect();
    // The call on line 11 is the same up to its name.
    assert_eq!(places, [(2, 11); 3], "{json}");
}
