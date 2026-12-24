//! A query that cannot answer what was asked must fail, not report "no duplication".
use super::*;

const BODY: &str = "def order_total(items, limit):\n    total = 0\n    seen = []\n    for item in items:\n        if item.price > limit:\n            total += item.price * item.count\n            seen.append(item.name)\n        elif item.price < 0:\n            raise ValueError(\"negative price\")\n        else:\n            total -= item.discount\n    return total, seen\n";

fn two_copies(tag: &str, dir: &str) -> TempProject {
    let project = TempProject::new(tag);
    for name in ["orders", "carts"] {
        project.write(&format!("{dir}{name}.py"), BODY);
    }
    project
}

fn nose_in(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new(bin())
        .current_dir(dir)
        .arg("query")
        .args(args)
        .output()
        .unwrap()
}

fn assert_gate(dir: &Path, args: &[&str], expected: i32) {
    let out = nose_in(dir, &[args, &["--fail-on", "any"]].concat());
    assert_eq!(
        out.status.code(),
        Some(expected),
        "{args:?} in {}\n{}{}",
        dir.display(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn assert_rejected(dir: &Path, args: &[&str], message: &str) {
    let out = nose_in(dir, args);
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success() && error.contains(message) && out.stdout.is_empty(),
        "{args:?} should be rejected with {message:?}: {error}"
    );
}

#[test]
fn directories_above_the_analyzed_root_do_not_reclassify_the_code() {
    let project = TempProject::new("gate_ambient");
    for parent in [
        "build",
        "dist",
        "vendor",
        "node_modules",
        "generated",
        "tests",
    ] {
        let app = project.path().join(parent).join("app");
        for name in ["orders", "carts"] {
            project.write(&format!("{parent}/app/src/{name}.py"), BODY);
        }
        // The same tree as `.`, as an absolute path from inside, and from elsewhere.
        let absolute = app.canonicalize().unwrap();
        let absolute = absolute.to_str().unwrap();
        for (cwd, root) in [
            (app.as_path(), "."),
            (app.as_path(), absolute),
            (Path::new("/"), absolute),
        ] {
            assert_gate(cwd, &[root, "scope=prod"], 1);
        }
        let ids = [".", absolute].map(|root| {
            let out = nose_in(&app, &[root, "all", "top=0", "--format", "json"]);
            let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
            json["families"].clone()
        });
        assert_eq!(
            ids[0], ids[1],
            "{parent}: spelling the root changes families"
        );
    }
}

#[test]
fn test_directories_inside_an_absolute_root_stay_test_code() {
    let project = two_copies("gate_ambient_inner", "tests/unit/");
    let root = project.path().to_str().unwrap();
    assert_gate(Path::new("/"), &[root, "scope=test"], 1);
    assert_gate(Path::new("/"), &[root, "scope=prod"], 0);
}

#[test]
fn values_that_select_nothing_by_mistake_are_errors() {
    let project = two_copies("gate_values", "src/");
    for (term, message) in [
        ("surface=defualt", "unknown surface value `defualt`"),
        ("surface!=genrated", "unknown surface value `genrated`"),
        ("lang=pyton", "unknown lang value `pyton`"),
        ("lang=Python", "unknown lang value `Python`"),
        ("language=python,rsut", "unknown lang value `rsut`"),
        ("path!~", "filter `path` needs a non-empty value"),
        ("path!~vendor,", "filter `path` needs a non-empty value"),
        ("path~vendor,,src", "filter `path` needs a non-empty value"),
        ("dir=", "filter `dir` needs a non-empty value"),
        ("group=typo", "cannot group by `typo`"),
        ("group=members", "cannot group by `members`"),
        ("group=", "cannot group by ``"),
    ] {
        assert_rejected(project.path(), &[".", term], message);
    }
    assert_rejected(
        project.path(),
        &[".", "at=src/orders.py:2", "member-lang=pyton"],
        "unknown lang value `pyton`",
    );
    for (terms, status) in [
        (&["surface=default"][..], 1),
        (&["surface=hidden"], 0),
        (&["lang=python"], 1),
        (&["lang=rust"], 0),
        (&["path!~a,b,src"], 0),
        (&["dir=src/"], 1),
        (&["dir=./src"], 1),
        (&["file=./src/carts.py"], 1),
    ] {
        assert_gate(project.path(), &[&["."], terms].concat(), status);
    }
    for field in ["language", "extraction_shape", "same_symbol", "file"] {
        assert_gate(project.path(), &[".", &format!("group={field}")], 1);
    }
}

#[test]
fn blank_exclude_globs_are_errors() {
    let project = two_copies("gate_exclude", "");
    for glob in ["", "  "] {
        assert_rejected(
            project.path(),
            &[".", "--exclude", glob],
            "exclude glob must not be empty",
        );
    }
    project.write("nose.toml", "[query]\nexclude = [\"\"]\n");
    assert_rejected(project.path(), &["."], "exclude glob must not be empty");
}

#[test]
fn a_closed_pipe_does_not_skip_the_gate() {
    let project = two_copies("gate_pipe", "");
    let status = |args: &[&str]| {
        let mut child = Command::new(bin())
            .current_dir(project.path())
            .args(["query", ".", "all", "top=0"])
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // No reader from the start: every write fails.
        drop(child.stdout.take());
        let out = child.wait_with_output().unwrap();
        let error = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(!error.contains("panicked"), "{error}");
        out.status.code()
    };
    for format in ["human", "json", "markdown", "sarif"] {
        assert_eq!(status(&["--format", format]), Some(0), "{format}");
        assert_eq!(
            status(&["--format", format, "--fail-on", "any"]),
            Some(1),
            "{format}"
        );
        assert_eq!(
            status(&["--format", format, "--fail-on", "any", "lang=rust"]),
            Some(0),
            "a passing gate stays quiet: {format}"
        );
    }
}

#[test]
fn reinvented_rejects_requests_it_cannot_honor() {
    let project = two_copies("gate_reinvented", "");
    for args in [
        &["--fail-on", "any"][..],
        &["--format", "sarif"],
        &["--format", "markdown"],
        &["path~orders"],
        &["scope=test"],
        &["group=dir"],
        &["sort=value"],
        &["all"],
        &["full"],
    ] {
        assert_rejected(
            project.path(),
            &[&[".", "reinvented"], args].concat(),
            "`reinvented` is its own view and does not support",
        );
    }
    for format in ["human", "json"] {
        let out = nose_in(
            project.path(),
            &[".", "reinvented", "top=1", "--format", format],
        );
        assert!(out.status.success(), "{format}");
    }
}

#[test]
fn a_non_utf8_source_can_be_baselined_and_compared() {
    let project = TempProject::new("gate_latin1");
    let source = |note: u8| {
        let mut bytes = b"# caf".to_vec();
        bytes.extend([note, b'\n']);
        bytes.extend(
            BODY.replacen("    total = 0\n", "    total = 0  # ?\n", 1)
                .bytes(),
        );
        let mark = bytes.iter().rposition(|&b| b == b'?').unwrap();
        bytes[mark] = note;
        bytes
    };
    let write = |name: &str, note: u8| fs::write(project.path().join(name), source(note)).unwrap();
    write("orders.py", 0xe9);
    write("carts.py", 0xe9);
    let baseline = [".", "--baseline", "accepted.json"];
    let out = nose_in(
        project.path(),
        &[&baseline[..], &["--write-baseline"]].concat(),
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let gate = |expected| {
        let out = nose_in(
            project.path(),
            &[&baseline[..], &["--fail-on", "new"]].concat(),
        );
        assert_eq!(out.status.code(), Some(expected));
    };
    gate(0);
    // Two different undecodable bytes are still two different sources.
    write("orders.py", 0xe8);
    gate(1);
}
