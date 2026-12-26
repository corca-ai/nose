use super::*;

pub(super) fn exact_literal_safe(il: &Il, node: NodeId) -> bool {
    matches!(
        il.node(node).payload,
        Payload::LitInt(_)
            | Payload::LitBool(_)
            | Payload::LitStr(_)
            | Payload::LitFloat(_)
            | Payload::Lit(LitClass::Null)
    )
}

pub(super) fn strict_exact_safe_var(il: &Il, facts: &StrictFacts, node: NodeId) -> bool {
    match il.node(node).payload {
        Payload::Cid(_) => true,
        Payload::Name(name) => facts.exact_value_name(name) || facts.outer.read(name),
        _ => false,
    }
}

pub(super) fn strict_exact_nullish_global_safe(il: &Il, interner: &Interner, node: NodeId) -> bool {
    let (NodeKind::Var, Payload::Name(name)) = (il.kind(node), il.node(node).payload) else {
        return false;
    };
    let name = interner.resolve(name);
    let Some(contract) = nullish_global_contract(il.meta.lang, name) else {
        return false;
    };
    !contract.requires_unshadowed || asserted_unshadowed_global_symbol(il, node, contract.name)
}

pub(super) fn strict_exact_rust_option_none_safe(
    il: &Il,
    interner: &Interner,
    node: NodeId,
) -> bool {
    admitted_rust_option_none_sentinel_at_node(il, interner, node).is_some()
}

const SPOKEN_FOR: &[&str] = &[
    "async_block",
    "async_function",
    "await",
    "generator_function",
    "throwing_function",
    "try",
    "try!",
    "try?",
    "yield",
    "yield_from",
];

/// Raw nodes that say all there is to say about their source: a literal with escapes, whose name
/// has its language and text, and the operators that the value graph or `ProtocolWords` models.
pub(super) fn strict_exact_known_raw(il: &Il, interner: &Interner, node: NodeId) -> bool {
    let Payload::Name(name) = il.node(node).payload else {
        return false;
    };
    let name = interner.resolve(name);
    name.starts_with("string_literal:") || SPOKEN_FOR.contains(&name)
}

fn is_unnamed_seq(il: &Il, node: NodeId) -> bool {
    il.kind(node) == NodeKind::Seq && il.node(node).payload == Payload::None
}

/// Python's `x, (y, z) = ...` and `for x, y in ...` with nothing but variables.
pub(super) fn strict_exact_unpacks(il: &Il, node: NodeId) -> bool {
    fn only_variables(il: &Il, target: NodeId) -> bool {
        il.children(target).iter().all(|&part| {
            matches!(il.node(part).payload, Payload::Cid(_)) && il.kind(part) == NodeKind::Var
                || is_unnamed_seq(il, part) && only_variables(il, part)
        })
    }
    let target = il.children(node).first();
    il.meta.lang == Lang::Python
        && target.is_some_and(|&target| is_unnamed_seq(il, target) && only_variables(il, target))
}

/// Python's `xs[a:b]`.
pub(super) fn strict_exact_slices(il: &Il, node: NodeId) -> bool {
    let place = il.children(node).get(1);
    il.meta.lang == Lang::Python && place.is_some_and(|&place| is_unnamed_seq(il, place))
}

/// The first value of a variable that a C function keeps from one call to the next.
pub(super) fn strict_exact_own_static(il: &Il, interner: &Interner, node: NodeId) -> bool {
    il.meta.lang == Lang::C
        && matches!(il.node(node).payload, Payload::Name(name) if interner.resolve(name) == "\\c_static")
}

/// The classes that a handler catches are names like any other: `\\catch E , a :: F`.
pub(super) fn caught_names(il: &Il, interner: &Interner, node: NodeId) -> Vec<String> {
    let Payload::Name(tag) = il.node(node).payload else {
        return Vec::new();
    };
    let tag = interner.resolve(tag);
    let marker = nose_semantics::CAUGHT_TYPE_MARKER;
    let types = tag
        .strip_prefix('\\')
        .and_then(|tag| tag.strip_prefix(marker));
    let types = types.unwrap_or("").replace(' ', "");
    let names = types.split(|c: char| !c.is_alphanumeric() && !matches!(c, '_' | '$' | '.' | ':'));
    names
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect()
}

/// Ruby's `@@count`.
pub(super) fn strict_exact_class_variable(il: &Il, interner: &Interner, node: NodeId) -> bool {
    il.meta.lang == Lang::Ruby
        && matches!(il.node(node).payload, Payload::Name(name) if interner.resolve(name).starts_with("\\@@"))
}

pub(super) fn strict_exact_safe_seq(il: &Il, interner: &Interner, node: NodeId) -> bool {
    if let Payload::Name(tag) = il.node(node).payload {
        match interner.resolve(tag) {
            "own_property_guard" => {
                return strict_exact_own_property_guard_seq_safe(il, interner, node);
            }
            "record_guard" => return record_shape_guard_for_node(il, interner, node),
            _ => {}
        }
    }
    seq_surface_contract_for_node(il, interner, node)
        .is_some_and(|contract| contract.exact_tree_safe)
}

fn strict_exact_own_property_guard_seq_safe(il: &Il, interner: &Interner, node: NodeId) -> bool {
    own_property_guard_for_node(il, interner, node)
}
