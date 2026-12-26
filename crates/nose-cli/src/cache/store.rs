use super::digest::ContentDigest;
use super::engine;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

const MAGIC: &[u8; 8] = b"NOSECAS2";
const FORMAT_SCHEMA: u32 = 2;
const FLAG_ZSTD: u8 = 1;
// Cache entries trade a little more disk space for latency. The payload is
// checksummed independently, so a high compression level buys no additional
// correctness and makes first-generation construction CPU-bound on large
// repositories.
const ZSTD_LEVEL: i32 = 1;
const HEADER_LEN: usize = 8 + 4 + 1 + 1 + 2 + 4 + 32 + 8 + 8 + 32;
const MAX_PAYLOAD_BYTES: usize = 1024 * 1024 * 1024;
const MAX_STORED_BYTES: u64 = MAX_PAYLOAD_BYTES as u64 + HEADER_LEN as u64;
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// Stable layer ids. The layer schema in each key evolves independently from
/// the shared envelope schema.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub(super) enum ArtifactStage {
    SourceSnapshot = 1,
    RawIl = 2,
    ExportDependencySummary = 3,
    ResolvedIl = 4,
    UnitsSyntax = 5,
    StateRecord = 6,
    AnalysisCapture = 7,
}

impl ArtifactStage {
    fn from_code(code: u8) -> Option<Self> {
        Some(match code {
            1 => Self::SourceSnapshot,
            2 => Self::RawIl,
            3 => Self::ExportDependencySummary,
            4 => Self::ResolvedIl,
            5 => Self::UnitsSyntax,
            6 => Self::StateRecord,
            7 => Self::AnalysisCapture,
            _ => return None,
        })
    }

    fn directory(self) -> &'static str {
        match self {
            Self::SourceSnapshot => "source-snapshot",
            Self::RawIl => "raw-il",
            Self::ExportDependencySummary => "export-dependency-summary",
            Self::ResolvedIl => "resolved-il",
            Self::UnitsSyntax => "units-syntax",
            Self::StateRecord => "state-record",
            Self::AnalysisCapture => "analysis-capture",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct ArtifactKey {
    pub(super) stage: ArtifactStage,
    pub(super) schema: u32,
    pub(super) digest: ContentDigest,
}

impl ArtifactKey {
    /// Key of data that this engine computes from `components`.
    pub(super) fn derive(stage: ArtifactStage, schema: u32, components: &[&[u8]]) -> Self {
        let mut bound = Vec::with_capacity(components.len() + 1);
        bound.push(engine::DIGEST.as_bytes());
        bound.extend_from_slice(components);
        Self::for_all_engines(stage, schema, &bound)
    }

    /// Key of data that any version of nose must find, such as the state that pruning keeps.
    pub(super) fn for_all_engines(stage: ArtifactStage, schema: u32, components: &[&[u8]]) -> Self {
        let stage_code = [stage as u8];
        let schema_bytes = schema.to_be_bytes();
        let mut framed = Vec::with_capacity(components.len() + 2);
        framed.push(stage_code.as_slice());
        framed.push(schema_bytes.as_slice());
        framed.extend_from_slice(components);
        Self {
            stage,
            schema,
            digest: ContentDigest::derive(b"nose.stage-artifact-key.v1", &framed),
        }
    }
}

pub(super) struct CasRead {
    pub(super) payload: Vec<u8>,
    pub(super) stored_bytes: u64,
}

pub(super) struct LayeredCas {
    root: PathBuf,
    written_bytes: Option<Arc<AtomicU64>>,
    write_portable_il: bool,
    read_existing: bool,
    ready_prefixes: [OnceLock<std::io::Result<()>>; ArtifactStage::AnalysisCapture as usize * 256],
}

impl LayeredCas {
    #[cfg(test)]
    pub(super) fn new(root: &Path) -> Self {
        Self::tracked(root, None, true, true)
    }

    pub(super) fn with_write_counter(
        root: &Path,
        written_bytes: Arc<AtomicU64>,
        write_portable_il: bool,
        read_existing: bool,
    ) -> Self {
        Self::tracked(root, Some(written_bytes), write_portable_il, read_existing)
    }

    fn tracked(
        root: &Path,
        written_bytes: Option<Arc<AtomicU64>>,
        write_portable_il: bool,
        read_existing: bool,
    ) -> Self {
        Self {
            root: root.join("cas-v2"),
            written_bytes,
            write_portable_il,
            read_existing,
            ready_prefixes: std::array::from_fn(|_| OnceLock::new()),
        }
    }

    pub(super) fn load(&self, key: ArtifactKey) -> Option<CasRead> {
        if !self.read_existing {
            return None;
        }
        let path = self.path(key);
        let (payload, stored_bytes) = read_envelope_file(&path, key)?;
        Some(CasRead {
            payload,
            stored_bytes,
        })
    }

    pub(super) fn writes_portable_il(&self) -> bool {
        self.write_portable_il
    }

    /// Publish a complete checksummed envelope.
    ///
    /// The complete payload is written before the atomic rename. Neither the
    /// immutable file nor its directory entry is individually synced: losing or
    /// corrupting an entry in a machine crash is a verified cache miss, while
    /// syncing thousands of objects serializes first-generation construction.
    /// Transactional state uses the same verified-miss recovery rule.
    pub(super) fn store(&self, key: ArtifactKey, payload: &[u8]) -> std::io::Result<u64> {
        if payload.len() > MAX_PAYLOAD_BYTES {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "cache payload exceeds the decoded-size limit",
            ));
        }
        let target = self.path(key);
        if self.read_existing && self.load(key).is_some() {
            return Ok(0);
        }
        if !self.write_portable_il
            && matches!(key.stage, ArtifactStage::RawIl | ArtifactStage::ResolvedIl)
        {
            return Ok(0);
        }
        let parent = target.parent().expect("CAS entries always have a parent");
        let prefix = ((key.stage as usize - 1) * 256) + key.digest.as_bytes()[0] as usize;
        if let Err(error) =
            self.ready_prefixes[prefix].get_or_init(|| std::fs::create_dir_all(parent))
        {
            return Err(std::io::Error::new(error.kind(), error.to_string()));
        }
        let temp = temporary_path(parent, &key.digest.hex());
        let stored = if matches!(
            key.stage,
            ArtifactStage::RawIl | ArtifactStage::ResolvedIl | ArtifactStage::UnitsSyntax
        ) {
            write_uncompressed_envelope(&temp, key, payload)?
        } else {
            let bytes = encode_envelope(key, payload);
            write_complete(&temp, &bytes)?;
            bytes.len() as u64
        };
        match publish(&temp, &target) {
            Ok(()) => {
                if let Some(counter) = &self.written_bytes {
                    counter.fetch_add(stored, Ordering::Relaxed);
                }
                Ok(stored)
            }
            Err(error) => {
                let _ = std::fs::remove_file(&temp);
                Err(error)
            }
        }
    }

