//! Lossless storage form of ranked families for exact whole-result reuse.
//!
//! Product serialization deliberately omits internal fields. These mirrors name
//! every field instead: adding one to a report type fails compilation here
//! rather than silently dropping it from a restored result. Rows are positional,
//! so a mirrored field must never be skipped conditionally.
use super::{
    edges::{stored as stored_edges, AcceptedEdges},
    AcceptedCoverage, RefactorFamily, VaryingSpot,
};
use crate::{
    AbstractionHole, AbstractionWitness, EnclosingUnit, EquivalenceWitness, FragmentKind, Loc,
    ReinventedHelper, WitnessEvidence,
};
use nose_il::{
    ContentDigest, RegionKind, SourceGranularity, SourceRegion, UnitBodyKind, UnitContainerKind,
    UnitDomains, UnitEvidenceFlags, UnitKind, UnitOrigin, UnitSubkind,
};
use nose_semantics::{
    SemanticPackExternalExactProvenance, SemanticPackNearProvenance, ValueLawProvenance,
};
use rayon::prelude::*;
use serde::{de::DeserializeOwned, Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeSet;
use std::sync::{Mutex, OnceLock};

/// Families per independently decoded block, so a restore uses every core.
const BLOCK: usize = 128;

/// An alias, because serde would otherwise infer a borrow from the input buffer.
pub(super) type Text = &'static str;

/// Encode a caller-owned `context` and the complete ranked result. `None` when a
/// family already carries data that only later presentation layers add.
pub fn encode_ranked(
    context: &impl Serialize,
    families: &[RefactorFamily],
    reinvented: &[ReinventedHelper],
) -> Option<Vec<u8>> {
    let blocks = families
        .par_chunks(BLOCK)
        .map(|block| {
            let presented = |f: &RefactorFamily| {
                f.witness
                    .as_ref()
                    .is_some_and(|w| w.graded.is_some() || w.graded_pair.is_some())
            };
            if block.iter().any(presented) {
                return None;
            }
            let rows = block.iter().map(FamilyRef::new).collect::<Vec<_>>();
            rmp_serde::to_vec(&rows).ok()
        })
        .collect::<Option<Vec<_>>>()?;
    let lengths = blocks.iter().map(Vec::len).collect::<Vec<_>>();
    let mut bytes = rmp_serde::to_vec(&(context, reinvented, lengths)).ok()?;
    for block in blocks {
        bytes.extend_from_slice(&block);
    }
    Some(bytes)
}

pub fn decode_ranked<C: DeserializeOwned>(
    bytes: &[u8],
) -> Option<(C, Vec<RefactorFamily>, Vec<ReinventedHelper>)> {
    let mut rest = bytes;
    let (context, reinvented, lengths) =
        rmp_serde::from_read::<_, (C, Vec<ReinventedHelper>, Vec<usize>)>(&mut rest).ok()?;
    let mut blocks = Vec::with_capacity(lengths.len());
    for length in lengths {
        let (block, tail) = rest.split_at_checked(length)?;
        blocks.push(block);
        rest = tail;
    }
    rest.is_empty().then_some(())?;
    let families = blocks
        .into_par_iter()
        .map(|block| {
            let rows = rmp_serde::from_slice::<Vec<FamilyOwned>>(block).ok()?;
            Some(rows.into_iter().map(FamilyOwned::restore).collect())
        })
        .collect::<Option<Vec<Vec<_>>>>()?;
    Some((
        context,
        families.into_iter().flatten().collect(),
        reinvented,
    ))
}

#[derive(Serialize)]
struct FamilyRef<'a>(
    #[serde(with = "FamilyDef")] &'a RefactorFamily,
    Vec<CoverageRef<'a>>,
);
#[derive(Deserialize)]
struct FamilyOwned(
    #[serde(with = "FamilyDef")] RefactorFamily,
    Vec<CoverageOwned>,
);

