//! Path conventions (`tests/`, `vendor/`, `/build/`, …) describe the analyzed tree. The
//! directories *above* it — a CI checkout under `/build/`, a `TMPDIR` under `tests/` — say
//! nothing about the code, yet an absolute path carries them into every classification.
//! Classify with that ambient prefix replaced by a neutral token, then restore the path.

use crate::path_utils::{map_loc_paths, relative_to_cwd};
use crate::query_dataset::RetainedNormalizedCorpus;
use nose_detect::{RefactorFamily, Report};
use std::path::{is_separator, Path, PathBuf};

/// Ambient directory prefixes of the analyzed roots, sorted and without nesting.
#[derive(Clone, Default)]
pub(crate) struct AmbientPaths {
    prefixes: Vec<String>,
}

impl AmbientPaths {
    /// Relative roots are already spelled without their surroundings. An absolute root is
    /// read from the working directory when it lies below it, else from the root itself.
    pub(crate) fn of_roots(roots: &[PathBuf]) -> Self {
        Self::of_roots_from(roots, std::env::current_dir().ok().as_deref())
    }

    fn of_roots_from(roots: &[PathBuf], cwd: Option<&Path>) -> Self {
        let mut prefixes = Vec::new();
        for root in roots.iter().filter(|root| root.is_absolute()) {
            if let Some(cwd) = cwd.filter(|cwd| relative_to_cwd(root, cwd).is_some()) {
                prefixes.push(cwd.to_path_buf());
                continue;
            }
            let dir = match root.parent() {
                Some(parent) if root.is_file() => parent,
                _ => root,
            };
            prefixes.push(dir.to_path_buf());
            // Reports spell every path below the working directory without it, even `/`.
            prefixes.extend(cwd.and_then(|cwd| Some(dir.strip_prefix(cwd).ok()?.to_path_buf())));
        }
        Self::new(prefixes.iter().map(PathBuf::as_path))
    }

    pub(crate) fn new<'a>(prefixes: impl IntoIterator<Item = &'a Path>) -> Self {
        let mut prefixes = prefixes
            .into_iter()
            .filter(|prefix| !prefix.as_os_str().is_empty())
            .map(|prefix| {
                let prefix = prefix.to_string_lossy();
                prefix.trim_end_matches(is_separator).to_string()
            })
            .collect::<Vec<_>>();
        prefixes.sort();
        prefixes.dedup_by(|inner, outer| below(inner, outer).is_some() || inner == outer);
        Self { prefixes }
    }

    /// The path with its ambient prefix replaced by a token. A NUL cannot occur in a real
    /// path, so the token never collides, matches no convention and can be undone; it keeps
    /// the leading `/` so absolute paths still sort where they did.
    pub(crate) fn mask(&self, file: &str) -> Option<String> {
        if file.starts_with("/\0") {
            return None;
        }
        self.prefixes
            .iter()
            .enumerate()
            .find_map(|(index, prefix)| {
                below(file, prefix).map(|rest| format!("/\0{index:04}{rest}"))
            })
    }

    pub(crate) fn unmask(&self, file: &str) -> Option<String> {
        let token = file.strip_prefix("/\0")?;
        let prefix = self.prefixes.get(token.get(..4)?.parse::<usize>().ok()?)?;
        Some(format!("{prefix}{}", &token[4..]))
    }

    /// Neutral paths for unit extraction, which also gates on path conventions.
    pub(crate) fn mask_corpus(&self, corpus: &mut nose_il::Corpus) {
        for il in &mut corpus.files {
            if let Some(path) = self.mask(&il.meta.path) {
                il.edit().meta.path = path;
            }
        }
    }

    pub(crate) fn unmask_retained(&self, retained: &mut RetainedNormalizedCorpus) {
        for il in &mut retained.corpus.files {
            if let Some(path) = self.unmask(&il.meta.path) {
                il.edit().meta.path = path;
            }
        }
        let safety = retained.exact_safety.iter_mut().map(|unit| &mut unit.path);
        let contexts = retained.value_contexts.iter_mut().map(|(path, _)| path);
        for file in safety.chain(contexts) {
            if let Some(path) = self.unmask(file) {
                *file = path;
            }
        }
    }

    /// `rank_families`, which drops and scores by path convention, on neutral paths. `keep`
    /// sees those paths too, so it may use conventions as well.
    pub(crate) fn rank_families(
        &self,
        report: &mut Report,
        keep: impl Fn(&RefactorFamily) -> bool,
    ) -> Vec<RefactorFamily> {
        self.rank(report, nose_detect::rank_families, keep)
    }

    /// The same for `rank_families_with_covered`.
    pub(crate) fn rank_families_with_covered(&self, report: &mut Report) -> Vec<RefactorFamily> {
        self.rank(report, nose_detect::rank_families_with_covered, |_| true)
    }

    fn rank(
        &self,
        report: &mut Report,
        rank: fn(&Report) -> Vec<RefactorFamily>,
        keep: impl Fn(&RefactorFamily) -> bool,
    ) -> Vec<RefactorFamily> {
        for group in &mut report.groups {
            for loc in &mut group.members {
                map_loc_paths(loc, |file| self.mask(file));
            }
        }
        let mut families = rank(report);
        families.retain(keep);
        for family in &mut families {
            let sites = family
                .accepted_coverage
                .iter_mut()
                .flat_map(|obligation| &mut obligation.sites);
            for loc in family.locations.iter_mut().chain(sites) {
                map_loc_paths(loc, |file| self.unmask(file));
            }
        }
        for helper in &mut report.reinvented {
            for file in [&mut helper.helper_file, &mut helper.container_file] {
                if let Some(path) = self.unmask(file) {
                    *file = path;
                }
            }
        }
        families
    }

    /// The surface the ranked family belongs on when its paths carry ambient directories.
    /// `None` when the displayed paths already give the right answer.
    pub(crate) fn recommended_surface(&self, family: &RefactorFamily) -> Option<&'static str> {
        family
            .locations
            .iter()
            .any(|loc| self.mask(&loc.file).is_some())
            .then(|| {
                let mut family = family.clone();
                for loc in &mut family.locations {
                    map_loc_paths(loc, |file| self.mask(file));
                }
                family.recommended_surface()
            })
    }
}