    /// Publish a caller-verified chunked artifact from discontiguous slices.
    ///
    /// The caller's format must bind `key` and carry checksums for its table and
    /// chunks. This avoids a second serial hash over a large pack whose chunks
    /// were already checksummed in parallel.
    pub(super) fn store_chunked(&self, key: ArtifactKey, parts: &[&[u8]]) -> std::io::Result<u64> {
        let stored_len = parts.iter().try_fold(0usize, |total, part| {
            total.checked_add(part.len()).ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "cache payload length overflow",
                )
            })
        })?;
        if stored_len > MAX_PAYLOAD_BYTES {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "cache payload exceeds the decoded-size limit",
            ));
        }
        let target = self.path(key);
        let parent = target.parent().expect("CAS entries always have a parent");
        let prefix = ((key.stage as usize - 1) * 256) + key.digest.as_bytes()[0] as usize;
        if let Err(error) =
            self.ready_prefixes[prefix].get_or_init(|| std::fs::create_dir_all(parent))
        {
            return Err(std::io::Error::new(error.kind(), error.to_string()));
        }
        let temp = temporary_path(parent, &key.digest.hex());
        let write_result = (|| {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp)?;
            for part in parts {
                file.write_all(part)?;
            }
            Ok::<(), std::io::Error>(())
        })();
        if let Err(error) = write_result {
            let _ = std::fs::remove_file(&temp);
            return Err(error);
        }
        let stored = stored_len as u64;
        match publish(&temp, &target) {
            Ok(()) => {
                if let Some(counter) = &self.written_bytes {
                    counter.fetch_add(stored, Ordering::Relaxed);
                }
                Ok(stored)
            }
            Err(error) => {
                let _ = std::fs::remove_file(&temp);
                Err(error)
            }
        }
    }

    pub(super) fn load_chunked(&self, key: ArtifactKey) -> Option<CasRead> {
        if !self.read_existing {
            return None;
        }
        let path = self.path(key);
        let stored_bytes = std::fs::metadata(&path).ok()?.len();
        if stored_bytes > MAX_STORED_BYTES {
            warn_corrupt(&path, "chunked artifact exceeds the cache limit");
            return None;
        }
        let payload = std::fs::read(&path).ok()?;
        Some(CasRead {
            payload,
            stored_bytes,
        })
    }

    fn path(&self, key: ArtifactKey) -> PathBuf {
        let hex = key.digest.hex();
        self.root
            .join(key.stage.directory())
            .join(&hex[..2])
            .join(format!("{}.artifact", &hex[2..]))
    }
}

