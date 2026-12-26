//! Exact storage form of an accepted-edge relation, including order and scores.
//!
//! A relation that is still deferred can cover tens of millions of pairs, and
//! folding almost never expands it. Only its certificate is stored. If a restored
//! certificate is expanded after all, the result must be recomputed; see
//! [`AcceptedEdges::expanded_certificate`].
use super::{
    complete::Complete, AcceptedEdge, AcceptedEdges, Block, DeferredEdges, Evidence, SiteEdges,
    Values,
};
use crate::report::stored::{text, Text};
use rustc_hash::FxHashMap;
use serde::{de::Error, Deserialize, Deserializer, Serialize, Serializer};
use std::sync::{Arc, OnceLock};

#[derive(Serialize, Deserialize)]
struct Label(f64, #[serde(deserialize_with = "text")] Text);

/// One code for a uniform block, otherwise one code per set bit.
#[derive(Serialize, Deserialize)]
struct StoredBlock(u32, u64, Vec<u32>);

#[derive(Serialize, Deserialize)]
struct StoredSites {
    complete: Option<(u32, Label)>,
    palette: Vec<Label>,
    rows: Vec<Vec<StoredBlock>>,
}

#[derive(Serialize, Deserialize)]
struct StoredEdges {
    /// `has_edges` and `incident_sites` of an unexpanded deferred relation.
    certificate: Option<(bool, Option<usize>)>,
    sites: Option<StoredSites>,
    /// Distinct evidence of the appended edges, which index it.
    labels: Vec<Label>,
    appended: Vec<(u32, u32, u32)>,
}

impl From<Evidence> for Label {
    fn from(evidence: Evidence) -> Self {
        Self(evidence.score, evidence.witness_kind)
    }
}

impl From<Label> for Evidence {
    fn from(Label(score, witness_kind): Label) -> Self {
        Self {
            score,
            witness_kind,
        }
    }
}

impl StoredBlock {
    fn new(base: u32, block: &Block) -> Self {
        let codes = match &block.values {
            Values::Uniform(code) => vec![*code],
            Values::Mixed(codes) => (0..64)
                .filter(|offset| block.mask & (1 << offset) != 0)
                .map(|offset| codes[offset])
                .collect(),
        };
        Self(base, block.mask, codes)
    }

    fn restore(self, palette: usize) -> Option<(u32, Block)> {
        let Self(base, mask, codes) = self;
        if codes.iter().any(|&code| code as usize >= palette) {
            return None;
        }
        let values = if let [code] = codes[..] {
            Values::Uniform(code)
        } else {
            let mut expanded = Box::new([0; 64]);
            let offsets = (0..64).filter(|offset| mask & (1 << offset) != 0);
            if codes.len() != mask.count_ones() as usize {
                return None;
            }
            for (offset, code) in offsets.zip(codes) {
                expanded[offset] = code;
            }
            Values::Mixed(expanded)
        };
        Some((base, Block { mask, values }))
    }
}

impl StoredSites {
    fn new(edges: &SiteEdges) -> Self {
        Self {
            complete: edges
                .complete
                .as_ref()
                .map(|complete| (complete.sites, complete.evidence.into())),
            palette: edges.values.iter().map(|&value| value.into()).collect(),
            rows: edges
                .rows
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|(base, block)| StoredBlock::new(*base, block))
                        .collect()
                })
                .collect(),
        }
    }

    fn restore(self) -> Option<SiteEdges> {
        if let Some((sites, evidence)) = self.complete {
            let complete = Complete {
                sites,
                evidence: evidence.into(),
            };
            return Some(SiteEdges {
                count: complete.count(),
                rows: Vec::new(),
                values: Vec::new(),
                complete: Some(complete),
            });
        }
        let palette = self.palette.len();
        let rows = self
            .rows
            .into_iter()
            .map(|row| {
                row.into_iter()
                    .map(|block| block.restore(palette))
                    .collect()
            })
            .collect::<Option<Vec<Vec<_>>>>()?;
        Some(SiteEdges {
            count: SiteEdges::count_rows(&rows),
            rows,
            values: self.palette.into_iter().map(Into::into).collect(),
            complete: None,
        })
    }
}

impl AcceptedEdges {
    /// A consumer needed the pairs of a relation restored without them. What it
    /// saw was empty, so its decision and this restored result are unusable.
    pub fn expanded_certificate(&self) -> bool {
        self.deferred
            .as_ref()
            .is_some_and(|deferred| deferred.certificate_only && deferred.edges.get().is_some())
    }
}

pub(crate) fn serialize<S: Serializer>(
    edges: &AcceptedEdges,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let deferred = edges.deferred.as_ref();
    let mut labels = Vec::new();
    let mut codes = FxHashMap::default();
    let appended = edges.appended.iter().map(|edge| {
        let code = *codes
            .entry((edge.score.to_bits(), edge.witness_kind))
            .or_insert_with(|| {
                labels.push(Label(edge.score, edge.witness_kind));
                labels.len() as u32 - 1
            });
        (edge.left, edge.right, code)
    });
    let appended = appended.collect();
    StoredEdges {
        certificate: deferred.map(|deferred| (deferred.has_edges, deferred.incident_sites)),
        sites: edges.packed.as_ref().map(|sites| StoredSites::new(sites)),
        labels,
        appended,
    }
    .serialize(serializer)
}

pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<AcceptedEdges, D::Error> {
    let stored = StoredEdges::deserialize(deserializer)?;
    let packed = stored
        .sites
        .map(|sites| {
            sites
                .restore()
                .map(Arc::new)
                .ok_or_else(|| D::Error::custom("inconsistent stored edge block"))
        })
        .transpose()?;
    let appended = stored
        .appended
        .into_iter()
        .map(|(left, right, code)| {
            let Label(score, witness_kind) = stored.labels.get(code as usize)?;
            Some(AcceptedEdge {
                left,
                right,
                score: *score,
                witness_kind,
            })
        })
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| D::Error::custom("unknown stored edge label"))?;
    Ok(AcceptedEdges {
        packed,
        deferred: stored.certificate.map(|(has_edges, incident_sites)| {
            Arc::new(DeferredEdges {
                has_edges,
                incident_sites,
                certificate_only: true,
                edges: OnceLock::new(),
                build: Box::new(|| SiteEdges::complete(0, 0.0)),
            })
        }),
        appended,
    })
}
