use crate::path_utils::absolute_lexical;
use anyhow::{Context, Result};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

pub(super) struct PathMatcher {
    matcher: Gitignore,
    resolver: Rc<PathResolver>,
}

/// Resolves each reported file once for all entries of one ignore set.
///
/// The results include symlink targets, so they must not outlive the set. Each
/// analysis, including each watch revision, loads its own set.
pub(super) struct PathResolver {
    cwd: PathBuf,
    base: PathBuf,
    canonical_base: Option<PathBuf>,
    files: RefCell<HashMap<String, Rc<ResolvedPath>>>,
}

struct ResolvedPath {
    absolute: PathBuf,
    /// The path relative to each supported lexical base, without duplicates.
    relative: Vec<PathBuf>,
    /// The symlink-resolved relative path, if it differs from every lexical one.
    canonical: OnceCell<Option<PathBuf>>,
}

impl PathMatcher {
    /// The first entry with paths creates `resolver`; later entries share it.
    pub(super) fn new(
        index: usize,
        patterns: &[String],
        base: &Path,
        resolver: &mut Option<Rc<PathResolver>>,
    ) -> Result<Option<Self>> {
        if patterns.is_empty() {
            return Ok(None);
        }
        let mut builder = GitignoreBuilder::new(".");
        builder.allow_unclosed_class(false);
        for pattern in patterns {
            let pattern = pattern.trim();
            if pattern.is_empty() {
                anyhow::bail!("ignores[{index}].paths contains an empty pattern");
            }
            if pattern.starts_with('!') {
                anyhow::bail!(
                    "ignores[{index}].paths does not support negative pattern {pattern:?}"
                );
            }
            builder
                .add_line(None, pattern)
                .with_context(|| format!("ignores[{index}].paths has invalid glob {pattern:?}"))?;
        }
        let matcher = builder
            .build()
            .with_context(|| format!("building path matcher for ignores[{index}]"))?;
        let resolver = match resolver {
            Some(resolver) => resolver,
            None => resolver.insert(Rc::new(PathResolver::new(base)?)),
        };
        Ok(Some(Self {
            matcher,
            resolver: Rc::clone(resolver),
        }))
    }

    pub(super) fn matches(&self, file: &str) -> bool {
        let Some(path) = self.resolver.resolve(file) else {
            return false;
        };
        path.relative.iter().any(|path| self.matches_path(path))
            || self.matcher.matched(&path.absolute, false).is_ignore()
            || self
                .resolver
                .canonical(file, &path)
                .is_some_and(|path| self.matches_path(path))
    }

    fn matches_path(&self, path: &Path) -> bool {
        self.matcher
            .matched_path_or_any_parents(path, false)
            .is_ignore()
    }
}

impl PathResolver {
    fn new(base: &Path) -> Result<Self> {
        Ok(Self {
            cwd: absolute_lexical(Path::new(".")).context("resolving ignore working directory")?,
            base: absolute_lexical(base).context("resolving ignore file directory")?,
            canonical_base: base.canonicalize().ok(),
            files: RefCell::default(),
        })
    }

    fn resolve(&self, file: &str) -> Option<Rc<ResolvedPath>> {
        if let Some(path) = self.files.borrow().get(file) {
            return Some(Rc::clone(path));
        }
        let absolute = absolute_lexical(&self.cwd.join(file))?;
        // Keep both supported relative bases, regardless of how a location was displayed.
        let mut relative: Vec<_> = [&self.cwd, &self.base]
            .iter()
            .filter_map(|base| absolute.strip_prefix(base).ok())
            .map(Path::to_path_buf)
            .collect();
        relative.dedup();
        let path = Rc::new(ResolvedPath {
            absolute,
            relative,
            canonical: OnceCell::new(),
        });
        self.files
            .borrow_mut()
            .insert(file.to_string(), Rc::clone(&path));
        Some(path)
    }

    // Source discovery can canonicalize an explicitly supplied symlink root.
    fn canonical<'a>(&self, file: &str, path: &'a ResolvedPath) -> Option<&'a Path> {
        path.canonical
            .get_or_init(|| {
                let base = self.canonical_base.as_ref()?;
                let canonical = Path::new(file).canonicalize().ok()?;
                let relative = canonical.strip_prefix(base).ok()?.to_path_buf();
                (!path.relative.contains(&relative)).then_some(relative)
            })
            .as_deref()
    }
}
