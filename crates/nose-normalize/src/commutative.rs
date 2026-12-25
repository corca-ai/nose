//! Structural hashing utilities. Operand canonicalization for commutative
//! operators now lives in [`crate::algebra`] (which subsumes it); this module
//! retains [`subtree_hashes`] (a post-order structural fingerprint reused by
//! `cfg_norm` and the value graph) and [`node_tag`]. The arena is built
//! post-order (children precede parents), so a single forward pass suffices.

use crate::combine;
use nose_il::{Il, Interner, NodeId, NodeKind, Payload, HIDING_VARIABLE};

/// Structural hash of every node, indexed by `NodeId`. Identifier *names* are
/// hashed by their string content (via the interner) so the result is
/// reproducible across runs despite parallel interning; canonical ids are
/// alpha-invariant after the `alpha` pass has run.
pub fn subtree_hashes(il: &Il, interner: &Interner) -> Vec<u64> {
    per_node_hashes(il, interner, node_tag)
}

/// [`subtree_hashes`] that do not tell a hiding variable from the one it hides, for an order that
/// must not depend on the code around a copy.
pub(crate) fn subtree_shapes(il: &Il, interner: &Interner) -> Vec<u64> {
    per_node_hashes(il, interner, shape_tag)
}

/// An interner-INDEPENDENT content hash of `il`'s whole tree that RETAINS literal
/// values (via [`node_tag_valued`], unlike [`subtree_hashes`] whose `node_tag`
/// erases them). The detection-unit cache keys on this: it is stable across runs
/// (no interner-relative symbol ids leak in — names/literals resolve to content
/// hashes) yet distinguishes `{…: 1}` from `{…: 9}`, so a file whose post-resolve
/// IL changed (an inlined imported literal differs) gets a different key.
pub fn valued_tree_hash(il: &Il, interner: &Interner) -> u64 {
    per_node_hashes(il, interner, node_tag_valued)
        .into_iter()
        .fold(crate::SEED, combine)
}

/// Per-node structural hashes under a chosen `(kind, payload)` tagger. The arena
/// is post-order (children precede parents), so one forward pass interns each
/// node's hash from its already-computed children — the shared core of
/// [`subtree_hashes`] (shape, value-blind) and [`valued_tree_hash`] (value-keeping).
fn per_node_hashes(
    il: &Il,
    interner: &Interner,
    tag: fn(NodeKind, Payload, &Interner) -> u64,
) -> Vec<u64> {
    let n = il.nodes.len();
    let mut hashes = vec![0u64; n];
    for i in 0..n {
        let node = il.node(NodeId(i as u32));
        let mut h = tag(node.kind, node.payload, interner);
        for &c in il.children(NodeId(i as u32)) {
            h = combine(h, hashes[c.0 as usize]);
        }
        hashes[i] = h;
    }
    hashes
}

/// A discriminant for `(kind, payload)`. Canonical ids (`Cid`) contribute their
/// value, so variable *identity* is preserved (alpha-invariantly): `x - y` and a
/// swapped-parameter `b - a` stay distinct, while two genuine clones converge.
/// Field names contribute a content hash (stable across runs), keeping
/// `obj.foo` ≠ `obj.bar`.
pub fn node_tag(kind: NodeKind, payload: Payload, interner: &Interner) -> u64 {
    let k = kind as u64;
    let p = match payload {
        Payload::None => 0,
        Payload::Op(op) => 1 + op as u64,
        Payload::Lit(c) => 100 + c as u64,
        // Retained literal values: keep the *structural* tag identical to the
        // abstract class so shape similarity is unaffected — the concrete value
        // only discriminates inside the value-graph (the behavioral signal).
        Payload::LitInt(_) => 100 + nose_il::LitClass::Int as u64,
        Payload::LitBool(_) => 100 + nose_il::LitClass::Bool as u64,
        Payload::LitStr(_) => 100 + nose_il::LitClass::Str as u64,
        Payload::LitFloat(_) => 100 + nose_il::LitClass::Float as u64,
        Payload::Builtin(b) => 400 + b as u64,
        Payload::HoF(h) => 500 + h as u64,
        Payload::Loop(l) => 600 + l as u64,
        Payload::Cid(c) => 1_000_000 + c as u64,
        // Declarative LEAF VALUES (a CSS value token `Lit(Name)`, an `HtmlText` run)
        // abstract to a generic class for SHAPE, so the structural `near` channel scores
        // markup/style by STRUCTURE (a repeated component shell or rule shape with
        // different content/values is "similar"). Their EXACT value is not lost — it
        // lives in the declarative fingerprint (`css`/`html`), which reads the payload
        // directly, not this shape tag. Element/attribute/property/selector NAMES stay
        // value-specific (a `div` vs a `span`, `class` vs `src`, are structural).
        Payload::Name(_) if matches!(kind, NodeKind::Lit | NodeKind::HtmlText) => {
            100 + nose_il::LitClass::Str as u64
        }
        // A component (`<Select>`) has the shape of the element it is named after.
        Payload::Name(s)
            if kind == NodeKind::HtmlElement
                && interner
                    .resolve(s)
                    .starts_with(|c: char| c.is_ascii_uppercase()) =>
        {
            2_000_000 ^ nose_il::stable_symbol_hash(&interner.resolve(s).to_ascii_lowercase())
        }
        Payload::Name(s) => 2_000_000 ^ interner.symbol_hash(s),
    };
    combine(k.wrapping_mul(0xF00D), p)
}

