use super::chains::Chains;
use super::*;
use rustc_hash::FxHashMap;

#[cfg(test)]
mod tests;

/// See [`Il::evidence_anchored_at`]: exact-anchor-span buckets and id→index
/// resolution, replacing the per-query linear `evidence` scans that were
/// quadratic on minified-bundle-sized files. Only the IMMUTABLE parts of a
/// record (anchor, id) are indexed; `status`/`dependencies` are always read
/// live, so in-place mutation of those fields needs no invalidation.
#[derive(Debug, Default)]
pub(super) struct EvidenceIndex {
    pub(super) indexed_len: usize,
    by_anchor_span: Chains<(u32, u32, u32)>,
    /// `Binding` anchors are queried by `local_hash` (not span) — see
    /// [`Il::evidence_binding_anchored`] — so they get their own bucket.
    pub(super) by_binding_hash: FxHashMap<u64, Vec<u32>>,
    /// Positional ids resolve directly in the evidence arena. Only non-positional
    /// ids need a fallback entry, retaining the first occurrence for duplicates.
    sparse_ids: FxHashMap<u32, u32>,
}

impl EvidenceIndex {
    pub(super) fn of(evidence: &[EvidenceRecord]) -> Self {
        let mut index = Self::default();
        index.by_anchor_span.reserve(evidence.len());
        evidence.iter().for_each(|record| index.push(record));
        index
    }

    /// Add the record that follows the last one.
    pub(super) fn push(&mut self, record: &EvidenceRecord) {
        let at = self.indexed_len as u32;
        self.indexed_len += 1;
        let span = record.anchor.span();
        self.by_anchor_span
            .push((span.file.0, span.start_byte, span.end_byte));
        if let EvidenceAnchor::Binding { local_hash, .. } = record.anchor {
            self.by_binding_hash.entry(local_hash).or_default().push(at);
        }
        if record.id.0 != at {
            self.sparse_ids.entry(record.id.0).or_insert(at);
        }
    }

    /// The records at `span`, in evidence order.
    pub(super) fn at_span(&self, span: Span) -> impl Iterator<Item = u32> + '_ {
        let key = (span.file.0, span.start_byte, span.end_byte);
        self.by_anchor_span.of(&key)
    }

    /// The same walk as the pre-index `evidence_dependencies_asserted`: every
    /// transitively-reachable dependency must resolve and be `Asserted`; a cycle
    /// is benign (revisits are skipped). Statuses and dependency lists are read
    /// live from `evidence` — only id resolution uses the index.
    pub(super) fn deps_walk(
        &self,
        evidence: &[EvidenceRecord],
        dependencies: &[EvidenceId],
    ) -> bool {
        let mut waiting = Vec::new();
        let mut seen = Vec::new();
        let mut next = Some(dependencies);
        while let Some(dependencies) = next {
            for &id in dependencies {
                let Some(dep) = self.resolve(evidence, id) else {
                    return false;
                };
                if dep.status != EvidenceStatus::Asserted {
                    return false;
                }
                if !dep.dependencies.is_empty() && !seen.contains(&id) {
                    seen.push(id);
                    waiting.push(dep.dependencies.as_slice());
                }
            }
            next = waiting.pop();
        }
        true
    }

    /// Mirror `evidence_record_by_id`: a positional id wins even when an earlier non-positional
    /// record has the same id.
    fn resolve<'e>(
        &self,
        evidence: &'e [EvidenceRecord],
        id: EvidenceId,
    ) -> Option<&'e EvidenceRecord> {
        let positional = evidence.get(id.0 as usize).filter(|record| record.id == id);
        positional.or_else(|| Some(&evidence[*self.sparse_ids.get(&id.0)? as usize]))
    }
}
