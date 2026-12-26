//! Corpus discovery, lowering, and cross-file resolution.
//!
//! Single-buffer language dispatch stays at the crate facade. This module owns
//! the file-system and parallel-orchestration boundary that turns those lowered
//! buffers into a resolved corpus.

use crate::{
    embedded, lower_source_with_policy, module_imports, source_artifacts, swift_cross_file_shadows,
    InlineSuppression,
};
use nose_il::{Corpus, FileId, Il, Interner, Lang};
use rayon::prelude::*;
use std::path::Path;

/// Whether a discovered source buffer should enter the analysis corpus. Cache
/// loaders use the same generated/binary artifact gate as the uncached path so
/// an artifact never becomes analyzable merely because it was cached.
pub fn source_is_analyzable(path: &Path, lang: Lang, source: &[u8]) -> bool {
    source_skip_reason(path, lang, source).is_none()
}

/// Explain a deliberately excluded source artifact.
pub fn source_skip_reason(path: &Path, lang: Lang, source: &[u8]) -> Option<&'static str> {
    source_artifacts::skip_reason(path, lang, source)
}

/// Lower every analyzable region of a file into separate [`Il`]s. For most languages
/// this is one `Il` (delegating to [`crate::lower_source`]); for `<script>`/`<style>`-bearing
/// containers (Vue/Svelte/HTML) it is one per embedded region (JS/TS for `<script>`, CSS
/// for `<style>`), all sharing the container's [`FileId`] and path.
pub fn lower_source_regions(
    file: FileId,
    path: &str,
    src: &[u8],
    lang: Lang,
    interner: &Interner,
) -> Vec<Il> {
    try_lower_source_regions(file, path, src, lang, interner).unwrap_or_default()
}

/// Fallible region lowering for callers that must not report incomplete analysis.
pub fn try_lower_source_regions(
    file: FileId,
    path: &str,
    src: &[u8],
    lang: Lang,
    interner: &Interner,
) -> anyhow::Result<Vec<Il>> {
    try_lower_source_regions_with_policy(
        file,
        path,
        src,
        lang,
        interner,
        InlineSuppression::Respect,
    )
}

/// Fallible region lowering with an explicit source-unit admission policy.
pub fn try_lower_source_regions_with_policy(
    file: FileId,
    path: &str,
    src: &[u8],
    lang: Lang,
    interner: &Interner,
    policy: InlineSuppression,
) -> anyhow::Result<Vec<Il>> {
    let mut regions = match lang {
        Lang::Vue | Lang::Svelte | Lang::Html => {
            let readable = crate::without_mark(src, lang);
            embedded::lower_regions(file, path, &readable, lang, interner, policy)
        }
        _ => {
            return lower_source_with_policy(file, path, src, lang, interner, policy)
                .map(|il| vec![il])
        }
    }?;
    let source = std::sync::Arc::new(nose_il::SourceDocument::new(src.to_vec()));
    for il in &mut regions {
        il.source = Some(source.clone());
    }
    Ok(regions)
}

/// Discover, read, and lower every supported file under `root`, in parallel.
/// Discovery/read failures are retained in `Corpus::source_errors`; command
/// callers must require `Corpus::ensure_complete` before reporting success.
/// Each surviving [`Il`] carries a
/// unique [`FileId`] and its own path in `meta`.
pub fn lower_corpus(root: &Path) -> Corpus {
    lower_corpus_many(std::slice::from_ref(&root))
}

/// Like [`lower_corpus`] but discovers across several roots into one corpus.
pub fn lower_corpus_many(roots: &[&Path]) -> Corpus {
    lower_corpus_filtered(roots, &[])
}

/// Like [`lower_corpus_many`] but applies gitignore-syntax `exclude` globs.
pub fn lower_corpus_filtered(roots: &[&Path], exclude: &[String]) -> Corpus {
    lower_corpus_filtered_with_policy(roots, exclude, InlineSuppression::Respect)
}

/// Lower an admitted corpus with the same policy for every source region.
pub fn lower_corpus_filtered_with_policy(
    roots: &[&Path],
    exclude: &[String],
    policy: InlineSuppression,
) -> Corpus {
    let mut corpus = lower_corpus_raw_with_policy(roots, exclude, policy);
    resolve_corpus(&mut corpus);
    corpus
}

/// Discover, read, parse, and lower a corpus without corpus-wide semantic
/// resolution. This is the portable raw-IL stage boundary used by the layered
/// cache; ordinary callers should prefer [`lower_corpus_filtered`].
pub fn lower_corpus_raw_filtered(roots: &[&Path], exclude: &[String]) -> Corpus {
    lower_corpus_raw_with_policy(roots, exclude, InlineSuppression::Respect)
}