/// Most obligations cover exactly the family's own locations. `None` stands for
/// that list instead of repeating it.
#[derive(Serialize)]
struct CoverageRef<'a>(
    Option<SitesRef<'a>>,
    #[serde(with = "stored_edges")] &'a AcceptedEdges,
);
#[derive(Deserialize)]
struct CoverageOwned(
    Option<SitesOwned>,
    #[serde(with = "stored_edges")] AcceptedEdges,
);
struct SitesRef<'a>(&'a Vec<Loc>);
impl Serialize for SitesRef<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        locs::serialize(self.0, serializer)
    }
}
#[derive(Deserialize)]
struct SitesOwned(#[serde(with = "locs")] Vec<Loc>);

impl<'a> FamilyRef<'a> {
    fn new(family: &'a RefactorFamily) -> Self {
        let coverage = family
            .accepted_coverage
            .iter()
            .map(|AcceptedCoverage { sites, edges }| {
                CoverageRef(
                    (*sites != family.locations).then_some(SitesRef(sites)),
                    edges,
                )
            })
            .collect();
        Self(family, coverage)
    }
}

impl FamilyOwned {
    fn restore(self) -> RefactorFamily {
        let Self(mut family, coverage) = self;
        family.accepted_coverage = coverage
            .into_iter()
            .map(|CoverageOwned(sites, edges)| AcceptedCoverage {
                sites: sites.map_or_else(|| family.locations.clone(), |sites| sites.0),
                edges,
            })
            .collect();
        family
    }
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "RefactorFamily")]
struct FamilyDef {
    value: f64,
    members: usize,
    files: usize,
    modules: usize,
    languages: usize,
    mean_score: f64,
    mean_lines: u32,
    dup_lines: u32,
    shared_lines: u32,
    params: u32,
    shared_weight: f64,
    #[serde(with = "locs")]
    locations: Vec<Loc>,
    #[serde(with = "stored_edges")]
    direct_edges: AcceptedEdges,
    /// Stored beside the family, relative to `locations`.
    #[serde(skip)]
    accepted_coverage: Vec<AcceptedCoverage>,
    display_params: Option<u32>,
    mean_sem: f64,
    #[serde(deserialize_with = "text")]
    scope: Text,
    discount: f64,
    #[serde(with = "abstraction")]
    abstraction_witness: Option<AbstractionWitness>,
    semantic_laws: Vec<ValueLawProvenance>,
    semantic_pack_near: Vec<SemanticPackNearProvenance>,
    semantic_pack_external_exact: Vec<SemanticPackExternalExactProvenance>,
    #[serde(with = "witness")]
    witness: Option<EquivalenceWitness>,
    #[serde(with = "spots")]
    varying_spots: Vec<VaryingSpot>,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "Loc")]
struct LocDef {
    file: String,
    start_line: u32,
    end_line: u32,
    #[serde(with = "region")]
    source_region: Option<SourceRegion>,
    #[serde(with = "digest")]
    analysis_digest: Option<ContentDigest>,
    #[serde(with = "region")]
    shared_source_region: Option<SourceRegion>,
    lang: String,
    kind: UnitKind,
    #[serde(with = "OriginDef")]
    origin: UnitOrigin,
    name: Option<String>,
    sem: usize,
    span_lines: u32,
    span_tokens: usize,
    is_fragment: bool,
    fragment_kind: Option<FragmentKind>,
    #[serde(deserialize_with = "optional_text")]
    reason_code: Option<Text>,
    #[serde(with = "enclosing")]
    enclosing_unit: Option<EnclosingUnit>,
    in_test_module: bool,
    looks_generated: bool,
    shared_subdag: Option<(u32, u32)>,
    semantic_pack_near: Vec<SemanticPackNearProvenance>,
    semantic_pack_external_exact: Vec<SemanticPackExternalExactProvenance>,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "UnitOrigin")]
struct OriginDef {
    domains: UnitDomains,
    subkind: UnitSubkind,
    body_kind: UnitBodyKind,
    source_granularity: SourceGranularity,
    region_kind: RegionKind,
    container_kind: UnitContainerKind,
    evidence_flags: UnitEvidenceFlags,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "EnclosingUnit")]
struct EnclosingUnitDef {
    file: String,
    start_line: u32,
    end_line: u32,
    kind: UnitKind,
    name: Option<String>,
    unit_key: String,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "VaryingSpot")]
struct SpotDef {
    param: u32,
    a_lines: Option<(u32, u32)>,
    b_lines: Option<(u32, u32)>,
    a_text: String,
    b_text: String,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "AbstractionWitness")]
struct AbstractionDef {
    #[serde(deserialize_with = "text")]
    claim: Text,
    #[serde(deserialize_with = "text")]
    basis: Text,
    members_checked: u32,
    #[serde(deserialize_with = "text")]
    reason_code: Text,
    #[serde(deserialize_with = "text")]
    template_format: Text,
    template: Vec<String>,
    #[serde(with = "holes")]
    holes: Vec<AbstractionHole>,
    #[serde(deserialize_with = "texts")]
    caveats: Vec<Text>,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "AbstractionHole")]
struct HoleDef {
    index: u32,
    template_index: u32,
    #[serde(deserialize_with = "text")]
    kind: Text,
    #[serde(deserialize_with = "text")]
    role: Text,
    #[serde(deserialize_with = "text")]
    left: Text,
    #[serde(deserialize_with = "text")]
    right: Text,
    #[serde(deserialize_with = "texts")]
    observed: Vec<Text>,
    left_line: u32,
    right_line: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "WitnessEvidence")]