pub(super) fn read_envelope_file(path: &Path, key: ArtifactKey) -> Option<(Vec<u8>, u64)> {
    let stored_bytes = std::fs::metadata(path).ok()?.len();
    if stored_bytes > MAX_STORED_BYTES {
        warn_corrupt(path, "stored length exceeds the cache limit");
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    match decode_envelope(&bytes, key) {
        Some(payload) => Some((payload, stored_bytes)),
        None => {
            warn_corrupt(path, "invalid header, checksum, or compressed payload");
            None
        }
    }
}

pub(super) fn temporary_path(parent: &Path, suffix: &str) -> PathBuf {
    parent.join(format!(
        ".{}.{}.{}.tmp",
        std::process::id(),
        TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed),
        suffix
    ))
}

pub(super) fn write_complete(path: &Path, bytes: &[u8]) -> std::io::Result<File> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)?;
    Ok(file)
}

pub(super) fn publish(temp: &Path, target: &Path) -> std::io::Result<()> {
    // Replace in one operation; deleting first exposes a missing entry to readers.
    // Concurrent writers of one content key converge on identical verified bytes.
    std::fs::rename(temp, target)
}

pub(super) fn encode_envelope(key: ArtifactKey, payload: &[u8]) -> Vec<u8> {
    // Portable IL regions already carry independently bounded Zstandard frames.
    // Unit payloads remain below the official release's cache footprint even
    // uncompressed; compressing either foreground layer raises cold latency and
    // warm peak memory without a required space benefit.
    let compressed = (!matches!(
        key.stage,
        ArtifactStage::RawIl | ArtifactStage::ResolvedIl | ArtifactStage::UnitsSyntax
    ))
    .then(|| zstd::bulk::compress(payload, ZSTD_LEVEL).ok())
    .flatten();
    let (flags, stored) = if compressed
        .as_ref()
        .is_some_and(|compressed| compressed.len() < payload.len())
    {
        (FLAG_ZSTD, compressed.as_deref().unwrap_or_default())
    } else {
        (0, payload)
    };
    let checksum = ContentDigest::sha256(payload);
    let mut bytes = encode_header(
        key,
        flags,
        stored.len() as u64,
        payload.len() as u64,
        checksum,
    );
    bytes.extend_from_slice(stored);
    bytes
}

fn encode_header(
    key: ArtifactKey,
    flags: u8,
    stored_len: u64,
    payload_len: u64,
    checksum: ContentDigest,
) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(HEADER_LEN);
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&FORMAT_SCHEMA.to_be_bytes());
    bytes.push(key.stage as u8);
    bytes.push(flags);
    bytes.extend_from_slice(&[0; 2]);
    bytes.extend_from_slice(&key.schema.to_be_bytes());
    bytes.extend_from_slice(key.digest.as_bytes());
    bytes.extend_from_slice(&stored_len.to_be_bytes());
    bytes.extend_from_slice(&payload_len.to_be_bytes());
    bytes.extend_from_slice(checksum.as_bytes());
    bytes
}

fn write_uncompressed_envelope(
    path: &Path,
    key: ArtifactKey,
    payload: &[u8],
) -> std::io::Result<u64> {
    let checksum = ContentDigest::sha256(payload);
    let header = encode_header(key, 0, payload.len() as u64, payload.len() as u64, checksum);
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(&header)?;
    file.write_all(payload)?;
    Ok((header.len() + payload.len()) as u64)
}

