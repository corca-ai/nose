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

pub struct UnitFingerprints {
    pub features: FingerprintLawBundle,
    pub review: Option<ReviewValueFingerprint>,
    /// The parameters that no value depends on.
    pub unused_params: Vec<Span>,
    /// Where the constants and functions outside the unit stand whose values it has taken over.
    pub outside: Vec<(u32, u32)>,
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
) -> UnitFingerprints {
    if let Some((v, l, r)) = crate::declarative_fingerprint(il, root, interner) {
        return UnitFingerprints {
            features: (v, l, r, Vec::new(), Vec::new(), (false, Vec::new(), false)),
            review: None,
            unused_params: Vec::new(),
            outside: Vec::new(),
        };
    }
    let mut builder = Builder::for_context(il, interner, context);
    builder.occurrence_ids = Some(FxHashMap::default());
    builder.region_header = header.to_vec();
    builder.build_unit_with_context(root, context);
    let unproven = (!builder.unproven_keys.is_empty()).then(|| builder.unproven_hashes());
    let unused_params = builder.unused_parameters(root);
    let outside = std::mem::take(&mut builder.outside).into_used();
    let features = api::finish_fingerprint_law_bundle(builder);
    let review = unproven.map(|unproven| ReviewValueFingerprint {
        values: features.0.clone(),
        returns: features.2.clone(),
        cond_sinks: features.5 .1.clone(),
        unproven,
    });
    UnitFingerprints {
        features,
        review,
        unused_params,
        outside,
    }
}

impl Builder<'_> {
    /// Parameters of the function `root` that no value was made from, not even one that was
    /// dropped later. Empty when a value does not say what it was made from.
    fn unused_parameters(&self, root: NodeId) -> Vec<Span> {
        let is_param = |id: &&NodeId| self.il.kind(**id) == NodeKind::Param;
        let params: Vec<_> = self.il.children(root).iter().filter(is_param).collect();
        let positional = |id: &&NodeId| matches!(self.il.node(**id).payload, Payload::Cid(_));
        if self.il.kind(root) != NodeKind::Func
            || !params.iter().all(positional)
            || !self.contracts.is_empty()
            || self.has_unknown_operands()
        {
            return Vec::new();
        }
        let operands = self.nodes.iter().flat_map(|node| node.args.iter().copied());
        let sinks = self.sinks.iter().map(|sink| sink.value);
        let mut used = FxHashSet::default();
        for value in operands
            .chain(sinks)
            .chain(self.hidden_operands.all.iter().copied())
        {
            if let ValOp::Input(position) = self.nodes[value as usize].op {
                used.insert(position);
            }
        }
        let unused = (0u32..).zip(params).filter(|(at, _)| !used.contains(at));
        unused.map(|(_, id)| self.il.node(*id).span).collect()
    }

    fn has_unknown_operands(&self) -> bool {
        self.nodes
            .iter()
            .zip(self.reachable_values())
            .any(|(node, reachable)| {
                let opaque = matches!(node.op, ValOp::Lambda(_) | ValOp::Opaque(_));
                reachable && opaque && node.args.is_empty()
            })
    }

    pub(super) fn is_unproven_node(&self, op: &ValOp, args: &[ValueId]) -> bool {
        !self.unproven_keys.is_empty()
            && (args.iter().any(|&arg| self.unproven[arg as usize])
                || matches!(op, ValOp::Opaque(key) | ValOp::Formula(key) | ValOp::Recurrence(key)
                    if self.unproven_keys.contains(key)))
    }

    /// `key` replaces `operands` in a node without arguments, so the dependency that
    /// arguments would show must be recorded on the key.
    pub(super) fn inherit_unproven(&mut self, key: u64, operands: &[ValueId]) {
        // Lists of conditions mostly start like the one before.
        let known = self.hidden_operands.last.iter().zip(operands);
        let known = known
            .take_while(|(known, operand)| known == operand)
            .count();
        self.hidden_operands.last.truncate(known);
        self.hidden_operands.last.extend(&operands[known..]);
        self.hidden_operands.all.extend(&operands[known..]);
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
