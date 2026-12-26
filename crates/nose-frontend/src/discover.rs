use nose_il::Lang;
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf as StdPathBuf};

/// Walk `root` (respecting .gitignore) and collect supported source files, skipping
/// any matching an `exclude` glob. The walk runs on multiple threads (`ignore`'s
/// parallel walker), so .gitignore parsing and traversal don't serialize before
/// lowering. Excludes are gitignore-syntax globs (`tests`, `**/*.test.ts`,
/// `vendor/**`) applied during the walk, so excluded directories are pruned, not
/// just filtered. Results come back in walk order (nondeterministic); the caller sorts.
pub fn discover_paths(root: &Path, exclude: &[String]) -> Vec<(String, Lang)> {
    discover_inventory(root, exclude).paths
}

#[derive(Default)]
pub struct SourceInventory {
    pub paths: Vec<(String, Lang)>,
    pub errors: Vec<String>,
}

fn discover_inventory(root: &Path, exclude: &[String]) -> SourceInventory {
    use ignore::WalkState;
    use std::sync::Mutex;

    // A file path on the command line does not need a directory walker. This keeps
    // explicit fixture/file discovery cheap while leaving configured excludes on the
    // existing walker path, where their gitignore semantics are already defined.
    if exclude.is_empty() && root.is_file() {
        return SourceInventory {
            paths: Lang::from_file_path(root)
                .map(|lang| vec![(root.to_string_lossy().to_string(), lang)])
                .unwrap_or_default(),
            errors: Vec::new(),
        };
    }

    let out = Mutex::new(Vec::new());
    let errors = Mutex::new(Vec::new());
    source_walk(root, exclude).build_parallel().run(|| {
        let out = &out;
        let errors = &errors;
        Box::new(move |result| {
            if let Err(error) = &result {
                errors.lock().unwrap().push(error.to_string());
            }
            if let Ok(entry) = result {
                if let Some(error) = entry.error() {
                    errors.lock().unwrap().push(error.to_string());
                }
                if entry.file_type().is_some_and(|t| t.is_file()) {
                    if let Some(lang) = Lang::from_file_path(entry.path()) {
                        let path = entry.path().to_string_lossy().to_string();
                        out.lock().unwrap().push((path, lang));
                    }
                }
            }
            WalkState::Continue
        })
    });
    SourceInventory {
        paths: out.into_inner().unwrap(),
        errors: errors.into_inner().unwrap(),
    }
}

/// The one set of ignore rules behind discovery and [`discovery_reaches`].
fn source_walk(root: &Path, exclude: &[String]) -> ignore::WalkBuilder {
    use ignore::overrides::OverrideBuilder;
    use ignore::WalkBuilder;

    // Honor .gitignore *within* the target tree (skips node_modules, build dirs)
    // but not gitignores in parent directories outside it — pointing the tool at
    // a path that happens to sit under an ignored dir should still analyze it.
    // `require_git(false)` so a tree's .gitignore is respected even when it isn't a
    // git checkout (extracted tarball, sub-tree, vendored copy) — otherwise `ignore`
    // only activates gitignore rules under an actual `.git`, and generated/vendored
    // files leak into the report (a real surprise the field eval hit).
    let mut builder = WalkBuilder::new(root);
    builder.parents(false).require_git(false);
    if !exclude.is_empty() {
        // `!glob` in an override means "ignore matches"; with only ignore globs,
        // every non-matching file is still included.
        let mut ob = OverrideBuilder::new(root);
        for g in exclude {
            let _ = ob.add(&format!("!{g}"));
        }
        if let Ok(ov) = ob.build() {
            builder.overrides(ov);
        }
    }
    builder
}

/// Whether a discovery walk of `roots` would visit any of `paths` (absolute). A
/// path that no longer exists, or is a symlink, counts as its nearest real parent.
/// Every uncertain case answers `true`: `false` means the ignore rules hide them all.
pub fn discovery_reaches(
    roots: &[&Path],
    exclude: &[String],
    paths: &BTreeSet<StdPathBuf>,
) -> bool {
    let mut targets = vec![BTreeSet::new(); roots.len()];
    for path in paths {
        let Some(real) = path
            .ancestors()
            .find(|path| std::fs::symlink_metadata(path).is_ok_and(|meta| !meta.is_symlink()))
            .and_then(|path| std::fs::canonicalize(path).ok())
        else {
            return true;
        };
        let mut covered = false;
        for (root, targets) in roots.iter().zip(&mut targets) {
            let Ok(base) = std::fs::canonicalize(root) else {
                return true;
            };
            if base.starts_with(&real) {
                return true;
            }
            if let Ok(relative) = real.strip_prefix(&base) {
                targets.insert(root.join(relative));
                covered = true;
            }
        }
        if !covered {
            return true;
        }
    }
    roots.iter().zip(targets).any(|(root, targets)| {
        let on_the_way = targets
            .iter()
            .flat_map(|target| target.ancestors().map(Path::to_path_buf))
            .collect::<BTreeSet<_>>();
        !targets.is_empty()
            && source_walk(root, exclude)
                .filter_entry(move |entry| on_the_way.contains(entry.path()))
                .build()
                .any(|entry| {
                    entry.map_or(true, |entry| {
                        entry.error().is_some() || targets.contains(entry.path())
                    })
                })
    })
}

