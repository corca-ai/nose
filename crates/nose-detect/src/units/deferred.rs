//! What a function must share with another to be `exact` costs more than it is mostly worth: few
//! functions have the value of another one. So an analysis of many files first collects the values
//! and looks at the rest only where two are equal.
use super::pairwise::exact_terms;
use super::*;
use nose_il::Symbol;
use rustc_hash::FxHashMap;

/// A function that can only be `exact` if another one shares its value and more.
pub(super) struct DeferredUnit {
    pub(super) root: NodeId,
    pub(super) kind: UnitKind,
    pub(super) name: Option<Symbol>,
    /// Equal for units that may be equal.
    pub(super) key: u64,
}

impl DeferredUnit {
    pub(super) fn new(unit: &UnitRoot, value: &[u64], unread: &UnreadDigest) -> Self {
        let mix = |hash, next: &u64| nose_il::unread_hash(hash, *next);
        Self {
            root: unit.root,
            kind: unit.kind,
            name: unit.name,
            key: value.iter().fold(unread.binding, mix),
        }
    }
}

/// The units of a file, and what a later step may still want to know.
#[derive(Default)]
pub(crate) struct Extracted {
    pub(crate) units: Vec<UnitFeat>,
    pub(crate) value_context: Option<nose_normalize::ValueFingerprintContext>,
    /// Units whose terms for `exact` are still missing, with their places in `units`.
    pub(super) deferred: Vec<(usize, DeferredUnit)>,
}

impl Extracted {
    /// What the missing terms of the units of `il` need, if there are any. It was made from `raw`.
    pub(crate) fn defer(&mut self, il: Il, raw: &Il) -> Option<DeferredExact> {
        DeferredExact::new(il, raw, self)
    }
}

/// The functions of one file that wait, and what tells the rest about them.
pub(crate) struct DeferredExact {
    il: Il,
    /// How much evidence is only in the raw file while the units wait.
    left: usize,
    /// Whether the units were read with a [`nose_normalize::ValueFingerprintContext`].
    has_context: bool,
    /// With their places among the units of the file.
    units: Vec<(usize, DeferredUnit)>,
}

/// How many functions have the same key.
pub(crate) type SharedValues = FxHashMap<u64, u32>;

impl DeferredExact {
    pub(super) fn new(mut il: Il, raw: &Il, extracted: &mut Extracted) -> Option<Self> {
        let units = std::mem::take(&mut extracted.deferred);
        if units.is_empty() {
            return None;
        }
        let left = il.forget(raw);
        Some(Self {
            il,
            left,
            has_context: extracted.value_context.is_some(),
            units,
        })
    }

    pub(crate) fn count(&self, shared: &mut SharedValues) {
        for (_, unit) in &self.units {
            *shared.entry(unit.key).or_default() += 1;
        }
    }

    /// Complete those of the `units` of this file that share their value.
    pub(crate) fn finish(
        mut self,
        units: &mut [UnitFeat],
        raw: &Il,
        interner: &Interner,
        shared: &SharedValues,
    ) {
        self.units
            .retain(|(_, unit)| shared.get(&unit.key).is_some_and(|&count| count > 1));
        if self.units.is_empty() {
            return;
        }
        self.il.recall(raw, self.left);
        let facts = StrictFacts::collect(&self.il, interner);
        let context = || nose_normalize::ValueFingerprintContext::new(&self.il, interner);
        let context = self.has_context.then(context);
        for (at, deferred) in &self.units {
            let unit = &mut units[*at];
            let terms = exact_terms(
                (&self.il, interner, &facts),
                (deferred.root, deferred.kind, deferred.name),
                false,
            );
            unit.outer = terms.map(|(outer, _)| outer);
            if unit.outer.is_some() {
                unit.unread.protocol =
                    facts
                        .protocol
                        .digest(&self.il, deferred.root, interner, context.as_ref());
            }
        }
    }
}
