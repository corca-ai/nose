use super::digest::ContentDigest;
use super::portable_il;
use super::store::{ArtifactKey, ArtifactStage, LayeredCas};
use super::{CacheRun, CachedSourceFile};
use inventory::LogicalRoots;
use nose_il::{Corpus, FileId, Il, Interner, Lang};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::Path;

mod inventory;

const SOURCE_SNAPSHOT_SCHEMA: u32 = 1;
const RAW_IL_SCHEMA: u32 = 15;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum SourceIdentityKind {
    GitBlob,
    ContentSha256,
}

pub(super) struct RawRegion {
    pub(super) il: Il,
    pub(super) raw_digest: ContentDigest,
    pub(super) raw_hit: bool,
    pub(super) source_kind: SourceIdentityKind,
    pub(super) logical_path: String,
    pub(super) source_path: String,
    pub(super) source_digest: ContentDigest,
}

pub(super) struct RawCorpus {
    pub(super) inline_suppression: nose_frontend::InlineSuppression,
    pub(super) corpus: Corpus,
    pub(super) regions: Vec<RawRegionMetadata>,
    pub(super) discovery_digest: ContentDigest,
    pub(super) global_line_statistics_digest: ContentDigest,
    pub(super) workspace_digest: ContentDigest,
    pub(super) source_hits: usize,
    pub(super) source_misses: usize,
    pub(super) source_files: Vec<CachedSourceFile>,
}

pub(super) struct RawRegionMetadata {
    pub(super) raw_digest: ContentDigest,
    pub(super) raw_hit: bool,
    pub(super) source_kind: SourceIdentityKind,
    pub(super) logical_path: String,
    pub(super) region_id: String,
    pub(super) source_path: String,
    pub(super) source_digest: ContentDigest,
}

#[derive(Serialize, Deserialize)]
struct PortableRawBundle {
    schema: u32,
    regions: Vec<Vec<u8>>,
}

struct SourceResult {
    regions: Vec<RawRegion>,
    source_digest: Option<ContentDigest>,
    source_kind: Option<SourceIdentityKind>,
    logical_path: String,
    lang: Lang,
    snapshot_hit: bool,
    error: Option<String>,
    skip_reason: Option<String>,
    consulted: Vec<String>,
}

struct SourceLoad<'a> {
    policy: nose_frontend::InlineSuppression,
    index: usize,
    path: &'a str,
    lang: Lang,
    logical_path: String,
    cas: &'a LayeredCas,
    interner: &'a Interner,
}

struct SourceSnapshot {
    digest: ContentDigest,
    kind: SourceIdentityKind,
    bytes: Vec<u8>,
    skip_reason: Option<String>,
    consulted: Vec<String>,
}

impl SourceResult {
    fn unreadable(request: &SourceLoad<'_>, snapshot_hit: bool) -> Self {
        Self {
            regions: Vec::new(),
            source_digest: None,
            source_kind: None,
            logical_path: request.logical_path.clone(),
            lang: request.lang,
            snapshot_hit,
            error: None,
            skip_reason: None,
            consulted: Vec::new(),
        }
    }

    fn from_lowered(
        request: &SourceLoad<'_>,
        snapshot: &SourceSnapshot,
        lowered: Vec<Il>,
        raw_hit: bool,
        snapshot_hit: bool,
    ) -> Self {
        Self {
            regions: lowered
                .into_iter()
                .map(|il| RawRegion {
                    raw_digest: portable_il::semantic_digest(&il, request.interner),
                    il,
                    raw_hit,
                    source_kind: snapshot.kind,
                    logical_path: request.logical_path.clone(),
                    source_path: request.path.to_owned(),
                    source_digest: snapshot.digest,
                })
                .collect(),
            source_digest: Some(snapshot.digest),
            source_kind: Some(snapshot.kind),
            logical_path: request.logical_path.clone(),
            lang: request.lang,
            snapshot_hit,
            error: None,
            skip_reason: snapshot.skip_reason.clone(),
            consulted: snapshot.consulted.clone(),
        }
    }
}

