use super::{Entry, RawEntry};
use std::path::Path;

fn entry(base: &Path, pattern: &str) -> Entry {
    Entry::from_raw(
        0,
        RawEntry {
            family_id: None,
            paths: vec![pattern.into()],
            languages: Vec::new(),
            reason: "generated".into(),
            note: None,
            owner: None,
            expires_at: None,
        },
        base,
        &mut None,
    )
    .unwrap()
}

fn matches(entry: &Entry, file: &Path) -> bool {
    let family = super::match_tests::family_with_locations(&[(
        file.to_string_lossy().into_owned(),
        "python",
    )]);
    entry
        .match_family(&family, crate::baseline::family_key(&family))
        .is_some()
}

#[test]
fn absolute_ignore_base_matches_cwd_relative_locations() {
    let cwd = std::env::current_dir().unwrap();
    let rule = entry(&cwd.join("project"), "vendor/**");
    let relative = Path::new("project/vendor/generated.py");
    assert!(matches(&rule, relative));
    assert!(matches(&rule, &cwd.join(relative)));
}

#[test]
fn cwd_relative_patterns_work_with_an_ignore_file_in_a_subdirectory() {
    let cwd = std::env::current_dir().unwrap();
    let rule = entry(&cwd.join("suppressions"), "vendor/**");
    assert!(matches(&rule, Path::new("vendor/generated.py")));
    assert!(matches(&rule, &cwd.join("vendor/generated.py")));
}

#[test]
fn directory_patterns_cover_nested_files() {
    let rule = entry(Path::new("."), "vendor/");
    assert!(matches(&rule, Path::new("vendor/generated.py")));
    assert!(matches(&rule, Path::new("vendor/nested/generated.py")));
    assert!(!matches(&rule, Path::new("src/vendor")));
    assert!(!matches(&rule, Path::new("src/owned.py")));
    assert!(matches(&rule, Path::new("pkg/vendor/generated.py")));

    let anchored = entry(Path::new("."), "/vendor/");
    assert!(matches(&anchored, Path::new("vendor/nested/generated.py")));
    assert!(!matches(&anchored, Path::new("pkg/vendor/generated.py")));
}

#[test]
fn parent_components_do_not_expand_suppression_scope() {
    let rule = entry(Path::new("."), "vendor/**");
    assert!(!matches(&rule, Path::new("vendor/../src/owned.py")));
    assert!(matches(&rule, Path::new("src/../vendor/generated.py")));
}

#[test]
fn directory_patterns_still_require_every_family_member() {
    let rule = entry(Path::new("."), "vendor/");
    let family = super::match_tests::family_with_locations(&[
        ("vendor/nested/generated.py".into(), "python"),
        ("src/owned.py".into(), "python"),
    ]);
    assert!(rule
        .match_family(&family, crate::baseline::family_key(&family))
        .is_none());
}

#[test]
fn broad_patterns_retain_absolute_path_matching() {
    let cwd = std::env::current_dir().unwrap();
    let rule = entry(&cwd.join("suppressions"), "**/*.py");
    assert!(matches(&rule, &std::env::temp_dir().join("outside.py")));
}

#[cfg(unix)]
#[test]
fn entries_match_shared_files_through_lexical_and_symlinked_roots() {
    use std::os::unix::fs::symlink;

    let dir = std::env::temp_dir().join(format!("nose_ignore_symlink_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for file in ["real/vendor/a.py", "real/src/b.py", "moved/c.py"] {
        let file = dir.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "").unwrap();
    }
    symlink(dir.join("real"), dir.join("link")).unwrap();
    symlink(dir.join("real/vendor"), dir.join("alias")).unwrap();
    let ignore_file = dir.join("link/nose.ignore.json");
    std::fs::write(
        &ignore_file,
        r#"[{"paths":["/vendor/"],"reason":"r"},{"paths":["/src/","**/alias/a.py"],"reason":"r"}]"#,
    )
    .unwrap();
    let matched_entry = |set: &super::IgnoreSet, files: &[&str]| {
        let locations = files
            .iter()
            .map(|file| (dir.join(file).display().to_string(), "python"))
            .collect::<Vec<_>>();
        set.match_family(&super::match_tests::family_with_locations(&locations))
            .map(|matched| matched.entry)
    };

    let set = super::load(&ignore_file).unwrap();
    // The repeats prove that a shared result does not change the answer.
    for _ in 0..2 {
        assert_eq!(matched_entry(&set, &["link/vendor/a.py"]), Some(0));
        assert_eq!(matched_entry(&set, &["real/vendor/a.py"]), Some(0));
        assert_eq!(matched_entry(&set, &["link/src/b.py"]), Some(1));
        assert_eq!(matched_entry(&set, &["real/src/b.py"]), Some(1));
        // Entry 0 needs the symlink target; entry 1 alone covers the mixed family.
        assert_eq!(matched_entry(&set, &["alias/a.py"]), Some(0));
        assert_eq!(
            matched_entry(&set, &["alias/a.py", "real/src/b.py"]),
            Some(1)
        );
        // A file that does not exist has only its lexical forms.
        assert_eq!(matched_entry(&set, &["link/vendor/gone.py"]), Some(0));
        assert_eq!(matched_entry(&set, &["real/vendor/gone.py"]), None);
        assert_eq!(matched_entry(&set, &["moved/c.py"]), None);
    }

    // A reloaded set, as in the next watch revision, must see a moved symlink.
    std::fs::remove_file(dir.join("alias")).unwrap();
    symlink(dir.join("moved"), dir.join("alias")).unwrap();
    std::fs::write(dir.join("moved/a.py"), "").unwrap();
    let reloaded = super::load(&ignore_file).unwrap();
    assert_eq!(matched_entry(&reloaded, &["alias/a.py"]), Some(1));
    std::fs::remove_dir_all(&dir).unwrap();
}
