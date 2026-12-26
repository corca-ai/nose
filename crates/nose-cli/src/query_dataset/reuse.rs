//! Exact whole-result reuse for unchanged foreground queries.
//!
//! The stored layer is the ranked dataset *before* baselines, ignores, surface
//! policy and view terms. Those keep running on every invocation, so their
//! inputs cannot make an entry stale and all views share one entry.
use super::*;
use nose_il::SourceDiagnostic;

/// `(files, languages, skipped sources)`, the persisted part of [`QueryScope`].
type StoredScope = (usize, Vec<(String, usize)>, Vec<SourceDiagnostic>);

pub(super) fn build(
    args: &QueryArgs,
    refs: &[&std::path::Path],
    recovery_terms: &[String],
    settings: QuerySettings,
    semantic_packs: nose_semantics::SemanticPackSet,
) -> Result<QueryDataset> {
    let cache = cache::AnalysisCaptureCache::prepare("dataset", args, &settings, &semantic_packs);
    let Some(cache) = cache else {
        return analyze_foreground(args, refs, recovery_terms, settings, semantic_packs, None);
    };
    let stored = time_stage("query_reuse", || {
        let bytes = cache.load()?;
        Some((
            nose_detect::decode_ranked::<StoredScope>(&bytes)?,
            bytes.len(),
        ))
    });
    if std::env::var_os("NOSE_CACHE_STATS").is_some() {
        eprintln!("  [query-cache] hit={}", stored.is_some());
        if let Some((((files, ..), ..), read_bytes)) = &stored {
            // One entry served every file; the per-file layers were not consulted.
            eprintln!("  [cache] files={files} hits={files} misses=0 read_bytes={read_bytes} written_bytes=0");
        }
    }
    if let Some((((files, langs, skipped_sources), families, reinvented), _)) = stored {
        let opts = detection_options(settings.channels, settings.min_tokens, settings.min_lines)?;
        return Ok(QueryDataset {
            families,
            scope: QueryScope {
                files,
                capture_sources: None,
                skipped_sources,
                langs,
            },
            settings,
            semantic_packs,
            // Admission excludes external packs, so both registries are empty.
            semantic_pack_near_report: Default::default(),
            semantic_pack_external_exact_report: Default::default(),
            reinvented,
            opts,
        });
    }
    analyze_foreground(
        args,
        refs,
        recovery_terms,
        settings,
        semantic_packs,
        Some(&cache),
    )
}

/// Store a complete result inside the query's own cache run, before its commit
/// enforces the storage budget once for everything the run wrote.
pub(super) fn publish(
    cache: &cache::AnalysisCaptureCache,
    run: &cache::CacheRun,
    dataset: &QueryDataset,
) {
    // The encoder runs on another thread, so it borrows only what it stores.
    let QueryDataset {
        scope,
        families,
        reinvented,
        ..
    } = dataset;
    cache.store_in(run, scope.capture_sources, || {
        nose_detect::encode_ranked(
            &(scope.files, &scope.langs, &scope.skipped_sources),
            families,
            reinvented,
        )
    });
}

impl QueryDataset {
    /// Folding expanded a pair relation that was too large to store.
    pub(crate) fn needs_recompute(&self) -> bool {
        self.families.iter().any(|family| {
            family
                .accepted_coverage
                .iter()
                .any(|coverage| coverage.edges.expanded_certificate())
        })
    }

    pub(crate) fn recompute(
        self,
        args: &QueryArgs,
        refs: &[&std::path::Path],
        recovery_terms: &[String],
    ) -> Result<Self> {
        build_query_dataset_with_settings(
            args,
            refs,
            recovery_terms,
            self.settings,
            self.semantic_packs,
        )
    }
}
