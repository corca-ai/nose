//! What another unit must share before the two are `exact`, besides the value.
use super::*;
use crate::exact_policy::{fill_from_source, SOURCE_MIN};

/// A construct that lowering does not read is one value however much code it holds. A function
/// with too few values can still equal one with the same source, so its `value` is filled up.
pub(super) fn conditions(
    ctx: &UnitExtractCtx<'_>,
    unit: &UnitRoot,
    unused_params: &[Span],
    (proven, nodes): (bool, usize),
    value: &mut Vec<u64>,
) -> (UnreadDigest, Option<OuterNames>) {
    let span = ctx.il.node(unit.root).span;
    let range = (span.start_byte, span.end_byte);
    let name = unit.name.map(|name| ctx.interner.symbol_hash(name));
    let mut unread = UnreadDigest::of(&ctx.il.unread, range, unused_params, name);
    let rich = exact_value_rich(value.len());
    let open = if rich { !proven } else { nodes >= SOURCE_MIN };
    let needs_more = open && unit.fragment_kind.is_none();
    let name = unit.name.map(|name| ctx.interner.resolve(name));
    let outer = needs_more
        .then(|| {
            let few = !rich;
            outer_names(
                ctx.il,
                ctx.interner,
                ctx.facts,
                unit.root,
                unit.kind,
                name,
                few,
            )
        })
        .flatten();
    let outer = outer.and_then(|(outer, by_source)| {
        if !rich && by_source {
            fill_from_source(value, outer.names);
        }
        (rich || by_source).then_some(outer)
    });
    if proven && rich || outer.is_some() {
        let words = &ctx.facts.protocol;
        unread.protocol = words.digest(ctx.il, unit.root, ctx.interner, ctx.value_context);
    }
    (unread, outer)
}
