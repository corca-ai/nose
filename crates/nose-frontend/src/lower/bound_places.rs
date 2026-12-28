//! The guard of a `match` arm runs before the arm's own assignments. It reads a name that the
//! pattern binds as the part of the matched value that the name stands for.

use super::*;

/// Run `lower` with each name in `places` standing for its node.
pub(crate) fn with_bound_places<T>(
    lo: &mut Lowering,
    places: Vec<(Symbol, NodeId)>,
    lower: impl FnOnce(&mut Lowering) -> T,
) -> T {
    let outer = lo.bound_places.clone();
    lo.bound_places.extend(places);
    let lowered = lower(lo);
    lo.bound_places = outer;
    lowered
}

/// `name` where it is read: a place that a pattern gave it, or what [`name_place`] makes of it.
pub(crate) fn read_name(lo: &mut Lowering, name: &str, span: Span) -> NodeId {
    match lo.bound_places.get(&lo.sym(name)) {
        Some(&place) => place,
        None => name_place(lo, name, span),
    }
}
