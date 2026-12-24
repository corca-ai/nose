//! Names that a Java method assigns but does not declare: fields without `this.`.

use super::*;

/// Lower `callable` with the names that it assigns but does not declare kept as outer places.
pub(super) fn with_outer_names<T>(
    lo: &mut Lowering,
    callable: TsNode,
    lower: impl FnOnce(&mut Lowering) -> T,
) -> T {
    let assigned = &JavaFileNames::of(lo, callable).assigned;
    let outer = crate::lower::names_assigned_in(assigned, callable);
    crate::lower::with_names(lo, outer, lower)
}

/// A plain name. One that the method assigns but does not declare is the field `this.name`, or
/// an outer place when the class around the method does not declare it.
pub(super) fn lower_name(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let name = lo.text(node);
    let symbol = lo.sym(name);
    let frame = lo.global_decls.last();
    if !frame.is_some_and(|assigned| assigned.contains(symbol))
        || JavaFileNames::of(lo, node)
            .declared
            .is_local(symbol, node.start_byte())
    {
        return lo.var(name, span);
    }
    let fields = lo.java_type_fields.last();
    if !fields.is_some_and(|fields| fields.contains_key(&symbol)) {
        return crate::lower::name_place(lo, name, span);
    }
    let this = lo.var("this", span);
    lo.add(NodeKind::Field, Payload::Name(symbol), span, &[this])
}
