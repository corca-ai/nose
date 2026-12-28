use crate::cache::AnalysisCaptureCache;
use crate::cli_args::QueryArgs;
use crate::path_utils::paths_as_refs;
use crate::query_dataset::{
    build_query_dataset_with_settings, resolve_query_settings, QuerySettings,
};
use crate::query_options::{ReportFormat, QUERY_DEFAULT_MODES};
use anyhow::{ensure, Context, Result};
use nose_detect::regions::evolution::{AnalysisSnapshot, FamilyObservation};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;

const MAX_BYTES: u64 = 128 * 1024 * 1024;

pub(super) fn input(path: &Path, side: &str) -> Result<(std::path::PathBuf, AnalysisSnapshot)> {
    let resolved = std::fs::canonicalize(path).with_context(|| {
        format!(
            "opening {side} {}; provide an existing --save-analysis artifact",
            path.display()
        )
    })?;
    let snapshot =
        read(&resolved).with_context(|| format!("reading {side} {}", resolved.display()))?;
    Ok((resolved, snapshot))
}

pub(super) fn read(path: &Path) -> Result<AnalysisSnapshot> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .with_context(|| format!("opening analysis {}", path.display()))?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= MAX_BYTES, "analysis exceeds 128 MiB");
    let snapshot: AnalysisSnapshot = serde_json::from_slice(&bytes).context(
        "expected --save-analysis artifact (nose.analysis/v1); dashboard, baseline and region snapshots are not complete family analyses")?;
    snapshot.validate().map_err(anyhow::Error::msg)?;
    Ok(snapshot)
}

pub(crate) fn capture(args: &QueryArgs, path: &Path) -> Result<()> {
    ensure!(
        !path.exists(),
        "analysis output already exists: {}; choose a new file",
        path.display()
    );
    let (settings, packs) = resolve_query_settings(args, QUERY_DEFAULT_MODES)?;
    let cache = AnalysisCaptureCache::prepare(args, &settings, &packs);
    let cached = crate::timing::time_stage("capture_cache", || {
        let bytes = cache.as_ref()?.load()?;
        if bytes.len() as u64 > MAX_BYTES {
            return None;
        }
        let snapshot: AnalysisSnapshot = serde_json::from_slice(&bytes).ok()?;
        snapshot.validate().ok()?;
        Some((snapshot, bytes))
    });
    if std::env::var_os("NOSE_CACHE_STATS").is_some() {
        eprintln!("  [capture-cache] hit={}", cached.is_some());
    }
    let (snapshot, bytes) = match cached {
        Some(cached) => cached,
        None => fresh_capture(args, settings, packs, cache.as_ref())?,
    };
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .with_context(|| format!("creating analysis output {}", path.display()))?;
    if let Err(e) = file.write_all(&bytes) {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(e.into());
    }
    let path = std::fs::canonicalize(path)?;
    let next = super::navigation::command(&path, &path, 100_000, &[], args.format);
    if args.format == ReportFormat::Json {
        println!(
            "{}",
            serde_json::json!({"schema":"nose.analysis-capture/v1", "file":path,
            "families":snapshot.families.len(), "complete":coverage(&snapshot)["complete"],
            "population":snapshot.population, "coverage":coverage(&snapshot), "next":[next],
            "family_lookup":{"term":"id=ID", "meaning":"Append the original live family ID to reopen its captured observations."},
            "actions":[{"label":"Explore this capture", "command":next}]})
        );
    } else {
        println!(
            "Saved {} admitted code families to {}.",
            snapshot.families.len(),
            path.display()
        );
        super::render::coverage("Capture", &coverage(&snapshot));
        println!(
            "All admitted surfaces and folded overlaps included; reviews and source bodies are not stored.
next: {next}
Append id=ID using a live family ID to reopen its captured observations.
To record your first decision, follow that observation's change=ID command, then the Record your decision instructions. No second capture is needed.
Explore this capture; supply a later --after capture to inspect changes."
        );
    }
    Ok(())
}