fn clean_discovered_path(path: &Path) -> String {
    let mut cleaned = StdPathBuf::new();
    for component in path.components() {
        if !matches!(component, Component::CurDir) {
            cleaned.push(component.as_os_str());
        }
    }
    if cleaned.as_os_str().is_empty() {
        path.to_string_lossy().to_string()
    } else {
        cleaned.to_string_lossy().to_string()
    }
}

#[derive(Debug, Eq, Ord, PartialEq, PartialOrd)]
struct DiscoveredPathIdentity(StdPathBuf);

fn discovered_path_identity(path: &str) -> DiscoveredPathIdentity {
    DiscoveredPathIdentity(std::fs::canonicalize(path).unwrap_or_else(|_| StdPathBuf::from(path)))
}

struct DiscoveredPath {
    root_index: usize,
    path: String,
    lang: Lang,
}

/// Discover supported source files under all `roots`, then sort and deduplicate
/// canonical path aliases. The returned path spelling is still the stable,
/// user-facing discovered path, so reports do not need a separate display map.
pub fn discover_unique_paths(roots: &[&Path], exclude: &[String]) -> Vec<(String, Lang)> {
    discover_source_inventory(roots, exclude).paths
}

pub fn discover_source_inventory(roots: &[&Path], exclude: &[String]) -> SourceInventory {
    let mut paths = Vec::new();
    let mut errors = Vec::new();
    for (root_index, root) in roots.iter().enumerate() {
        let inventory = discover_inventory(root, exclude);
        errors.extend(inventory.errors);
        paths.extend(
            inventory
                .paths
                .into_iter()
                .map(|(path, lang)| DiscoveredPath {
                    root_index,
                    path: clean_discovered_path(Path::new(&path)),
                    lang,
                }),
        );
    }
    // The parallel walk yields paths in nondeterministic order. First choose the
    // user-facing spelling from the earliest explicit root that discovered a
    // physical path; then sort those representatives by path so `FileId`s remain
    // stable across runs and machines.
    paths.sort_unstable_by(|a, b| {
        a.root_index
            .cmp(&b.root_index)
            .then_with(|| a.path.cmp(&b.path))
    });
    let mut seen = BTreeSet::new();
    paths.retain(|entry| seen.insert(discovered_path_identity(&entry.path)));
    let mut paths = paths
        .into_iter()
        .map(|entry| (entry.path, entry.lang))
        .collect::<Vec<_>>();
    paths.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    errors.sort();
    errors.dedup();
    SourceInventory { paths, errors }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn discovery_reach_follows_the_walk_rules() {
        let dir = std::env::temp_dir().join(format!("nose_reach_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for sub in ["src/deep", "build/gen", "keep"] {
            fs::create_dir_all(dir.join(sub)).unwrap();
        }
        fs::write(dir.join(".gitignore"), "build/\n*.gen.py\n!keep.gen.py\n").unwrap();
        for file in [
            "src/a.py",
            "src/a.gen.py",
            "src/keep.gen.py",
            "build/gen/b.py",
            "build/c.py",
        ] {
            fs::write(dir.join(file), "x = 1\n").unwrap();
        }
        let build = dir.join("build/gen");
        let exclude = ["src/deep".to_string()];
        let reaches = |roots: &[&Path], path: &str| {
            discovery_reaches(roots, &exclude, &BTreeSet::from([dir.join(path)]))
        };
        for (path, expected) in [
            ("src/a.py", true),
            ("src", true),
            ("src/a.gen.py", false),
            ("src/keep.gen.py", true),
            ("src/deep", false),
            ("src/deep/gone.py", false),
            ("src/gone.py", true),
            ("gone/gone.py", true),
            ("build", false),
            ("build/gen/b.py", false),
            ("build/gone/gone.py", false),
            ("../outside.py", true),
        ] {
            assert_eq!(reaches(&[&dir], path), expected, "{path}");
        }
        // An explicit root wins over the ignore rules above it, as in discovery.
        for path in ["build", "build/gen", "build/gen/b.py"] {
            assert!(reaches(&[&dir, &build], path), "{path}");
        }
        assert!(!reaches(&[&dir, &build], "build/c.py"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
