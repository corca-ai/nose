use crate::{strict_exact::OuterNames, units::UnitFeat};
use nose_il::{stable_symbol_hash, Lang, UnitKind, UnreadDigest};

/// Minimum value-fingerprint node count for any exact behavioral claim.
///
/// This floor keeps trivial units (`return x`, one-literal wrappers, etc.) from
/// becoming exact semantic evidence. Dense units, exact candidates, exact scoring,
/// and report witnesses all share this owner so the product surface cannot drift.
pub(crate) const EXACT_VALUE_MIN: usize = 4;

/// Minimum number of syntax nodes for a claim that rests on equal source. A construct that nose
/// does not read is one value however much code it holds.
pub(crate) const SOURCE_MIN: usize = 8;

/// Fill up the few values of such a function from the hash of its source.
pub(crate) fn fill_from_source(value: &mut Vec<u64>, source: u64) {
    let missing = 0..EXACT_VALUE_MIN.saturating_sub(value.len()) as u64;
    value.extend(missing.map(|place| nose_il::unread_hash(source, place)));
    value.sort_unstable();
}

pub(crate) fn exact_value_rich(value_len: usize) -> bool {
    value_len >= EXACT_VALUE_MIN
}

/// Can this unit ever participate in the exact `semantic` channel's merge claim?
///
/// The product asserts behavioral equality only for strict-exact-safe units whose
/// value fingerprint clears the degenerate-size floor. The verify oracle's hard
/// soundness gate is scoped to this surface; collisions between lossy fingerprints
/// are diagnostics, not product false merges.
pub fn exact_claim_eligible(u: &UnitFeat) -> bool {
    exact_claim_eligible_parts(may_be_exact(u), u.value.len())
}

/// Whether some other unit can be proven equal to this one: any other, or one in the same scope.
pub(crate) fn may_be_exact(u: &UnitFeat) -> bool {
    u.exact_safe || u.outer.is_some()
}

/// The exact-claim gate when the caller already has the two relevant facts.
pub fn exact_claim_eligible_parts(exact_safe: bool, value_len: usize) -> bool {
    exact_safe && exact_value_rich(value_len)
}

pub(crate) fn exact_value_match_eligible(a: &UnitFeat, b: &UnitFeat) -> bool {
    exact_claim_eligible(a) && exact_claim_eligible(b) && a.value == b.value && same_unread(a, b)
}

/// Whether what lowering left out allows an exact claim about units with equal values.
///
/// Defaults and `*rest` markers have a meaning in every language. Types and the like are compared
/// within one language only: across languages the claim is about the shared numeric model, and
/// their spellings never agree.
///
/// This is no equivalence relation: two types that differ may both agree with a third language.
pub(crate) fn same_unread(a: &UnitFeat, b: &UnitFeat) -> bool {
    Unread::of(a).agrees(Unread::of(b))
}

/// The part of a unit that [`same_unread`] looks at. Units with equal parts are interchangeable.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(crate) struct Unread {
    pub types: Option<Lang>,
    pub digest: UnreadDigest,
    /// Where its relative imports start from.
    pub places: u64,
    /// Outer names and the file they are used in.
    pub outer: Option<(OuterNames, u64)>,
}

impl Unread {
    pub(crate) fn of(unit: &UnitFeat) -> Self {
        let mut digest = unit.unread;
        if unit.outer.is_none() {
            digest.assumed = 0;
        }
        Self {
            types: Some(type_system(unit.lang)),
            digest,
            places: unit.unread.imports.places(&unit.path),
            outer: unit
                .outer
                .map(|outer| match outer.mean_the_same_in_every_file() {
                    true => (outer, 0),
                    false => (outer, stable_symbol_hash(&unit.path)),
                }),
        }
    }

    pub(crate) fn agrees(self, other: Self) -> bool {
        self.outer == other.outer
            && self.places == other.places
            && self.digest.assumed == other.digest.assumed
            && self.digest.binding == other.digest.binding
            && self.digest.protocol == other.digest.protocol
            && (self.digest.meaning == other.digest.meaning || self.types != other.types)
    }
}

/// What two units with equal values must agree on besides before the product calls them `exact`.
/// Units with equal terms are interchangeable.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ExactTerms(Unread);

impl ExactTerms {
    /// `None` for a unit that is never `exact`.
    pub fn of(unit: &UnitFeat) -> Option<Self> {
        exact_claim_eligible(unit).then(|| Self(Unread::of(unit)))
    }

    pub fn agree(self, other: Self) -> bool {
        self.0.agrees(other.0)
    }
}

/// Languages whose types and annotations can be compared as text.
fn type_system(lang: Lang) -> Lang {
    match lang {
        Lang::TypeScript | Lang::Vue | Lang::Svelte => Lang::JavaScript,
        other => other,
    }
}

pub(crate) fn dense_unit_admitted(
    kind: UnitKind,
    exact_fragment: bool,
    declarative: bool,
    exact_safe: bool,
    value_len: usize,
) -> bool {
    if exact_fragment {
        return exact_safe && exact_value_rich(value_len);
    }
    (declarative || matches!(kind, UnitKind::Function | UnitKind::Method))
        && exact_value_rich(value_len)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_claim_requires_safety_and_value_floor() {
        assert!(!exact_claim_eligible_parts(false, EXACT_VALUE_MIN));
        assert!(!exact_claim_eligible_parts(true, EXACT_VALUE_MIN - 1));
        assert!(exact_claim_eligible_parts(true, EXACT_VALUE_MIN));
    }

    #[test]
    fn dense_unit_admission_matches_exact_floor_policy() {
        assert!(dense_unit_admitted(
            UnitKind::Function,
            false,
            false,
            false,
            EXACT_VALUE_MIN
        ));
        assert!(dense_unit_admitted(
            UnitKind::Block,
            false,
            true,
            false,
            EXACT_VALUE_MIN
        ));
        assert!(!dense_unit_admitted(
            UnitKind::Block,
            false,
            false,
            true,
            EXACT_VALUE_MIN
        ));
        assert!(!dense_unit_admitted(
            UnitKind::Function,
            true,
            false,
            false,
            EXACT_VALUE_MIN
        ));
        assert!(dense_unit_admitted(
            UnitKind::Function,
            true,
            false,
            true,
            EXACT_VALUE_MIN
        ));
    }
}