pub(super) fn build_raw_corpus_cached(
    roots: &[&Path],
    exclude: &[String],
    run: &CacheRun,
    policy: nose_frontend::InlineSuppression,
) -> RawCorpus {
    let paths = crate::timing::time_stage("cache_discover", || {
        nose_frontend::discover_source_inventory(roots, exclude)
    });
    let mut source_errors = paths.errors;
    let paths = paths.paths;
    run.set_portable_il_enabled(paths.len() <= super::MAX_FOREGROUND_PORTABLE_IL_FILES);
    let logical_roots = LogicalRoots::new(roots);
    let cas = run.cas();
    let interner = Interner::new();
    let results = crate::timing::time_stage("cache_source", || {
        paths
            .par_iter()
            .enumerate()
            .map(|(index, (path, lang))| {
                load_source(SourceLoad {
                    policy,
                    index,
                    path,
                    lang: *lang,
                    logical_path: logical_roots.path(Path::new(path)),
                    cas: &cas,
                    interner: &interner,
                })
            })
            .collect::<Vec<_>>()
    });

    for ((path, _), result) in paths.iter().zip(&results) {
        if result.source_digest.is_none() {
            source_errors.push(
                result
                    .error
                    .clone()
                    .unwrap_or_else(|| format!("reading source {path}: source is unreadable")),
            );
        }
    }
    let source_hits = results.iter().filter(|result| result.snapshot_hit).count();
    let source_misses = results.len() - source_hits;
    let source_files = paths
        .iter()
        .zip(&results)
        .filter_map(|((path, _), result)| {
            result.source_digest.map(|digest| CachedSourceFile {
                path: path.clone(),
                logical_path: result.logical_path.clone(),
                digest: *digest.as_bytes(),
                lang: result.lang,
                skip_reason: result.skip_reason.clone(),
                consulted: result.consulted.clone(),
                source_kind: result
                    .source_kind
                    .expect("readable sources have an identity kind"),
            })
        })
        .collect::<Vec<_>>();
    let mut files = Vec::new();
    let mut regions = Vec::new();
    for result in results {
        for region in result.regions {
            regions.push(RawRegionMetadata {
                raw_digest: region.raw_digest,
                raw_hit: region.raw_hit,
                source_kind: region.source_kind,
                logical_path: region.logical_path,
                region_id: portable_il::region_identity(&region.il).hex(),
                source_path: region.source_path,
                source_digest: region.source_digest,
            });
            files.push(region.il);
        }
    }
    let mut corpus = Corpus::new(interner, files);
    corpus.source_errors = source_errors;
    corpus.skipped_sources = source_files
        .iter()
        .filter_map(|source| {
            source
                .skip_reason
                .as_ref()
                .map(|reason| nose_il::SourceDiagnostic {
                    path: source.path.clone(),
                    reason: reason.clone(),
                })
        })
        .collect();
    RawCorpus {
        inline_suppression: policy,
        corpus,
        regions,
        discovery_digest: discovery_digest(&source_files),
        global_line_statistics_digest: global_line_statistics_digest(&source_files),
        workspace_digest: workspace_digest(roots),
        source_hits,
        source_misses,
        source_files,
    }
}

pub(super) fn discovery_digest(sources: &[CachedSourceFile]) -> ContentDigest {
    let mut rows = sources
        .iter()
        .map(|source| {
            framed(&[
                source.logical_path.as_bytes(),
                source.lang.name().as_bytes(),
            ])
        })
        .collect::<Vec<_>>();
    rows.sort();
    let rows = rows.iter().map(Vec::as_slice).collect::<Vec<_>>();
    ContentDigest::derive(b"nose.discovery-membership.v1", &rows)
}

pub(super) fn global_line_statistics_digest(sources: &[CachedSourceFile]) -> ContentDigest {
    let mut rows = sources
        .iter()
        .map(|source| framed(&[source.logical_path.as_bytes(), &source.digest]))
        .collect::<Vec<_>>();
    rows.sort();
    let rows = rows.iter().map(Vec::as_slice).collect::<Vec<_>>();
    ContentDigest::derive(b"nose.corpus-global-line-statistics.v1", &rows)
}

/// Resolve exact source identities without parsing or restoring IL. This is the
/// admission check for the bounded warm-unit path; any unreadable source or
/// membership mismatch makes that path fall back to the full pipeline.
pub(super) fn discover_source_files(
    roots: &[&Path],
    exclude: &[String],
    policy: nose_frontend::InlineSuppression,
) -> Option<Vec<CachedSourceFile>> {
    let inventory = nose_frontend::discover_source_inventory(roots, exclude);
    if !inventory.errors.is_empty() {
        return None;
    }
    let paths = inventory.paths;
    let logical_roots = LogicalRoots::new(roots);
    paths
        .into_par_iter()
        .map(|(path, lang)| {
            let bytes = std::fs::read(&path).ok()?;
            let identity = analysis_identity(&path, lang, &bytes, policy);
            let skip_reason = nose_frontend::source_skip_reason(Path::new(&path), lang, &bytes)
                .map(str::to_owned);
            let source_kind = SourceIdentityKind::ContentSha256;
            Some(CachedSourceFile {
                logical_path: logical_roots.path(Path::new(&path)),
                path,
                digest: *identity.digest.as_bytes(),
                lang,
                source_kind,
                skip_reason,
                consulted: identity.consulted,
            })
        })
        .collect()
}

pub(super) fn workspace_digest(roots: &[&Path]) -> ContentDigest {
    let rows = roots
        .iter()
        .map(|root| {
            std::fs::canonicalize(root)
                .unwrap_or_else(|_| root.to_path_buf())
                .to_string_lossy()
                .into_owned()
        })
        .collect::<Vec<_>>();
    let rows = rows.iter().map(String::as_bytes).collect::<Vec<_>>();
    ContentDigest::derive(b"nose.workspace-state.v1", &rows)
}