fn lower_corpus_raw_with_policy(
    roots: &[&Path],
    exclude: &[String],
    policy: InlineSuppression,
) -> Corpus {
    let timing = std::env::var_os("NOSE_TIME").is_some();
    let started = std::time::Instant::now();

    let interner = Interner::new();
    let inventory = crate::discover_source_inventory(roots, exclude);
    let paths = inventory.paths;
    let mut source_errors = inventory.errors;
    if timing {
        eprintln!(
            "  [time] {:<12} {:>7.1}ms  ({} files)",
            "discover",
            started.elapsed().as_secs_f64() * 1e3,
            paths.len()
        );
    }

    let started = std::time::Instant::now();
    // An embedded container lowers to several region ILs. Rayon's indexed
    // `flat_map` preserves path order, keeping FileIds deterministic.
    let results: Vec<_> = paths
        .par_iter()
        .enumerate()
        .map(|(index, (path, lang))| match std::fs::read(path) {
            Ok(source) => match source_skip_reason(Path::new(path), *lang, &source) {
                Some(reason) => Ok((
                    Vec::new(),
                    Some(nose_il::SourceDiagnostic {
                        path: path.clone(),
                        reason: reason.into(),
                    }),
                )),
                None => try_lower_source_regions_with_policy(
                    FileId(index as u32),
                    path,
                    &source,
                    *lang,
                    &interner,
                    policy,
                )
                .map(|regions| (regions, None))
                .map_err(|error| format!("lowering source {path}: {error}")),
            },
            Err(error) => Err(format!("reading source {path}: {error}")),
        })
        .collect();
    if timing {
        eprintln!(
            "  [time] {:<12} {:>7.1}ms  (read+parse+lower, parallel)",
            "parse+lower",
            started.elapsed().as_secs_f64() * 1e3
        );
    }

    let mut files = Vec::new();
    let mut skipped_sources = Vec::new();
    for result in results {
        match result {
            Ok((regions, skipped)) => {
                files.extend(regions);
                skipped_sources.extend(skipped);
            }
            Err(error) => source_errors.push(error),
        }
    }
    let mut corpus = Corpus::new(interner, files);
    corpus.source_errors = source_errors;
    corpus.skipped_sources = skipped_sources;
    corpus.discovered = paths.into_iter().map(|(path, _)| path).collect();
    corpus
}

/// Apply every corpus-wide frontend resolver to a raw corpus in place.
pub fn resolve_corpus(corpus: &mut Corpus) {
    let targets = vec![true; corpus.files.len()];
    resolve_corpus_affected(corpus, &targets);
}

/// Resolve only selected raw IL regions while reading dependency facts from the
/// complete raw corpus.
pub fn resolve_corpus_affected(corpus: &mut Corpus, targets: &[bool]) {
    assert_eq!(corpus.files.len(), targets.len());
    let started = std::time::Instant::now();
    module_imports::resolve_imported_immutable_bindings_affected(
        &mut corpus.files,
        &corpus.interner,
        targets,
    );
    swift_cross_file_shadows::close_shadowed_stdlib_apis_affected(
        &mut corpus.files,
        &corpus.interner,
        targets,
    );
    log_resolution_timing(started, "corpus import facts");
}

/// Raw-corpus dependency analysis retained for later selective resolution.
pub struct PreparedCorpusResolution {
    pub summary: module_imports::ResolutionDependencySummary,
    imports: module_imports::PreparedImportResolution,
}

pub fn prepare_corpus_resolution(corpus: &Corpus) -> PreparedCorpusResolution {
    let imports = module_imports::prepare_import_resolution(&corpus.files, &corpus.interner);
    let summary =
        module_imports::dependency_summary_prepared(&corpus.files, &corpus.interner, &imports);
    PreparedCorpusResolution { summary, imports }
}

pub fn resolve_corpus_prepared(
    corpus: &mut Corpus,
    targets: &[bool],
    prepared: PreparedCorpusResolution,
) -> module_imports::ResolutionDependencySummary {
    assert_eq!(corpus.files.len(), targets.len());
    let started = std::time::Instant::now();
    module_imports::apply_import_resolution(
        &mut corpus.files,
        &corpus.interner,
        targets,
        prepared.imports,
    );
    swift_cross_file_shadows::close_shadowed_stdlib_apis_affected(
        &mut corpus.files,
        &corpus.interner,
        targets,
    );
    log_resolution_timing(started, "prepared corpus import facts");
    prepared.summary
}

fn log_resolution_timing(started: std::time::Instant, detail: &str) {
    if std::env::var_os("NOSE_TIME").is_some() {
        eprintln!(
            "  [time] {:<12} {:>7.1}ms  ({detail})",
            "import-resolve",
            started.elapsed().as_secs_f64() * 1e3
        );
    }
}