fn fresh_capture(
    args: &QueryArgs,
    settings: QuerySettings,
    packs: nose_semantics::SemanticPackSet,
    cache: Option<&AnalysisCaptureCache>,
) -> Result<(AnalysisSnapshot, Vec<u8>)> {
    let dataset =
        build_query_dataset_with_settings(args, &paths_as_refs(&args.paths), &[], settings, packs)?;
    let profile = profile(&dataset)?;
    let mut family_handles: BTreeMap<_, Vec<_>> = BTreeMap::new();
    let mut families: Vec<_> = dataset
        .families
        .iter()
        .map(|family| {
            let observation = FamilyObservation::capture(family);
            family_handles
                .entry(crate::baseline::family_id(family))
                .or_default()
                .push(observation.id);
            observation
        })
        .collect();
    for targets in family_handles.values_mut() {
        targets.sort();
        targets.dedup();
    }
    families.sort_by_key(|f| f.id);
    families.dedup_by_key(|f| f.id);
    let mut roots: Vec<_> = args
        .paths
        .iter()
        .map(|p| {
            crate::path_utils::absolute_lexical(p)
                .map(|p| p.to_string_lossy().into_owned())
                .context("resolving captured root path")
        })
        .collect::<Result<_>>()?;
    roots.sort();
    roots.dedup();
    let mut source_diagnostics = dataset.scope.skipped_sources.clone();
    source_diagnostics.sort_by(|a, b| (&a.path, &a.reason).cmp(&(&b.path, &b.reason)));
    let snapshot = AnalysisSnapshot {
        schema: "nose.analysis/v1".into(),
        profile,
        roots,
        path_base: std::env::current_dir()?.to_string_lossy().into_owned(),
        scanned_files: dataset.scope.files,
        skipped_sources: source_diagnostics.len(),
        source_diagnostics: Some(source_diagnostics),
        population: "admitted-query-families".into(),
        complete: dataset.scope.skipped_sources.is_empty(),
        families,
        family_handles,
    };
    snapshot.validate().map_err(anyhow::Error::msg)?;
    let bytes = serde_json::to_vec(&snapshot)?;
    ensure!(
        bytes.len() as u64 <= MAX_BYTES,
        "analysis exceeds 128 MiB; narrow the analysis roots"
    );
    if let Some(cache) = cache {
        crate::timing::time_stage("capture_store", || {
            cache.store(dataset.scope.capture_sources, &bytes)
        });
    }
    Ok((snapshot, bytes))
}

fn profile(dataset: &crate::query_dataset::QueryDataset) -> Result<BTreeMap<String, String>> {
    let s = &dataset.settings;
    let channels = s.channels;
    let mut exclude = s.exclude.clone();
    exclude.sort();
    exclude.dedup();
    Ok(BTreeMap::from([
        (
            "inline-suppression".into(),
            s.inline_suppression.as_str().into(),
        ),
        (
            "engine".into(),
            format!("nose/{}/analysis-v1", env!("CARGO_PKG_VERSION")),
        ),
        (
            "channels".into(),
            format!(
                "syntax={},semantic={},near={},abstraction={},threshold={}",
                channels.syntax,
                channels.semantic,
                channels.near,
                channels.abstraction,
                channels.threshold()
            ),
        ),
        ("min-lines".into(), s.min_lines.to_string()),
        ("min-size".into(), s.min_tokens.to_string()),
        ("min-members".into(), s.min_members.to_string()),
        ("min-value".into(), s.min_value.to_string()),
        ("exclude".into(), serde_json::to_string(&exclude)?),
        (
            "semantic-packs".into(),
            crate::cache::semantic_pack_digest(&dataset.semantic_packs).hex(),
        ),
        (
            "pack-lock".into(),
            dataset
                .semantic_packs
                .project_lock()
                .map(|l| l.decision_digest().to_string())
                .unwrap_or_default(),
        ),
        (
            "discovery".into(),
            "frontend-gitignore/supported-sources; source changes require a new capture".into(),
        ),
    ]))
}

pub(super) fn coverage(snapshot: &AnalysisSnapshot) -> serde_json::Value {
    let missing: Vec<_> = snapshot.families.iter().flat_map(|f| &f.members)
        .filter(|m| m.source.is_none() || m.content_key.is_none())
        .map(|m| serde_json::json!({"file":m.file,"start_line":m.start_line,"end_line":m.end_line,
            "source_address_available":m.source.is_some(),"content_key_available":m.content_key.is_some()}))
        .collect();
    let population_complete = snapshot.complete && snapshot.skipped_sources == 0;
    serde_json::json!({
        "complete":population_complete && missing.is_empty(),
        "population_complete":population_complete,
        "source_evidence_complete":missing.is_empty(),
        "scanned_files":snapshot.scanned_files,
        "skipped_sources":snapshot.skipped_sources,
        "members_without_source":missing.len(),
        "unavailable_members":missing,
        "diagnostics_status":if snapshot.source_diagnostics.is_some() { "recorded" } else { "not-recorded" },
        "diagnostics":snapshot.source_diagnostics,
    })
}
