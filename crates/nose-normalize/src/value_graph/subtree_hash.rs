//! Hashes of whole IL subtrees, for constructs that are compared as they are written.
use super::*;

impl<'a> Builder<'a> {
    pub(super) fn valued_subtree_hash(&mut self, expr: NodeId) -> u64 {
        let (il, interner) = (self.il, self.interner);
        let hashes = match self.shared_valued_subtree_hashes {
            Some(shared) => shared.get_or_init(|| valued_subtree_hashes(il, interner)),
            None => self
                .valued_subtree_hash
                .get_or_insert_with(|| valued_subtree_hashes(il, interner)),
        };
        hashes.get(expr.0 as usize).copied().unwrap_or(0)
    }

    pub(super) fn source_salted_hash(&mut self, expr: NodeId, tag: u64) -> u64 {
        let span = self.il.node(expr).span;
        let mut h = combine(tag, self.valued_subtree_hash(expr));
        if let Some(ids) = &mut self.occurrence_ids {
            let next = ids.len() as u64;
            h = combine(h, *ids.entry(span).or_insert(next));
        } else {
            h = combine(h, span.file.0 as u64);
            h = combine(h, span.start_byte as u64);
            h = combine(h, span.end_byte as u64);
            h = combine(h, span.start_line as u64);
            h = combine(h, span.end_line as u64);
        }
        self.unproven_keys.insert(h);
        h
    }

    /// An operation that nose does not know, over the values that it reads: the source alone names
    /// variables, not what they hold.
    pub(super) fn source_salted_opaque(
        &mut self,
        expr: NodeId,
        tag: u64,
        env: &FxHashMap<u32, ValueId>,
    ) -> ValueId {
        let salt = self.source_salted_hash(expr, tag);
        let read = self.captured_values(expr, env);
        self.mk(ValOp::Opaque(salt), read)
    }
}

/// `==` in JavaScript, which has the same operator as `===` here.
const LOOSE_EQUALITY: u64 = 0x4C4F_4F53_4531;

fn is_loose(il: &Il, comparison: NodeId) -> bool {
    use nose_il::SourceOperatorKind::{LooseEquality, LooseInequality};
    let source = source_operator_at_node(il, comparison);
    matches!(source, Some(LooseEquality | LooseInequality))
}

/// Per node: its kind, literals and operators and those below it.
pub(super) fn valued_subtree_hashes(il: &Il, interner: &Interner) -> Vec<u64> {
    let js = semantics(il.meta.lang)
        .modules()
        .js_like_shadowed_module_bindings();
    let mut hashes = vec![0u64; il.nodes.len()];
    for i in 0..il.nodes.len() {
        let id = NodeId(i as u32);
        let node = il.node(id);
        let mut h = crate::node_tag_valued(node.kind, node.payload, interner);
        // The text of markup, which has no other shape than any text.
        if let (NodeKind::Lit | NodeKind::HtmlText | NodeKind::HtmlElement, Payload::Name(text)) =
            (node.kind, node.payload)
        {
            h = combine(h, interner.symbol_hash(text));
        }
        if js && matches!(node.payload, Payload::Op(Op::Eq | Op::Ne)) && is_loose(il, id) {
            h = combine(h, LOOSE_EQUALITY);
        }
        for &child in il.children(id) {
            h = combine(h, hashes[child.0 as usize]);
        }
        hashes[i] = h;
    }
    hashes
}
