//! Keep operations with unproven semantics distinct between units.
//!
//! Extraction labels them without positions so signatures and scores do not depend on
//! file order or offsets. Equal labels in two units prove nothing, so every hash that
//! depends on one is bound to its unit before units are compared. Units that share their source
//! and its surroundings mean the same by it, whatever that is.
use super::UnitFeat;
use nose_il::stable_symbol_hash;

fn combine(a: u64, b: u64) -> u64 {
    (a.rotate_left(5) ^ b).wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

impl UnitFeat {
    /// The path, the unit's position in its extracted file, and its first byte. The byte
    /// separates embedded regions, which share a path.
    fn unproven_identity(&self, ordinal: usize) -> u64 {
        if let Some(outer) = self.outer {
            let (start, scope) = outer.scope;
            let scope = u64::from(start) << 32 | u64::from(scope);
            let path = stable_symbol_hash(outer.place(&self.path));
            return combine(combine(path, outer.names), scope);
        }
        let start = self
            .source_region
            .as_ref()
            .map_or(0, |region| region.start_byte);
        combine(
            combine(stable_symbol_hash(&self.path), ordinal as u64),
            u64::from(start),
        )
    }

    fn bind_unproven(&mut self, from: Option<u64>, to: u64) {
        let Some(review) = &self.review_value else {
            return;
        };
        let mut bound: Vec<(u64, u64)> = review
            .unproven
            .iter()
            .map(|&hash| {
                (
                    from.map_or(hash, |from| combine(hash, from)),
                    combine(hash, to),
                )
            })
            .collect();
        bound.sort_unstable();
        let rebind = |hash: &mut u64| {
            if let Ok(index) = bound.binary_search_by_key(hash, |&(old, _)| old) {
                *hash = bound[index].1;
            }
        };
        for hashes in [&mut self.value, &mut self.returns, &mut self.cond_sinks] {
            hashes.iter_mut().for_each(rebind);
            hashes.sort_unstable();
        }
        self.anchors
            .iter_mut()
            .for_each(|anchor| rebind(&mut anchor.hash));
        self.anchors.sort_unstable_by_key(|anchor| anchor.hash);
    }

    /// Position-free values for candidate signatures.
    pub(crate) fn signature_values(&self) -> &[u64] {
        self.review_value
            .as_ref()
            .map_or(&self.value, |review| &review.values)
    }
}

/// Bind the units extracted from one file. Signatures and helper links use the
/// position-free hashes and must be computed first.
pub(super) fn bind_units(units: &mut [UnitFeat]) {
    for (ordinal, unit) in units.iter_mut().enumerate() {
        let identity = unit.unproven_identity(ordinal);
        unit.bind_unproven(None, identity);
    }
}

/// Move all units extracted from one file to another path, as a cache hit does for
/// identical content. `units` must be complete and in extraction order.
pub fn retarget_units(units: &mut [UnitFeat], path: &str) {
    for (ordinal, unit) in units.iter_mut().enumerate() {
        let from = unit.unproven_identity(ordinal);
        path.clone_into(&mut unit.path);
        let to = unit.unproven_identity(ordinal);
        unit.bind_unproven(Some(from), to);
    }
}