enum EvidenceDef {
    ExactValueGraph {
        value_nodes: usize,
    },
    SharedSubDag,
    CopyPasteRun,
    StructuralSimilarity {
        mean_value_jaccard: f64,
        mean_shape_jaccard: f64,
    },
    ConnectedMappedSubDag {
        value_nodes: usize,
    },
    BoundedSameUnitWindow {
        value_nodes: usize,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "SourceRegion")]
struct RegionDef {
    #[serde(with = "digest_words")]
    source_digest: ContentDigest,
    start_byte: u32,
    end_byte: u32,
    #[serde(with = "digest_words")]
    content_digest: ContentDigest,
}

/// `with` adapters that apply a mirror inside a `Vec` or `Option`.
macro_rules! nested {
    ($name:ident, $container:ident<$ty:ty>, $with:literal, $finish:ident) => {
        mod $name {
            use super::*;
            #[derive(Serialize)]
            struct Borrowed<'a>(#[serde(with = $with)] &'a $ty);
            #[derive(Deserialize)]
            struct Owned(#[serde(with = $with)] $ty);
            pub(super) fn serialize<'a, C, S: Serializer>(
                values: &'a C,
                serializer: S,
            ) -> Result<S::Ok, S::Error>
            where
                &'a C: IntoIterator<Item = &'a $ty>,
            {
                serializer.collect_seq(values.into_iter().map(Borrowed))
            }
            pub(super) fn deserialize<'de, D: Deserializer<'de>>(
                deserializer: D,
            ) -> Result<$container<$ty>, D::Error> {
                let rows = Vec::<Owned>::deserialize(deserializer)?;
                Ok(rows.into_iter().map(|row| row.0).$finish())
            }
        }
    };
}
nested!(locs, Vec<Loc>, "LocDef", collect);
nested!(spots, Vec<VaryingSpot>, "SpotDef", collect);
nested!(holes, Vec<AbstractionHole>, "HoleDef", collect);
nested!(
    abstraction,
    Option<AbstractionWitness>,
    "AbstractionDef",
    last
);
nested!(enclosing, Option<EnclosingUnit>, "EnclosingUnitDef", last);
nested!(evidence, Option<WitnessEvidence>, "EvidenceDef", last);
nested!(region, Option<SourceRegion>, "RegionDef", last);
nested!(digest, Option<ContentDigest>, "digest_words", last);

/// Binary digests; the public hex form costs almost twice the space.
mod digest_words {
    use super::*;
    pub(super) fn serialize<S: Serializer>(
        value: &ContentDigest,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let mut words = [0u64; 4];
        for (word, bytes) in words.iter_mut().zip(value.as_bytes().chunks_exact(8)) {
            *word = u64::from_be_bytes(bytes.try_into().expect("eight-byte chunk"));
        }
        words.serialize(serializer)
    }
    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<ContentDigest, D::Error> {
        let words = <[u64; 4]>::deserialize(deserializer)?;
        let mut bytes = [0u8; 32];
        for (chunk, word) in bytes.chunks_exact_mut(8).zip(words) {
            chunk.copy_from_slice(&word.to_be_bytes());
        }
        Ok(ContentDigest::from_bytes(bytes))
    }
}

/// `encode_ranked` rejects the presentation-only parts of a witness.
mod witness {
    use super::*;
    pub(super) fn serialize<S: Serializer>(
        value: &Option<EquivalenceWitness>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        evidence::serialize(&value.as_ref().map(|w| w.evidence), serializer)
    }
    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<EquivalenceWitness>, D::Error> {
        let evidence = evidence::deserialize(deserializer)?;
        Ok(evidence.map(|evidence| EquivalenceWitness {
            evidence,
            graded: None,
            graded_pair: None,
        }))
    }
}

/// Report labels are static program text. The few distinct values restored from
/// a validated artifact are interned once per process.
fn intern(value: String) -> &'static str {
    static LABELS: OnceLock<Mutex<BTreeSet<&'static str>>> = OnceLock::new();
    let mut labels = LABELS
        .get_or_init(Mutex::default)
        .lock()
        .expect("label table poisoned");
    if let Some(label) = labels.get(value.as_str()) {
        return label;
    }
    let label: &'static str = Box::leak(value.into_boxed_str());
    labels.insert(label);
    label
}

pub(super) fn text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<&'static str, D::Error> {
    String::deserialize(deserializer).map(intern)
}

fn optional_text<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<&'static str>, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?.map(intern))
}

fn texts<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<&'static str>, D::Error> {
    let values = Vec::<String>::deserialize(deserializer)?;
    Ok(values.into_iter().map(intern).collect())
}

#[cfg(test)]
mod tests;