pub(super) fn decode_envelope(bytes: &[u8], key: ArtifactKey) -> Option<Vec<u8>> {
    if bytes.len() < HEADER_LEN || &bytes[..8] != MAGIC {
        return None;
    }
    let format = u32::from_be_bytes(bytes[8..12].try_into().ok()?);
    let stage = ArtifactStage::from_code(bytes[12])?;
    let flags = bytes[13];
    let schema = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let digest = ContentDigest::from_bytes(bytes[20..52].try_into().ok()?);
    let stored_len = u64::from_be_bytes(bytes[52..60].try_into().ok()?);
    let payload_len = u64::from_be_bytes(bytes[60..68].try_into().ok()?);
    let checksum = ContentDigest::from_bytes(bytes[68..100].try_into().ok()?);
    if format != FORMAT_SCHEMA
        || stage != key.stage
        || schema != key.schema
        || digest != key.digest
        || flags & !FLAG_ZSTD != 0
        || stored_len > MAX_STORED_BYTES
        || payload_len > MAX_PAYLOAD_BYTES as u64
        || HEADER_LEN.checked_add(stored_len as usize)? != bytes.len()
    {
        return None;
    }
    let stored = &bytes[HEADER_LEN..];
    let payload = if flags & FLAG_ZSTD != 0 {
        zstd::bulk::decompress(stored, payload_len as usize).ok()?
    } else {
        if stored_len != payload_len {
            return None;
        }
        stored.to_vec()
    };
    (payload.len() == payload_len as usize && ContentDigest::sha256(&payload) == checksum)
        .then_some(payload)
}

fn warn_corrupt(path: &Path, reason: &str) {
    eprintln!(
        "warning: ignoring corrupt cache entry {}: {reason}; recomputing",
        path.display()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "nose_cas_{label}_{}_{}",
            std::process::id(),
            TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ))
    }

    #[test]
    fn all_stage_identities_are_distinct() {
        let stages = [
            ArtifactStage::SourceSnapshot,
            ArtifactStage::RawIl,
            ArtifactStage::ExportDependencySummary,
            ArtifactStage::ResolvedIl,
            ArtifactStage::UnitsSyntax,
            ArtifactStage::StateRecord,
        ];
        let keys = stages.map(|stage| ArtifactKey::derive(stage, 1, &[b"same content"]));
        for (index, key) in keys.iter().enumerate() {
            assert!(keys[..index].iter().all(|prior| prior.digest != key.digest));
        }
    }

    #[test]
    fn compression_and_round_trip_preserve_payload() {
        let key = ArtifactKey::derive(ArtifactStage::StateRecord, 3, &[b"input"]);
        let payload = vec![7; 64 * 1024];
        let bytes = encode_envelope(key, &payload);
        assert!(bytes.len() < payload.len() / 4);
        assert_eq!(decode_envelope(&bytes, key), Some(payload.clone()));

        let unit_key = ArtifactKey::derive(ArtifactStage::UnitsSyntax, 3, &[b"input"]);
        let unit_bytes = encode_envelope(unit_key, &payload);
        assert_eq!(unit_bytes.len(), HEADER_LEN + payload.len());
        assert_eq!(decode_envelope(&unit_bytes, unit_key), Some(payload));
    }

    #[test]
    fn discontiguous_chunked_artifact_preserves_exact_bytes() {
        let root = temp_store("parts");
        let _ = std::fs::remove_dir_all(&root);
        let cas = LayeredCas::new(&root);
        let key = ArtifactKey::derive(ArtifactStage::UnitsSyntax, 4, &[b"pack"]);
        let parts = [b"unit-a".as_slice(), b"".as_slice(), b"unit-b".as_slice()];

        let stored = cas.store_chunked(key, &parts).unwrap();
        let loaded = LayeredCas::tracked(&root, None, true, true)
            .load_chunked(key)
            .unwrap();

        assert_eq!(loaded.payload, b"unit-aunit-b");
        assert_eq!(loaded.stored_bytes, stored);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn corruption_truncation_and_oversized_lengths_are_cache_misses() {
        let root = temp_store("corruption");
        let _ = std::fs::remove_dir_all(&root);
        let cas = LayeredCas::new(&root);
        let key = ArtifactKey::derive(ArtifactStage::ResolvedIl, 3, &[b"input"]);
        cas.store(key, b"portable payload").unwrap();
        assert_eq!(cas.load(key).unwrap().payload, b"portable payload");

        let path = cas.path(key);
        let mut corrupt = std::fs::read(&path).unwrap();
        *corrupt.last_mut().unwrap() ^= 0xff;
        std::fs::write(&path, corrupt).unwrap();
        assert!(cas.load(key).is_none());

        cas.store(key, b"portable payload").unwrap();
        assert_eq!(cas.load(key).unwrap().payload, b"portable payload");
        let mut truncated = std::fs::read(&path).unwrap();
        truncated.truncate(HEADER_LEN + 3);
        std::fs::write(&path, truncated).unwrap();
        assert!(cas.load(key).is_none());

        let mut oversized = encode_envelope(key, b"small");
        oversized[60..68].copy_from_slice(&((MAX_PAYLOAD_BYTES as u64) + 1).to_be_bytes());
        assert!(decode_envelope(&oversized, key).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }
}
