//! Separate review evidence from the labels that keep unproven operations apart.
use super::*;

/// Analysis values whose unproven operations carry first-use ordinals instead of
/// source positions. Equal labels in two units do not mean equal behavior, so this is
/// never an equivalence key: detection binds `unproven` hashes to their unit first.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct ReviewValueFingerprint {
    pub values: Vec<u64>,
    pub returns: Vec<u64>,
    pub cond_sinks: Vec<u64>,
    /// Sorted hashes, among all emitted ones, that depend on an unproven operation.
    pub unproven: Vec<u64>,
}

/// Build the detection features and, only when the unit has unproven operations, their
/// review values. Labels do not depend on file order, byte offsets or paths, so neither
/// does operand ordering. Equal source occurrences remain separate within the unit;
/// repeated uses of one span share a label.
///
/// `header` holds statements that run before `root` and belong to the same source region.
///
/// The returned features still hold the position-free hashes. A caller that compares
/// units must first make every `unproven` hash distinct per unit.
pub fn value_fingerprint_with_review(
    il: &Il,
    root: NodeId,
    header: &[NodeId],
    interner: &Interner,
    context: Option<&ValueFingerprintContext>,
) -> (FingerprintLawBundle, Option<ReviewValueFingerprint>) {
    if let Some((v, l, r)) = crate::declarative_fingerprint(il, root, interner) {
        return (
            (v, l, r, Vec::new(), Vec::new(), (false, Vec::new(), false)),
            None,
        );
    }
    let mut builder = match context {
        Some(context) => Builder::new_with_context(il, interner, context),
        None => Builder::new(il, interner),
    };
    builder.occurrence_ids = Some(FxHashMap::default());
    builder.region_header = header.to_vec();
    builder.build_unit_with_context(root, context);
    let unproven = (!builder.unproven_keys.is_empty()).then(|| builder.unproven_hashes());
    let bundle = api::finish_fingerprint_law_bundle(builder);
    let review = unproven.map(|unproven| ReviewValueFingerprint {
        values: bundle.0.clone(),
        returns: bundle.2.clone(),
        cond_sinks: bundle.5 .1.clone(),
        unproven,
    });
    (bundle, review)
}

impl Builder<'_> {
    pub(super) fn is_unproven_node(&self, op: &ValOp, args: &[ValueId]) -> bool {
        !self.unproven_keys.is_empty()
            && (args.iter().any(|&arg| self.unproven[arg as usize])
                || matches!(op, ValOp::Opaque(key) | ValOp::Formula(key) | ValOp::Recurrence(key)
                    if self.unproven_keys.contains(key)))
    }

    /// `key` replaces `operands` in a node without arguments, so the dependency that
    /// arguments would show must be recorded on the key.
    pub(super) fn inherit_unproven(&mut self, key: u64, operands: &[ValueId]) {
        if operands
            .iter()
            .any(|&operand| self.unproven[operand as usize])
        {
            self.unproven_keys.insert(key);
        }
    }

    fn unproven_hashes(&self) -> Vec<u64> {
        let nodes = self.unproven.iter().zip(&self.vhash);
        let mut hashes: Vec<u64> = nodes
            .filter_map(|(&unproven, &hash)| unproven.then_some(hash))
            .collect();
        let sinks = self.sink_hashes().into_iter();
        hashes.extend(sinks.filter_map(|(hash, unproven)| unproven.then_some(hash)));
        hashes.sort_unstable();
        hashes.dedup();
        hashes
    }
}
