//! The `base=` gate is a function of the repository and the command: presentation settings,
//! unusual names, the checkout location and the invocation directory must not turn a strict
//! finding into a pass.
use super::*;

const BODY: &str = "def order_total(items, limit):\n    total = 0\n    seen = []\n    for item in items:\n        if item.price > limit:\n            total += item.price * item.count\n            seen.append(item.name)\n        elif item.price < 0:\n            raise ValueError(\"negative price\")\n        else:\n            total -= item.discount\n    return total, seen\n";

/// Two committed copies in `dir`, then an edit to the shared logic of one.
fn diverged(tag: &str, dir: &str) -> GitProject {
    let project = GitProject::new(tag);
    for name in ["orders", "carts"] {
        project.write(&format!("{dir}/{name}.py"), BODY);
    }
    project.init();
    diverge(&project, &format!("{dir}/orders.py"));
    project
}

fn diverge(project: &GitProject, file: &str) {
    project.write(file, &BODY.replace("> limit:", "> limit + 1:"));
}

fn gate_with(dir: &Path, root: &str, env: &[(&str, &str)]) -> (Option<i32>, String) {
    let out = Command::new(bin())
        .current_dir(dir)
        .args(["query", root, "base=HEAD", "--fail-on", "any"])
        .envs(env.iter().copied())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    (
        out.status.code(),
        text + &String::from_utf8_lossy(&out.stderr),
    )
}

fn assert_strict(dir: &Path, env: &[(&str, &str)], case: &str) {
    let (status, text) = gate_with(dir, ".", env);
    assert!(
        status == Some(1) && text.contains("1 strict"),
        "{case}: {status:?}\n{text}"
    );
}

#[test]
fn git_presentation_settings_do_not_hide_a_divergence() {
    let project = diverged("gate_git_config", "src");
    for (key, value) in [
        ("diff.noprefix", "true"),
        ("diff.mnemonicPrefix", "true"),
        ("diff.srcPrefix", "x/"),
        ("diff.dstPrefix", "y/"),
        ("diff.external", "true"),
        ("diff.interHunkContext", "50"),
        ("diff.submodule", "log"),
        ("color.ui", "always"),
    ] {
        git_in(project.path(), &["config", key, value]);
        assert_strict(project.path(), &[], key);
        git_in(project.path(), &["config", "--unset", key]);
    }
    assert_strict(
        project.path(),
        &[("GIT_EXTERNAL_DIFF", "true")],
        "external diff",
    );
    assert_strict(
        project.path(),
        &[("GIT_DIFF_OPTS", "--unified=9")],
        "diff options",
    );
}

#[test]
fn git_attributes_do_not_hide_a_divergence() {
    let project = diverged("gate_git_attributes", "src");
    git_in(
        project.path(),
        &["config", "diff.blank.textconv", "true ||"],
    );
    for attribute in ["-diff", "binary", "diff=blank"] {
        project.write(".gitattributes", &format!("*.py {attribute}\n"));
        assert_strict(project.path(), &[], attribute);
    }
}

#[test]
fn quoted_and_unusual_directory_names_are_compared() {
    for (index, dir) in ["한글", "caf é", "sp ace", "-dash", "[slug]", "a b", "x b/y"]
        .iter()
        .enumerate()
    {
        let project = diverged(&format!("gate_names_{index}"), dir);
        assert_strict(project.path(), &[], dir);
    }
}

#[cfg(unix)]
#[test]
fn directory_names_git_always_quotes_are_compared() {
    for (index, dir) in ["q\"uote", "back\\slash", "ta\tb"].iter().enumerate() {
        let project = diverged(&format!("gate_quoted_{index}"), dir);
        assert_strict(project.path(), &[], dir);
    }
}

#[test]
fn temporary_directory_name_does_not_reclassify_the_code() {
    let project = diverged("gate_tmpdir", "src");
    let elsewhere = TempProject::new("gate_tmpdir_root");
    for name in ["build", "dist", "vendor", "tests", "spec", "plain"] {
        let tmp = elsewhere.path().join(name).join("tmp");
        fs::create_dir_all(&tmp).unwrap();
        let tmp = tmp.to_str().unwrap();
        assert_strict(
            project.path(),
            &[("TMPDIR", tmp), ("TMP", tmp), ("TEMP", tmp)],
            name,
        );
    }
}

#[test]
fn an_edit_to_a_vendored_copy_is_not_a_missed_propagation() {
    for dir in ["vendor/lib", "src/build"] {
        let project = diverged("gate_vendored", dir);
        let (status, text) = gate_with(project.path(), ".", &[]);
        assert_eq!(status, Some(0), "{dir}: {text}");
    }
}

#[test]
fn ignore_paths_follow_the_invocation_directory() {
    let project = GitProject::new("gate_ignore_subdir");
    for file in ["src/orders.py", "src/carts.py"] {
        project.write(file, BODY);
    }
    let other = BODY.replace("order_total", "stock_level").replace(
        "total -= item.discount",
        "total -= item.rebate\n            seen.append(item.rebate)",
    );
    for file in ["sub/src/a.py", "sub/src/b.py"] {
        project.write(file, &other);
    }
    project.write(
        "sub/nose.ignore.json",
        r#"{"ignores":[{"paths":["src/**"],"reason":"accepted"}]}"#,
    );
    project.init();
    let sub = project.path().join("sub");

    diverge(&project, "src/orders.py");
    let (status, text) = gate_with(&sub, "../src", &[]);
    assert_eq!(status, Some(1), "`src/**` must not cover ../src: {text}");
    git_in(project.path(), &["checkout", "-q", "."]);

    project.write("sub/src/a.py", &other.replace("> limit:", "> limit + 1:"));
    let (status, text) = gate_with(&sub, ".", &[]);
    assert_eq!(status, Some(0), "`src/**` covers sub/src: {text}");
    fs::remove_file(sub.join("nose.ignore.json")).unwrap();
    assert_eq!(gate_with(&sub, ".", &[]).0, Some(1), "control");
}

#[test]
fn markdown_is_a_document_and_shares_the_gate() {
    let project = diverged("gate_markdown", "src");
    let out = nose_query_in(
        project.path(),
        &["base=HEAD", "--format", "markdown", "--fail-on", "any"],
    );
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(1), "{text}");
    for part in [
        "# Divergent edits\n",
        "1 strict",
        "\n## 1. `",
        "- changed: `src/orders.py:1-12`",
        "- not updated: `src/carts.py:1-12`",
        "```sh\n",
    ] {
        assert!(text.contains(part), "missing {part:?}: {text}");
    }
    git_in(project.path(), &["checkout", "-q", "."]);
    let clean = nose_query_in(project.path(), &["base=HEAD", "--format", "markdown"]);
    let clean = String::from_utf8(clean.stdout).unwrap();
    assert!(
        clean.starts_with("# Divergent edits\n\nno divergent edits"),
        "{clean}"
    );
}

#[test]
fn shared_settings_are_reported_once() {
    let project = diverged("gate_notes", "src");
    project.write(
        "nose.ignore.json",
        r#"{"ignores":[{"paths":["old/**"],"reason":"old","expires_at":"2020-01-01"}]}"#,
    );
    project.write("nose.toml", "[query]\nmin-members = 3\nmin-value = 1.0\n");
    let out = nose_query_in(project.path(), &["base=HEAD"]);
    let notes = String::from_utf8(out.stderr).unwrap();
    assert_eq!(notes.matches("expired on").count(), 1, "{notes}");
    for key in ["`min-members`", "`min-value`"] {
        assert_eq!(notes.matches(key).count(), 1, "{notes}");
    }
}