/// The part of `file` below directory `prefix`, starting with the separator.
fn below<'a>(file: &'a str, prefix: &str) -> Option<&'a str> {
    file.strip_prefix(prefix)
        .filter(|rest| rest.starts_with(is_separator))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masking_hides_only_the_ambient_prefix_and_is_reversible() {
        let ambient = AmbientPaths::new(
            ["/ci/build/app/", "/ci/build/app/src", "/ci/tests/lib"].map(Path::new),
        );
        for (file, visible) in [
            ("/ci/build/app/src/a.py", "/src/a.py"),
            ("/ci/build/app/tests/build/한글.py", "/tests/build/한글.py"),
            ("/ci/tests/lib/a.py", "/a.py"),
        ] {
            let masked = ambient.mask(file).expect(file);
            assert!(masked.ends_with(visible), "{masked:?}");
            assert!(!masked.contains("ci"), "{masked:?}");
            assert_eq!(ambient.unmask(&masked).as_deref(), Some(file));
            assert_eq!(ambient.mask(&masked), None, "masking twice is a no-op");
        }
        for file in ["src/a.py", "../ci/build/app/a.py", "/ci/build/app-two/a.py"] {
            assert_eq!(ambient.mask(file), None, "{file}");
            assert_eq!(ambient.unmask(file), None, "{file}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn absolute_roots_are_read_from_the_working_directory_or_the_root() {
        let visible = |root: &str, cwd: &str, file: &str| {
            AmbientPaths::of_roots_from(&[root.into()], Some(Path::new(cwd)))
                .mask(file)
                .map(|masked| masked[6..].to_string())
        };
        let file = "/w/build/tests/app/a.py";
        for (root, cwd, file, expected) in [
            (
                "/w/build/tests/app",
                "/w/build",
                file,
                Some("/tests/app/a.py"),
            ),
            ("/w/build/tests/app", "/elsewhere", file, Some("/a.py")),
            // `/` as the working directory (containers) says nothing about the tree.
            ("/w/build/tests/app", "/", file, Some("/a.py")),
            ("/w/build/tests/app", "/", &file[1..], Some("/a.py")),
            ("../build/app", "/w/x", "../build/app/a.py", None),
        ] {
            assert_eq!(
                visible(root, cwd, file).as_deref(),
                expected,
                "{root} from {cwd}"
            );
        }
    }
}