fn load_source(request: SourceLoad<'_>) -> SourceResult {
    let Some(mut snapshot) = source_snapshot(&request) else {
        return SourceResult::unreadable(&request, false);
    };
    let snapshot_key = ArtifactKey::derive(
        ArtifactStage::SourceSnapshot,
        SOURCE_SNAPSHOT_SCHEMA,
        &[snapshot.digest.as_bytes()],
    );
    let snapshot_hit = request.cas.load(snapshot_key).is_some();
    let raw_key = ArtifactKey::derive(
        ArtifactStage::RawIl,
        RAW_IL_SCHEMA,
        &[snapshot.digest.as_bytes()],
    );
    if let Some(mut restored) = restore_raw_bundle(&request, raw_key) {
        let source = std::sync::Arc::new(nose_il::SourceDocument::new(std::mem::take(
            &mut snapshot.bytes,
        )));
        for il in &mut restored {
            il.source = Some(source.clone());
        }
        return SourceResult::from_lowered(&request, &snapshot, restored, true, snapshot_hit);
    }

    let source = std::mem::take(&mut snapshot.bytes);
    let lowered = if snapshot.skip_reason.is_none() {
        match nose_frontend::try_lower_source_regions_with_policy(
            FileId(request.index as u32),
            request.path,
            &source,
            request.lang,
            request.interner,
            request.policy,
        ) {
            Ok(regions) => regions,
            Err(error) => {
                let mut result = SourceResult::unreadable(&request, snapshot_hit);
                result.error = Some(format!("lowering source {}: {error}", request.path));
                return result;
            }
        }
    } else {
        Vec::new()
    };
    store_raw_bundle(&request, raw_key, snapshot_key, &lowered);
    SourceResult::from_lowered(&request, &snapshot, lowered, false, snapshot_hit)
}

fn source_snapshot(request: &SourceLoad<'_>) -> Option<SourceSnapshot> {
    let bytes = std::fs::read(request.path).ok()?;
    let identity = analysis_identity(request.path, request.lang, &bytes, request.policy);
    Some(SourceSnapshot {
        digest: identity.digest,
        consulted: identity.consulted,
        kind: SourceIdentityKind::ContentSha256,
        skip_reason: nose_frontend::source_skip_reason(
            Path::new(request.path),
            request.lang,
            &bytes,
        )
        .map(str::to_owned),
        bytes,
    })
}

/// Everything that lowering one source depends on.
pub(super) struct AnalysisIdentity {
    pub(super) digest: ContentDigest,
    /// Paths of the other files that lowering consults.
    pub(super) consulted: Vec<String>,
}

/// Bind the exact working bytes and path-dependent frontend profile. Reading the
/// working file also covers Git index flags, filters, and edits during discovery.
pub(super) fn analysis_identity(
    path: &str,
    lang: Lang,
    bytes: &[u8],
    policy: nose_frontend::InlineSuppression,
) -> AnalysisIdentity {
    let (consulted, texts): (Vec<_>, Vec<_>) = nose_frontend::consulted_files(path, lang, bytes)
        .into_iter()
        .map(|(path, text)| (path.to_string_lossy().into_owned(), text))
        .unzip();
    // A missing file differs from an empty one.
    let texts = texts
        .iter()
        .flat_map(|text| [text.is_some().to_string(), text.clone().unwrap_or_default()])
        .collect::<Vec<_>>();
    let texts = texts.iter().map(String::as_bytes).collect::<Vec<_>>();
    let extension = Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let digest = ContentDigest::derive(
        // Bind admission policy before raw-IL reuse, including unchanged sources.
        b"nose.source-analysis.v7",
        &[
            portable_il::source_digest(lang, bytes).as_bytes(),
            extension.as_bytes(),
            policy.as_str().as_bytes(),
            &framed(&texts),
        ],
    );
    AnalysisIdentity { digest, consulted }
}

fn restore_raw_bundle(request: &SourceLoad<'_>, raw_key: ArtifactKey) -> Option<Vec<Il>> {
    let entry = request.cas.load(raw_key)?;
    let bundle = rmp_serde::from_slice::<PortableRawBundle>(&entry.payload).ok()?;
    (bundle.schema == RAW_IL_SCHEMA).then_some(())?;
    bundle
        .regions
        .iter()
        .map(|bytes| {
            portable_il::decode(
                bytes,
                request.interner,
                FileId(request.index as u32),
                request.path.to_owned(),
            )
        })
        .collect::<anyhow::Result<Vec<_>>>()
        .ok()
}

fn store_raw_bundle(
    request: &SourceLoad<'_>,
    raw_key: ArtifactKey,
    snapshot_key: ArtifactKey,
    lowered: &[Il],
) {
    if request.cas.writes_portable_il() {
        let bundle = PortableRawBundle {
            schema: RAW_IL_SCHEMA,
            regions: lowered
                .iter()
                .filter_map(|il| portable_il::encode(il, request.interner).ok())
                .collect(),
        };
        if bundle.regions.len() == lowered.len() {
            if let Ok(payload) = rmp_serde::to_vec(&bundle) {
                let _ = request.cas.store(raw_key, &payload);
                let _ = request.cas.store(snapshot_key, b"nose-source-snapshot-v1");
            }
        }
    }
}

fn framed(components: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    for component in components {
        out.extend_from_slice(&(component.len() as u64).to_be_bytes());
        out.extend_from_slice(component);
    }
    out
}

#[cfg(test)]
mod tests;
