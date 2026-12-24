//! Printed commands and addresses must lead to what they are printed under.
use super::*;

const BODY: &str = "def order_total(items, limit):\n    total = 0\n    seen = []\n    for item in items:\n        if item.price > limit:\n            total += item.price * item.count\n            seen.append(item.name)\n        elif item.price < 0:\n            raise ValueError(\"negative price\")\n        else:\n            total -= item.discount\n    return total, seen\n";
const OTHER: &str = "def stock_level(rows, floor):\n    level = floor\n    missing = {}\n    while rows:\n        row = rows.pop()\n        if row.count == 0:\n            missing[row.sku] = row.site\n            continue\n        level = max(level, row.count - floor)\n        if level > 500:\n            break\n    return level, missing\n";

fn query(dir: &Path, args: &[&str]) -> serde_json::Value {
    let out = Command::new(bin())
        .current_dir(dir)
        .arg("query")
        .args(args)
        .args(["--format", "json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

/// Run a printed command through a shell with `nose` on the path.
#[cfg(unix)]
fn follow(dir: &Path, command: &str) -> serde_json::Value {
    let binary = Path::new(bin()).parent().unwrap().to_path_buf();
    let path = std::env::var_os("PATH").unwrap_or_default();
    let path =
        std::env::join_paths(std::iter::once(binary).chain(std::env::split_paths(&path))).unwrap();
    let out = Command::new("sh")
        .current_dir(dir)
        .env("PATH", path)
        .args(["-c", command])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "`{command}`: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("`{command}`: {e}"))
}

fn copies(project: &TempProject, body: &str, files: &[&str]) {
    for file in files {
        project.write(file, body);
    }
}

fn files(family: &serde_json::Value) -> Vec<&str> {
    let mut files: Vec<_> = family["locations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["file"].as_str().unwrap())
        .collect();
    files.sort_unstable();
    files
}

#[cfg(unix)]
#[test]
fn printed_commands_are_runnable_for_any_root() {
    let project = TempProject::new("nav_roots");
    for dir in ["my app", "it's", "-lead", "$HOME", "plain"] {
        copies(
            &project,
            BODY,
            &[&format!("{dir}/orders.py"), &format!("{dir}/carts.py")],
        );
    }
    for roots in [
        &["my app"][..],
        &["it's"],
        &["$HOME"],
        &["--root=-lead"],
        &["--root", "my app", "--root=-lead"],
        &["plain", "--exclude=-x"],
    ] {
        let mut ran = 0;
        for terms in [&[][..], &["scope=prod"], &["group=dir"], &["reinvented"]] {
            let view = query(project.path(), &[roots, terms].concat());
            let groups = view["groups"].as_array().into_iter().flatten();
            let commands = view["next"]
                .as_array()
                .into_iter()
                .flatten()
                .chain(groups.flat_map(|group| group["next"].as_array().unwrap()))
                .chain(
                    view["actions"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|action| &action["command"]),
                );
            for command in commands {
                follow(project.path(), command.as_str().unwrap());
                ran += 1;
            }
        }
        assert!(ran > 5, "{roots:?}: only {ran} commands");
    }
    let human = Command::new(bin())
        .current_dir(project.path())
        .args(["query", "plain"])
        .output()
        .unwrap();
    let human = String::from_utf8(human.stdout).unwrap();
    assert!(human.contains("nose query plain "), "{human}");
}

#[test]
fn at_opens_the_named_file() {
    let project = TempProject::new("nav_at");
    // Larger family first, so that a loose match would reach `lib/src/a.py`.
    copies(
        &project,
        BODY,
        &["lib/src/a.py", "lib/src/b.py", "lib/src/c.py"],
    );
    copies(&project, OTHER, &["src/a.py", "src/z.py"]);
    project.write("src/solo.py", "value = 1\n");
    let absolute = project.path().canonicalize().unwrap().join("src/a.py");
    for (at, expected) in [
        ("src/a.py", &["src/a.py", "src/z.py"][..]),
        ("./src/a.py", &["src/a.py", "src/z.py"]),
        (absolute.to_str().unwrap(), &["src/a.py", "src/z.py"]),
        ("z.py", &["src/a.py", "src/z.py"]),
        ("b.py", &["lib/src/a.py", "lib/src/b.py", "lib/src/c.py"]),
    ] {
        let view = query(project.path(), &[".", &format!("at={at}:3")]);
        assert_eq!(files(&view["family"]), expected, "at={at}:3");
    }
    // `y` is part of a name, and `src/solo.py` exists without a family.
    for at in ["y", "/b.py", "src/solo.py"] {
        let error = run_fail(&[
            "query",
            project.path().to_str().unwrap(),
            &format!("at={at}:3"),
        ]);
        assert!(error.contains("no family has a copy covering"), "{error}");
    }
}

#[cfg(unix)]
#[test]
fn group_commands_open_their_group() {
    let project = TempProject::new("nav_groups");
    copies(&project, BODY, &["a,b/x.py", "a,b/y.py"]);
    copies(&project, OTHER, &["lib/a.py", "lib/a.py.d/b.py"]);
    for field in ["dir", "file"] {
        let view = query(project.path(), &[".", &format!("group={field}"), "top=0"]);
        let groups = view["groups"].as_array().unwrap();
        assert_eq!(groups.len(), 2, "{view}");
        for group in groups {
            let opened = follow(project.path(), group["next"][0].as_str().unwrap());
            let id = &group["exemplar_id"];
            let ids: Vec<_> = opened["families"].as_array().map_or_else(
                || vec![opened["family"]["id"].clone()],
                |families| families.iter().map(|f| f["id"].clone()).collect(),
            );
            assert_eq!(ids, vec![id.clone()], "{group}");
        }
    }
}

#[test]
fn sarif_locations_are_uri_references() {
    let project = TempProject::new("nav_sarif");
    copies(
        &project,
        BODY,
        &[
            "a#b/o.py",
            "50%25/o.py",
            "한글/o.py",
            "sp ace/o.py",
            "src/o.py",
        ],
    );
    let uris = |cwd: &Path, root: &str| {
        let out = Command::new(bin())
            .current_dir(cwd)
            .args(["query", root, "--format", "sarif", "top=0"])
            .output()
            .unwrap();
        let sarif: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let result = &sarif["runs"][0]["results"][0];
        let mut uris: Vec<String> = ["locations", "relatedLocations"]
            .iter()
            .flat_map(|key| result[key].as_array().unwrap())
            .map(|l| {
                l["physicalLocation"]["artifactLocation"]["uri"]
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .collect();
        uris.sort_unstable();
        uris
    };
    let relative = [
        "%ED%95%9C%EA%B8%80/o.py",
        "50%2525/o.py",
        "a%23b/o.py",
        "sp%20ace/o.py",
        "src/o.py",
    ];
    assert_eq!(uris(project.path(), "."), relative);
    let elsewhere = TempProject::new("nav_sarif_cwd");
    for uri in uris(elsewhere.path(), project.path().to_str().unwrap()) {
        assert!(uri.starts_with("file:///"), "{uri}");
    }
}

#[test]
fn show_config_reports_the_settings_the_query_would_use() {
    let project = TempProject::new("nav_config");
    copies(&project, BODY, &["a.py", "b.py"]);
    let effective = |terms: &[&str]| {
        let out = Command::new(bin())
            .current_dir(project.path())
            .args(["query", ".", "--show-config"])
            .args(terms)
            .output()
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        json["query"].clone()
    };
    assert_eq!(effective(&["sort=hazard"])["sort"], "hazard");
    assert_eq!(
        effective(&["base=HEAD"])["mode"],
        serde_json::json!(["syntax", "semantic"])
    );
    assert_ne!(effective(&[])["mode"], effective(&["base=HEAD"])["mode"]);
}
