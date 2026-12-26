//! Exact reuse of a complete unchanged query result, and every input that must
//! invalidate it. `agree` is the invariant: clean == empty store == used store.
use super::*;

struct Reuse {
    project: TempProject,
    cwd: PathBuf,
    args: Vec<String>,
    env: Vec<(&'static str, &'static str)>,
}

type Change = (&'static str, fn(&mut Reuse));

fn function(name: &str, operator: &str) -> String {
    format!(
        "def {name}(items, limit):\n    total = 0\n    for item in items:\n        if item > limit:\n            total = total {operator} item * item\n        else:\n            total = total - limit\n    return total\n"
    )
}

impl Reuse {
    fn new(tag: &str) -> Self {
        let project = TempProject::new(tag);
        project.write("a/one.py", &function("one", "+"));
        project.write("b/two.py", &function("two", "+"));
        project.write("c/other.py", &function("other", "/"));
        Self {
            cwd: project.path().to_path_buf(),
            project,
            args: ["query", ".", "all", "top=0", "--format", "json"]
                .map(str::to_owned)
                .to_vec(),
            env: Vec::new(),
        }
    }

    fn cache(&self) -> PathBuf {
        self.project.path().join(".used")
    }

    fn command(&self, cache: Option<&Path>) -> Command {
        let mut command = Command::new(bin());
        command
            .current_dir(&self.cwd)
            .env("RAYON_NUM_THREADS", "2")
            .args(&self.args)
            .envs(self.env.iter().copied());
        if let Some(cache) = cache {
            command.arg("--cache-dir").arg(cache);
            command.env("NOSE_CACHE_STATS", "1");
        }
        command
    }

    /// Exit code, stdout and stderr without cache navigation or diagnostics, and
    /// whether the complete result was reused (`None`: reuse was not admitted).
    fn run(&self, cache: Option<&Path>) -> ((Option<i32>, String, String), Option<bool>) {
        let output = self.command(cache).output().unwrap();
        // Runnable follow-ups echo the cache argument; nothing else may differ.
        // Human output pads those commands to a column, so runs of spaces collapse.
        let text = |bytes: Vec<u8>| {
            let mut text = String::from_utf8(bytes).unwrap();
            if let Some(cache) = cache {
                text = text.replace(&format!(" '--cache-dir' '{}'", cache.display()), "");
            }
            text.lines()
                .map(|line| {
                    let indent = line.len() - line.trim_start().len();
                    let words = line.split_whitespace().collect::<Vec<_>>().join(" ");
                    format!("{}{words}\n", &line[..indent])
                })
                .collect::<String>()
        };
        let (stdout, stderr) = (text(output.stdout), text(output.stderr));
        let hit = stderr
            .lines()
            .find_map(|line| line.trim().strip_prefix("[query-cache] hit="))
            .map(|hit| hit == "true");
        let messages = stderr
            .lines()
            .filter(|line| !line.starts_with("  ["))
            .collect::<String>();
        ((output.status.code(), stdout, messages), hit)
    }

    /// Prove the invariant and return the output with the used store's hit flag.
    fn agree(&self, label: &str) -> ((Option<i32>, String, String), Option<bool>) {
        let (clean, _) = self.run(None);
        let empty = self.project.path().join(".empty");
        let _ = fs::remove_dir_all(&empty);
        let (cold, cold_hit) = self.run(Some(&empty));
        assert_ne!(cold_hit, Some(true), "{label}: empty store");
        assert_eq!(cold, clean, "{label}: empty store");
        let (used, hit) = self.run(Some(&self.cache()));
        assert_eq!(used, clean, "{label}: used store");
        (clean, hit)
    }

    fn entries(&self) -> Vec<PathBuf> {
        artifact_paths(&self.cache().join("cas-v2/analysis-capture"))
    }
}

#[test]
fn unchanged_queries_reuse_one_result_across_views_and_formats() {
    let mut reuse = Reuse::new("whole_hit");
    let (clean, first) = reuse.agree("seed");
    assert_eq!(first, Some(false));
    let json: serde_json::Value = serde_json::from_str(&clean.1).unwrap();
    let id = json["families"][0]["id"].as_str().unwrap().to_owned();
    for view in [
        vec!["all", "top=0", "--format", "json"],
        vec!["--format", "human"],
        vec!["--format", "markdown"],
        vec!["--format", "sarif"],
        vec![&format!("id={id}"), "full"],
        vec!["at=a/one.py:2", "--format", "json"],
        vec!["group=dir"],
        vec!["group=spotclass"],
        vec!["reinvented", "--format", "json"],
        vec!["sort=value", "top=1", "--format", "json"],
        vec!["--fail-on", "any"],
    ] {
        reuse.args = ["query", "."]
            .into_iter()
            .chain(view.iter().copied())
            .map(str::to_owned)
            .collect();
        let (_, hit) = reuse.agree(&view.join(" "));
        assert_eq!(hit, Some(true), "{view:?}");
    }
    assert_eq!(reuse.entries().len(), 1, "all views share one entry");
}

/// Every change below alters the analyzed population, so the old entry must miss.
#[test]
fn every_analysis_input_invalidates_the_stored_result() {
    let changes: &[Change] = &[
        ("content", |r| {
            r.project.write("c/other.py", &function("other", "+"));
        }),
        ("added", |r| {
            r.project.write("d/new.py", &function("new", "+"));
        }),
        ("deleted", |r| {
            fs::remove_file(r.project.path().join("b/two.py")).unwrap();
        }),
        ("renamed", |r| {
            fs::rename(
                r.project.path().join("b/two.py"),
                r.project.path().join("b/moved.py"),
            )
            .unwrap();
        }),
        ("ignored by git", |r| {
            fs::create_dir(r.project.path().join(".git")).unwrap();
            r.project.write(".gitignore", "b/\n");
        }),
        ("inline suppression added", |r| {
            r.project.write(
                "a/one.py",
                &format!("# nose-ignore\n{}", function("one", "+")),
            );
        }),
        ("generated header added", |r| {
            r.project.write(
                "a/one.py",
                &format!("# @generated DO NOT EDIT\n{}", function("one", "+")),
            );
        }),
        ("skipped source", |r| {
            r.project.write(
                "bundle.min.js",
                &format!("var a={};", "a+".repeat(9000) + "a"),
            );
        }),
        ("root spelling", |r| {
            r.args[1] = r.project.path().to_str().unwrap().to_owned();
        }),
        ("working directory", |r| {
            r.args[1] = r.project.path().to_str().unwrap().to_owned();
            r.cwd = r.project.path().join("a");
        }),
        ("mode", |r| {
            r.args.extend(["--mode", "semantic"].map(str::to_owned))
        }),
        ("near threshold", |r| {
            r.args.extend(["--mode", "near:0.95"].map(str::to_owned));
        }),
        ("min size", |r| {
            r.args.extend(["--min-size", "60"].map(str::to_owned))
        }),
        ("min lines", |r| {
            r.args.extend(["--min-lines", "9"].map(str::to_owned))
        }),
        ("min members", |r| {
            r.args.extend(["--min-members", "3"].map(str::to_owned));
        }),
        ("min value", |r| {
            r.args.extend(["--min-value", "100000"].map(str::to_owned));
        }),
        ("exclude", |r| {
            r.args.extend(["--exclude", "b/**"].map(str::to_owned))
        }),
        ("candidate limit", |r| {
            r.args
                .extend(["--max-candidate-pairs", "999"].map(str::to_owned));
        }),
        ("exceeded candidate limit", |r| {
            r.args
                .extend(["--max-candidate-pairs", "1"].map(str::to_owned));
        }),
        ("config settings", |r| {
            r.project
                .write("nose.toml", "[query]\nmin-value = 100000\n");
        }),
        ("config sort", |r| {
            r.project.write("d/new.py", &function("new", "+"));
            r.project.write("nose.toml", "[query]\nsort = \"value\"\n");
        }),
        ("config exclude", |r| {
            r.project
                .write("nose.toml", "[query]\nexclude = [\"b/**\"]\n");
        }),
        ("scoring environment", |r| {
            r.env.push(("NOSE_NO_REFACTOR_DISCOUNT", "1"))
        }),
        ("candidate environment", |r| {
            r.env.push(("NOSE_MAX_CANDIDATE_PAIRS", "1"))
        }),
    ];
    // Inputs that change identity without necessarily changing this small report.
    let same_report_allowed = ["scoring environment", "min lines"];
    let check = |(label, change): &Change| {
        let mut reuse = Reuse::new("whole_invalidate");
        if *label == "inline suppression added" {
            reuse.project.write("d/new.py", &function("new", "+"));
        }
        let store = reuse.cache();
        let (before, _) = reuse.run(Some(&store));
        assert_eq!(reuse.run(Some(&store)).1, Some(true), "{label}: seed");
        change(&mut reuse);
        let (after, hit) = reuse.agree(label);
        assert_eq!(hit, Some(false), "{label}");
        assert!(
            after != before || same_report_allowed.contains(label),
            "{label}: the fixture must make a stale hit visible"
        );
        assert_eq!(after.0 == Some(0), reuse.run(Some(&store)).1 == Some(true));
    };
    std::thread::scope(|scope| {
        for batch in changes.chunks(changes.len().div_ceil(4)) {
            scope.spawn(move || batch.iter().for_each(check));
        }
    });
}

/// These run after the stored layer. A hit is correct, and must show the change.
#[test]
fn inputs_applied_after_the_stored_result_stay_live() {
    let ignore = |expiry: &str| {
        format!(
            r#"{{"ignores":[{{"paths":["**/*.py"],"reason":"accepted","expires_at":"{expiry}"}}]}}"#
        )
    };
    let mut reuse = Reuse::new("whole_live");
    // Markdown findings belong to the default view, not to an `all` selection.
    reuse.args.drain(2..4);
    let mut last = reuse.agree("seed").0;
    let mut step = |reuse: &Reuse, label: &str| {
        let (output, hit) = reuse.agree(label);
        assert_eq!(hit, Some(true), "{label}");
        assert_ne!(output, last, "{label}: must stay visible");
        last = output;
    };
    reuse
        .project
        .write("nose.ignore.json", &ignore("2999-01-01"));
    step(&reuse, "ignore file");
    reuse
        .project
        .write("nose.ignore.json", &ignore("2001-01-01"));
    step(&reuse, "expired ignore");
    fs::remove_file(reuse.project.path().join("nose.ignore.json")).unwrap();
    step(&reuse, "ignore removed");
    reuse
        .project
        .write("nose.toml", "[query]\ngenerated-paths = [\"**/*.py\"]\n");
    step(&reuse, "generated paths");
    fs::remove_file(reuse.project.path().join("nose.toml")).unwrap();
    step(&reuse, "generated paths removed");
    let prose = "# Cache contract\n\nEvery changed document is read from disk and compared with the complete source digest before any cached result can be used again.\n";
    reuse.project.write("one.md", prose);
    reuse.project.write("two.md", prose);
    step(&reuse, "Markdown added");
    reuse.project.write("two.md", "# Other\n\nShort.\n");
    step(&reuse, "Markdown changed");

    // The gate must move from a failure to a pass when the baseline accepts all.
    reuse.project.write("baseline.json", "{}");
    let baseline = ["--baseline", "baseline.json"].map(str::to_owned);
    let mut write = Command::new(bin());
    write
        .current_dir(&reuse.cwd)
        .args(["query", ".", "--write-baseline"])
        .args(&baseline)
        .arg("--cache-dir")
        .arg(reuse.cache());
    assert!(write.output().unwrap().status.success());
    reuse.args.extend(baseline);
    reuse.args.extend(["--fail-on", "new"].map(str::to_owned));
    step(&reuse, "accepting baseline");
    assert_eq!(reuse.agree("gate").0 .0, Some(0));
    let accepted = fs::read_to_string(reuse.project.path().join("baseline.json")).unwrap();
    let mut accepted: serde_json::Value = serde_json::from_str(&accepted).unwrap();
    accepted["families"] = serde_json::json!([]);
    reuse.project.write("baseline.json", &accepted.to_string());
    step(&reuse, "emptied baseline");
    assert_ne!(reuse.agree("gate").0 .0, Some(0));
}

#[test]
fn root_order_policy_and_executable_have_separate_entries() {
    let mut reuse = Reuse::new("whole_identity");
    let roots = |first: &str, second: &str| {
        ["query", "-r", first, "-r", second, "--format", "json"]
            .map(str::to_owned)
            .to_vec()
    };
    reuse.args = roots("a", "b");
    assert_eq!(reuse.agree("roots").1, Some(false));
    assert_eq!(reuse.agree("roots").1, Some(true));
    reuse.args = roots("b", "a");
    assert_eq!(reuse.agree("reversed roots").1, Some(false));
    reuse.args.push("--include-inline-suppressed".into());
    assert_eq!(reuse.agree("suppression policy").1, Some(false));

    // Different executable bytes may analyze differently at the same version.
    let copy = reuse.project.path().join(".nose-copy");
    fs::copy(bin(), &copy).unwrap();
    let mut bytes = fs::OpenOptions::new().append(true).open(&copy).unwrap();
    std::io::Write::write_all(&mut bytes, b"\0").unwrap();
    drop(bytes);
    let output = Command::new(&copy)
        .current_dir(&reuse.cwd)
        .args(&reuse.args)
        .arg("--cache-dir")
        .arg(reuse.cache())
        .env("NOSE_CACHE_STATS", "1")
        .output();
    // Some platforms refuse to run a modified signed executable.
    if let Some(output) = output.ok().filter(|output| output.status.success()) {
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(stderr.contains("[query-cache] hit=false"), "{stderr}");
    }
}

#[test]
fn uncertifiable_inputs_keep_the_ordinary_path() {
    let reuse = Reuse::new("whole_c");
    reuse
        .project
        .write("types.inc", "typedef unsigned char byte_t;\n");
    reuse.project.write(
        "pack.c",
        "#include \"types.inc\"\nunsigned short load(const byte_t *p) {\n    return p[0] | (p[1] << 8);\n}\n",
    );
    for attempt in ["first", "second"] {
        assert_eq!(reuse.agree(attempt).1, Some(false), "C corpus: {attempt}");
    }
    assert!(reuse.entries().is_empty());
}

#[test]
fn damaged_results_are_recomputed_and_replaced() {
    let reuse = Reuse::new("whole_corrupt");
    reuse.agree("seed");
    let entry = reuse.entries().pop().unwrap();
    let intact = fs::read(&entry).unwrap();
    let mut flipped = intact.clone();
    *flipped.last_mut().unwrap() ^= 0xff;
    let clean = reuse.run(None).0;
    for damaged in [&intact[..intact.len() / 2], &flipped, b"", b"junk"] {
        fs::write(&entry, damaged).unwrap();
        let (recovered, hit) = reuse.run(Some(&reuse.cache()));
        assert_eq!(hit, Some(false));
        // A damaged entry may add its documented recovery warning, nothing else.
        assert_eq!((recovered.0, &recovered.1), (clean.0, &clean.1));
        assert_eq!(reuse.agree("replaced").1, Some(true));
    }
}

#[cfg(unix)]
#[test]
fn unreadable_sources_fail_instead_of_reusing_a_result() {
    use std::os::unix::fs::PermissionsExt;
    let reuse = Reuse::new("whole_unreadable");
    reuse.agree("seed");
    let path = reuse.project.path().join("a/one.py");
    let original = fs::metadata(&path).unwrap().permissions();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o0)).unwrap();
    let readable = fs::read(&path).is_ok();
    let ((code, stdout, _), hit) = reuse.run(Some(&reuse.cache()));
    fs::set_permissions(&path, original).unwrap();
    if !readable {
        assert_ne!(code, Some(0));
        assert!(stdout.is_empty());
        assert_eq!(hit, Some(false));
    }
    assert_eq!(reuse.agree("restored").1, Some(true));
}
