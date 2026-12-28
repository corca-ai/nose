use super::fragments::collect_extra_unit_roots;
use crate::fragment::FragmentKind;
use nose_il::{Il, Interner, NodeId, NodeKind, Symbol, UnitKind, UnitOrigin};

#[derive(Clone, Copy)]
pub(super) struct UnitRoot<'a> {
    pub(super) root: NodeId,
    /// Statements that stand in the source of `root` but before it in the IL: `i = 0` of
    /// `for (i = 0; …)`, or `x := f()` of `if x := f(); x > 0`. See `fragments::header_of`.
    pub(super) header: &'a [NodeId],
    pub(super) kind: UnitKind,
    pub(super) name: Option<Symbol>,
    pub(super) origin: UnitOrigin,
    /// The exact-fragment classification, when this root was admitted as an exact
    /// sub-function fragment. `None` for ordinary function/method/class/block units.
    /// `Some(_)` is the authoritative "this is an exact fragment" signal.
    pub(super) fragment_kind: Option<FragmentKind>,
}

pub(super) fn collect_unit_roots<'a>(
    il: &'a Il,
    interner: &Interner,
    block_units: bool,
) -> (Vec<UnitRoot<'a>>, Option<Vec<Option<NodeId>>>) {
    let mut roots: Vec<UnitRoot> = il
        .units
        .iter()
        .map(|unit| UnitRoot {
            root: unit.root,
            header: &[],
            kind: unit.kind,
            name: unit.name,
            origin: unit.origin,
            fragment_kind: None,
        })
        .collect();
    let parents = if block_units {
        let parents = super::tree::build_parent_index(il);
        let declared = roots.len();
        collect_extra_unit_roots(il, il.root, &parents, interner, &mut roots);
        drop_suppressed_parts(il, &mut roots, declared);
        Some(parents)
    } else {
        None
    };
    (roots, parents)
}

/// Drop the blocks and fragments of a unit that an inline marker removed. Parts of a
/// remaining unit nested inside it stay, like that unit itself.
fn drop_suppressed_parts(il: &Il, roots: &mut Vec<UnitRoot>, declared: usize) {
    if il.suppressed.is_empty() {
        return;
    }
    let units: Vec<(u32, u32)> = roots[..declared]
        .iter()
        .map(|unit| {
            let span = il.node(unit.root).span;
            (span.start_byte, span.end_byte)
        })
        .collect();
    let innermost = |spans: &[(u32, u32)], at: (u32, u32)| {
        let around = spans.iter().filter(|s| s.0 <= at.0 && at.1 <= s.1);
        around.map(|s| s.1 - s.0).min()
    };
    let mut index = 0;
    roots.retain(|part| {
        index += 1;
        if index <= declared {
            return true;
        }
        let mut content = part.root;
        // `const f = () => …` is the declaration of the unit, not code around it.
        while let (NodeKind::Assign, Some(&value)) = (il.kind(content), il.children(content).last())
        {
            content = value;
        }
        let span = il.node(content).span;
        let at = (span.start_byte, span.end_byte);
        innermost(&il.suppressed, at)
            .is_none_or(|removed| innermost(&units, at).is_some_and(|kept| kept < removed))
    });
}

pub(super) fn value_fingerprint_context_for_roots(
    il: &Il,
    interner: &Interner,
    root_count: usize,
) -> Option<nose_normalize::ValueFingerprintContext> {
    // Without it, each constant of the file would be looked for in the whole file.
    let has_many_statements = || il.children(il.root).len() > 32;
    (root_count > 1 || has_many_statements())
        .then(|| nose_normalize::ValueFingerprintContext::new(il, interner))
}
