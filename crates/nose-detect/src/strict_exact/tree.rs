use super::*;

pub(crate) fn function_binding_safe(
    il: &Il,
    interner: &Interner,
    facts: &StrictFacts,
    root: NodeId,
    node: NodeId,
) -> bool {
    if facts.decorated_definition_span(il.node(node).span) {
        return false;
    }
    match il.kind(node) {
        NodeKind::Raw
        | NodeKind::HoF
        | NodeKind::Lambda
        | NodeKind::Loop
        | NodeKind::Try
        | NodeKind::Throw => false,
        NodeKind::Func if node != root => false,
        NodeKind::Call => match il.node(node).payload {
            Payload::Builtin(builtin) => {
                admitted_builtin_semantics_at_call_with_interner(il, interner, node, builtin)
            }
            _ => false,
        },
        NodeKind::Seq => strict_exact_safe_seq(il, interner, node),
        NodeKind::Lit => exact_literal_safe(il, node),
        NodeKind::Var => {
            strict_exact_safe_var(il, facts, node)
                || strict_exact_nullish_global_safe(il, interner, node)
                || strict_exact_rust_option_none_safe(il, interner, node)
        }
        _ => il
            .children(node)
            .iter()
            .all(|&c| function_binding_safe(il, interner, facts, root, c)),
    }
}

pub(crate) fn strict_exact_safe_tree(
    il: &Il,
    interner: &Interner,
    facts: &StrictFacts,
    node: NodeId,
) -> bool {
    if facts.is_more_than_its_body(il.node(node).span) {
        return false;
    }
    let kids = il.children(node);
    let safe = |kids: &[NodeId]| {
        let mut kids = kids.iter();
        kids.all(|&kid| strict_exact_safe_tree(il, interner, facts, kid))
    };
    match il.kind(node) {
        NodeKind::Assign | NodeKind::Loop if strict_exact_unpacks(il, node) => safe(&kids[1..]),
        NodeKind::Index if strict_exact_slices(il, node) => {
            safe(&kids[..1]) && safe(il.children(kids[1]))
        }
        NodeKind::Seq if source_range_at_node(il, node).is_some() => safe(kids),
        NodeKind::Param if !kids.is_empty() && facts.outer.compares_parameters_of(il, node) => {
            let mut markers = kids.iter();
            note_names(il, facts, node);
            markers.all(|&marker| safe(il.children(marker)))
        }
        NodeKind::Raw => strict_exact_known_raw(il, interner, node) && safe(kids),
        NodeKind::Field => {
            strict_exact_safe_field(il, interner, facts, node).unwrap_or_else(|| safe(kids))
        }
        // Ruby `raise`/`rescue` exact recovery needs exception propagation,
        // rescue matching, ensure ordering, and non-local-control semantics.
        // Keep those boundaries closed without disabling existing exact
        // fragment contracts for other languages' direct throw/exit shapes.
        NodeKind::Try | NodeKind::Throw if il.meta.lang == Lang::Ruby => false,
        // Declarative (CSS) units are constant, deterministic, effect-free data. A rule
        // is exact-safe iff it has no unparsed (`Raw`) construct, so recurse into the
        // rule but treat a declaration / selector (whose leaves are constant value
        // tokens, lowered as `Lit(Name=raw text)`) as safe outright. So is the header of a
        // markup control, which the fingerprint compares verbatim.
        NodeKind::HtmlElement | NodeKind::HtmlControl if facts.open_markup.contains(&node) => false,
        NodeKind::CssRule | NodeKind::HtmlElement | NodeKind::HtmlControl => {
            il.children(node).iter().all(|&c| {
                il.kind(c) == NodeKind::Lit || strict_exact_safe_tree(il, interner, facts, c)
            })
        }
        NodeKind::CssDecl | NodeKind::CssSelector | NodeKind::HtmlAttr | NodeKind::HtmlText => true,
        NodeKind::Seq => strict_exact_safe_seq(il, interner, node) && safe(kids),
        NodeKind::Call => strict_exact_safe_call(il, interner, facts, node),
        NodeKind::HoF => strict_exact_safe_hof(il, interner, facts, node),
        NodeKind::Index
            if strict_exact_go_literal_zero_map_index_safe(il, interner, facts, node)
                || strict_exact_swift_default_subscript_index_safe(il, interner, facts, node) =>
        {
            true
        }
        NodeKind::BinOp if strict_exact_static_index_membership_safe(il, interner, facts, node) => {
            true
        }
        NodeKind::BinOp if matches!(il.node(node).payload, Payload::Op(Op::In)) => {
            strict_exact_in_membership_safe(il, interner, facts, node)
        }
        NodeKind::Lit => exact_literal_safe(il, node),
        NodeKind::Var => {
            strict_exact_safe_var(il, facts, node)
                || strict_exact_nullish_global_safe(il, interner, node)
                || strict_exact_rust_option_none_safe(il, interner, node)
        }
        _ => safe(kids),
    }
}

/// The answer for a field that stands for more than a part of its object.
fn strict_exact_safe_field(
    il: &Il,
    interner: &Interner,
    facts: &StrictFacts,
    node: NodeId,
) -> Option<bool> {
    let name = match il.node(node).payload {
        Payload::Name(name) => Some(name),
        _ => None,
    };
    // `static int calls = 0;` in a function belongs to that function alone.
    if strict_exact_own_static(il, interner, node) {
        return Some(false);
    }
    if nose_semantics::is_outer_place(il, interner, node) {
        return Some(name.is_some_and(|name| facts.outer.stored(name)));
    }
    if nose_semantics::is_caught_type_test(il, interner, node) {
        return (!caught_names_known(il, interner, facts, node)).then_some(false);
    }
    // `@@count` is another variable in each family of classes.
    strict_exact_class_variable(il, interner, node)
        .then(|| name.is_some_and(|name| facts.outer.read(name)))
}

fn caught_names_known(il: &Il, interner: &Interner, facts: &StrictFacts, node: NodeId) -> bool {
    let mut names = caught_names(il, interner, node).into_iter();
    names.all(|name| {
        outer::is_global(il, &name)
            || nose_il::is_language_name(il.meta.lang, &name)
            || facts.outer.read(interner.intern(&name))
    })
}

/// Note every name in the default of a parameter. The values do not show the default, so the name
/// of a constant does not say enough either.
fn note_names(il: &Il, facts: &StrictFacts, node: NodeId) {
    if let (NodeKind::Var, Payload::Name(name)) = (il.kind(node), il.node(node).payload) {
        facts.outer.read(name);
    }
    for &kid in il.children(node) {
        note_names(il, facts, kid);
    }
}
