use super::*;

/// One file, two analysis regions: the scripts and the markup.
const PAGE: &str = "<html><script>\nfunction one(a) {\n  let y = a + 1;\n  for (let i = 0; i < y; i++) { y += i; }\n  return y;\n}\n</script><script>\nfunction two(a) {\n  let y = a + 1;\n  for (let i = 0; i < y; i++) { y += i; }\n  return y;\n}\n</script></html>\n";

fn assert_leaf_edit_matches_clean(tag: &str, files: &[(&str, &str)], edit: (&str, &str)) {
    let project = TempProject::new(tag);
    for (name, content) in files {
        project.write(name, content);
    }
    let cache = make_temp_dir(&format!("{tag}_cache"));
    let mut watch = WatchProcess::start(project.path(), &cache);
    let initial = watch.next("initial snapshot");
    assert_same_analysis(&initial["snapshot"], &clean_dashboard(project.path()));

    write_leaf_edit(&project, edit.0, edit.1);
    let revision = watch.next("leaf revision");
    assert_eq!(revision["reconciliation"], "incremental-leaf");
    assert_same_analysis(&revision["snapshot"], &clean_dashboard(project.path()));
    drop(watch);
    let _ = fs::remove_dir_all(cache);
}

#[test]
fn leaf_edit_after_a_multi_region_file_does_not_panic() {
    assert_leaf_edit_matches_clean(
        "watch_regions_last",
        &[("a.html", PAGE), ("z.py", FIRST)],
        ("z.py", CHANGED_FIRST),
    );
}

#[test]
fn leaf_edit_between_files_replaces_its_own_units() {
    // Later units keep a misplaced replacement in range, so nothing panics.
    let later = format!("{FIRST}\n{SECOND}\n{FIRST}");
    assert_leaf_edit_matches_clean(
        "watch_regions_middle",
        &[("a.html", PAGE), ("b.py", SECOND), ("c.py", &later)],
        ("b.py", CHANGED),
    );
}

#[test]
fn leaf_edit_inside_a_region_replaces_its_own_units() {
    assert_leaf_edit_matches_clean(
        "watch_regions_inside",
        &[("a.html", PAGE), ("b.html", PAGE), ("c.py", FIRST)],
        ("b.html", &PAGE.replacen("a + 1", "a - 7", 1)),
    );
}
