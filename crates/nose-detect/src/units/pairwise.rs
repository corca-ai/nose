//! What another unit must share before the two are `exact`, besides the value.
use super::*;
use crate::exact_policy::{fill_from_source, SOURCE_MIN};
use nose_il::Symbol;

/// The outer names of a function, and whether they rest on its source.
pub(super) fn exact_terms(
    (il, interner, facts): (&Il, &Interner, &StrictFacts),
    (root, kind, name): (NodeId, UnitKind, Option<Symbol>),
    few: bool,
) -> Option<(OuterNames, bool)> {
    let name = name.map(|name| interner.resolve(name));
    outer_names(il, interner, facts, root, kind, name, few)
}

/// What is known about a unit before the question whether another one can be equal.
pub(super) struct Known<'a> {
    unused_params: &'a [Span],
    /// The definitions that its value takes over from outside.
    outside: &'a [(u32, u32)],
    proven: bool,
    /// The number of its syntax nodes.
    nodes: usize,
    /// Its value has unproven operations, which are bound to the outer names.
    has_unproven: bool,
}

impl<'a> Known<'a> {
    pub(super) fn new(
        (unused_params, outside): (&'a [Span], &'a [(u32, u32)]),
        proven: bool,
        nodes: usize,
        review: &Option<nose_normalize::ReviewValueFingerprint>,
    ) -> Self {
        Self {
            unused_params,
            outside,
            proven,
            nodes,
            has_unproven: review.is_some(),
        }
    }
}

/// A construct that lowering does not read is one value however much code it holds. A function
/// with too few values can still equal one with the same source, so its `value` is filled up.
pub(super) fn conditions(
    ctx: &UnitExtractCtx<'_>,
    unit: &UnitRoot,
    known: &Known<'_>,
    value: &mut Vec<u64>,
) -> (UnreadDigest, Option<OuterNames>) {
    let span = ctx.il.node(unit.root).span;
    let range = (span.start_byte, span.end_byte);
    let name = unit.name.map(|name| ctx.interner.symbol_hash(name));
    let mut unread = UnreadDigest::of(&ctx.il.unread, range, known.unused_params, name);
    unread.add_outside(ctx.il, range, known.unused_params, known.outside);
    let rich = exact_value_rich(value.len());
    // The values do not show that `x.into()` does what the type of its result says.
    let chooses = || crate::strict_exact::chooses_by_type(ctx.il, ctx.interner, unit.root);
    let open = if rich {
        !known.proven || chooses()
    } else {
        known.nodes >= SOURCE_MIN
    };
    let mut needs_more = open && unit.fragment_kind.is_none();
    // A proven function without the terms would be `exact` with too many.
    let may_wait = rich && !known.proven && !known.has_unproven;
    if let Some(deferred) = ctx.deferred.filter(|_| may_wait) {
        if needs_more && matches!(unit.kind, UnitKind::Function | UnitKind::Method) {
            let unit = DeferredUnit::new(unit, value, &unread);
            deferred.borrow_mut().push(unit);
            needs_more = false;
        }
    }
    let outer = needs_more
        .then(|| {
            let file = (ctx.il, ctx.interner, ctx.facts);
            exact_terms(file, (unit.root, unit.kind, unit.name), !rich)
        })
        .flatten();
    let outer = outer.and_then(|(outer, by_source)| {
        if !rich && by_source {
            fill_from_source(value, outer.names);
        }
        (rich || by_source).then_some(outer)
    });
    if known.proven && rich || outer.is_some() {
        let words = &ctx.facts.protocol;
        unread.protocol = words.digest(ctx.il, unit.root, ctx.interner, ctx.value_context);
    }
    (unread, outer)
}
