//! A warm cache must give the result of a clean run after any edit.
use super::*;

type Files<'a> = &'a [(&'a str, &'a str)];

const SEMANTIC: &[&str] = &["--mode", "semantic", "--min-size", "1", "--min-lines", "1"];

fn analyze(project: &Path, options: &[&str], cache: Option<&Path>) -> serde_json::Value {
    let mut command = Command::new(bin());
    command
        .args(["query", project.to_str().unwrap(), "all", "top=0"])
        .args(["--format", "json"])
        .args(options);
    if let Some(cache) = cache {
        command.args(["--cache-dir", cache.to_str().unwrap()]);
    }
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

/// Replace the project with each state in turn, and return the family counts.
fn families_after_edits(tag: &str, options: &[&str], states: &[Files<'_>]) -> Vec<usize> {
    let project = TempProject::new(tag);
    let cache = make_temp_dir(tag);
    let counts = states
        .iter()
        .map(|files| {
            fs::remove_dir_all(project.path()).unwrap();
            fs::create_dir_all(project.path()).unwrap();
            for (path, content) in *files {
                project.write(path, content);
            }
            let clean = analyze(project.path(), options, None);
            // The second run also restores what the first one published.
            for _ in 0..2 {
                let cached = analyze(project.path(), options, Some(&cache));
                assert_same_analysis(&clean, &cached);
            }
            query_families(&clean).len()
        })
        .collect();
    fs::remove_dir_all(cache).unwrap();
    counts
}

#[test]
fn unproven_copies_stay_apart_after_a_leaf_edit() {
    let first = "export function use1(value, extra) {\n  if (extra.includes(value)) {\n    return value;\n  }\n  return value * extra;\n}\n";
    let second = first.replace("use1", "use2");
    let other = "export function q(a) {\n  return a + 7;\n}\n";
    let counts = families_after_edits(
        "cache_unproven_leaf",
        SEMANTIC,
        &[
            &[("a.js", first), ("b.js", other)],
            &[("a.js", first), ("b.js", &second)],
        ],
    );
    assert_eq!(counts[0], 0);
}

#[test]
fn go_file_that_gains_a_package_import_is_resolved() {
    let using = |name: &str, import: &str, limit: &str| {
        format!("package app\n\n{import}func {name}(value int, extra int) int {{\n\tif value == {limit} {{\n\t\treturn extra + 1\n\t}}\n\treturn value * extra\n}}\n")
    };
    let provider = ("app/alpha/alpha.go", "package alpha\n\nconst NAMES = 1\n");
    let literal = using("Second", "", "1");
    let before = using("First", "", "9");
    let after = using("First", "import \"app/alpha\"\n\n", "alpha.NAMES");
    let counts = families_after_edits(
        "cache_go_import",
        SEMANTIC,
        &[
            &[
                provider,
                ("app/one/a.go", &before),
                ("app/two/b.go", &literal),
            ],
            &[
                provider,
                ("app/one/a.go", &after),
                ("app/two/b.go", &literal),
            ],
        ],
    );
    // Two equal return statements first, then the whole functions.
    assert_eq!(counts, [1, 1]);
}

#[test]
fn c_result_follows_the_header_it_reads() {
    let add = "#include \"bytes.h\"\nint add(const u8 *a) {\n  return (a[0] << 8) + a[1];\n}\n";
    let or = "int join(const unsigned char *a) {\n  return (a[0] << 8) | a[1];\n}\n";
    let sources = [("add.c", add), ("or.c", or)];
    let bytes = [
        sources[0],
        sources[1],
        ("bytes.h", "typedef unsigned char u8;\n"),
    ];
    let shorts = [sources[0], sources[1], ("bytes.h", "typedef short u8;\n")];
    let counts = families_after_edits(
        "cache_c_header",
        SEMANTIC,
        &[&bytes, &shorts, &sources, &bytes],
    );
    assert_eq!(counts, [1, 0, 0, 1]);
}

#[test]
fn moving_a_file_applies_the_path_rules_of_its_new_place() {
    let block = "    for item in items:\n        if item.active and item.value > limit:\n            total = item.value * 2\n            total -= item.offset\n            total += limit * 3\n            sink.append((total, item.name))\n            limit = total - item.offset * 4\n";
    let first = format!("def first(items, limit, sink):\n    seen = {{}}\n    seen['a'] = len(items)\n    print(seen)\n{block}    return seen\n");
    let second = format!("def second(items, limit, sink):\n    while limit < 0:\n        limit += 7\n    names = [x.name for x in items if x.ok]\n{block}    names.sort()\n    return names\n");
    let counts = families_after_edits(
        "cache_path_class",
        &["--mode", "near"],
        &[
            &[("src/a.py", &first), ("src/b.py", &second)],
            &[("external/a.py", &first), ("external/b.py", &second)],
            &[("src/a.py", &first), ("src/b.py", &second)],
        ],
    );
    assert_eq!(counts, [1, 0, 1]);
}

#[test]
fn importing_a_literal_is_not_copying_it() {
    let provider = "export const RATE = new Map([[\"a\", 0], [\"b\", 2]]);\n";
    let shifted = format!("// one\n// two\n// three\n// four\n// five\n// six\n{provider}");
    let user =
        "import { RATE } from \"./tables\";\nexport function f(x) {\n  return RATE.get(x);\n}\n";
    let options = ["--min-lines", "3", "--min-size", "8"];
    families_after_edits(
        "cache_import_lines",
        &options,
        &[
            &[("tables.js", provider), ("user.js", user)],
            &[("tables.js", &shifted), ("user.js", user)],
        ],
    );
    let project = TempProject::new("import_lines");
    project.write("tables.js", &shifted);
    project.write("user.js", user);
    let clean = analyze(
        project.path(),
        &["--min-lines", "1", "--min-size", "8"],
        None,
    );
    let copy = format!("{shifted}\n");
    assert!(
        !family_contains_all(&clean, &["user.js"]),
        "an import is not a copy"
    );
    project.write("copy.js", &copy);
    let clean = analyze(
        project.path(),
        &["--min-lines", "1", "--min-size", "8"],
        None,
    );
    assert!(family_contains_all(&clean, &["tables.js", "copy.js"]));
}

#[test]
fn syntax_mode_marks_a_run_over_tests_as_test_code() {
    let test = |name: &str, index: u32| {
        format!("def {name}(items):\n    total = sum(i.value for i in items)\n    names = [i.name for i in items]\n    assert total == len(names)\n    assert names[{index}] == \"a\"\n\n\n")
    };
    let tests = test("test_one", 0) + &test("test_two", 1);
    let shifted = format!("import os\n\n\n{tests}");
    let files: Files<'_> = &[("a.py", &tests), ("b.py", &shifted)];
    assert_eq!(
        families_after_edits("cache_syntax_scope", &["--mode", "syntax"], &[files]),
        [2],
        "the run over both tests, and that one test is like the other"
    );
    let project = TempProject::new("syntax_scope");
    for (path, content) in files {
        project.write(path, content);
    }
    let clean = analyze(project.path(), &["--mode", "syntax"], None);
    assert_eq!(query_families(&clean)[0]["metrics"]["scope"], "test");
}