/// Where the number of a variable counts the outer variables of the same name that it hides.
pub(crate) const HIDING_SHIFT: u32 = 24;

/// [`node_tag`] for comparing shapes: a variable that hides an outer one of the same name counts as
/// that one, so a copied block matches whether or not the code around it uses the name.
pub fn shape_tag(kind: NodeKind, payload: Payload, interner: &Interner) -> u64 {
    node_tag(kind, shape_payload(kind, payload, interner), interner)
}

/// [`node_tag_valued`] for comparing shapes, like [`shape_tag`].
pub fn shape_tag_valued(kind: NodeKind, payload: Payload, interner: &Interner) -> u64 {
    node_tag_valued(kind, shape_payload(kind, payload, interner), interner)
}

/// [`shape_tag`] for finding renamed copies: a name that is no canonical id, such as that of a
/// called function, a member or a type, counts as some name, like a literal counts as some literal.
/// What the names are is part of the value fingerprint, which exact matches compare.
pub fn renamed_shape_tag(kind: NodeKind, payload: Payload, interner: &Interner) -> u64 {
    match (kind, payload) {
        (NodeKind::Var | NodeKind::Field | NodeKind::Call, Payload::Name(_)) => {
            combine((kind as u64).wrapping_mul(0xF00D), 2_000_000)
        }
        // The name of unread syntax is its kind, for a literal followed by its text.
        (NodeKind::Raw, Payload::Name(name)) => {
            let name = interner.resolve(name);
            let kind_name = name.split(':').next().unwrap_or(name);
            let kind_hash = nose_il::stable_symbol_hash(kind_name);
            combine((kind as u64).wrapping_mul(0xF00D), 2_000_000 ^ kind_hash)
        }
        _ => shape_tag(kind, payload, interner),
    }
}

fn shape_payload(kind: NodeKind, payload: Payload, interner: &Interner) -> Payload {
    match payload {
        Payload::Cid(cid) => Payload::Cid(cid & ((1 << HIDING_SHIFT) - 1)),
        // Copied text is compared before the variables get their numbers.
        Payload::Name(name) if matches!(kind, NodeKind::Var | NodeKind::Param) => {
            let hiding = interner.resolve(name);
            // This runs for every name, and hardly any starts like that.
            if !hiding.starts_with(HIDING_VARIABLE) {
                return payload;
            }
            Payload::Name(interner.intern(hiding.trim_start_matches(HIDING_VARIABLE)))
        }
        payload => payload,
    }
}

/// Like [`node_tag`] but **value-sensitive** for literals: a retained int/bool/string
/// literal contributes its concrete value, not just its abstract class. The contiguous
/// copy-paste channel uses this so two *different* data tables (e.g. distinct HTML-entity
/// or locale maps — hundreds of distinct string constants) don't collapse into one long
/// "clone" the way they do under value-abstracted tags. Identifiers still go through the
/// alpha-renamed `Cid`/content-hashed `Name` path, so genuine identifier-renamed (Type-2)
/// copies still match; only literal *data* is now discriminated, matching how a raw-token
/// copy-paste detector (jscpd) behaves.
pub fn node_tag_valued(kind: NodeKind, payload: Payload, interner: &Interner) -> u64 {
    let p = match payload {
        Payload::LitInt(v) => combine(100 + nose_il::LitClass::Int as u64, v as u64),
        Payload::LitBool(b) => combine(100 + nose_il::LitClass::Bool as u64, b as u64),
        Payload::LitStr(h) => combine(100 + nose_il::LitClass::Str as u64, h),
        Payload::LitFloat(h) => combine(100 + nose_il::LitClass::Float as u64, h),
        other => return node_tag(kind, other, interner),
    };
    combine((kind as u64).wrapping_mul(0xF00D), p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hiding_variable_has_the_shape_of_the_outer_one_only() {
        let interner = Interner::new();
        let name = |hiding: usize| {
            let name = format!("{}v", HIDING_VARIABLE.repeat(hiding));
            Payload::Name(interner.intern(&name))
        };
        let shape = |payload| shape_tag_valued(NodeKind::Var, payload, &interner);
        let node = |payload| node_tag_valued(NodeKind::Var, payload, &interner);
        for (outer, inner) in [
            (Payload::Cid(3), Payload::Cid(3 + (1 << HIDING_SHIFT))),
            (name(0), name(1)),
            (name(0), name(2)),
        ] {
            assert_eq!(shape(outer), shape(inner));
            assert_ne!(node(outer), node(inner));
        }
    }
}
