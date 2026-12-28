//! Hashes of whole IL subtrees, for constructs that are compared as they are written.
use super::imported_names::imported_name;
use super::*;
use nose_il::Variable;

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

    /// `expr`, which runs later or is not taken apart, over the values that it reads. Its hash
    /// numbers the variables by their places in it, so one more variable of the function around
    /// it changes nothing.
    pub(super) fn unevaluated(
        &mut self,
        expr: NodeId,
        env: &FxHashMap<u32, ValueId>,
    ) -> (u64, Vec<ValueId>) {
        let js = is_js(self.il);
        let mut variables: FxHashMap<Variable, (u32, u32)> = FxHashMap::default();
        let mut order = Vec::new();
        let mut hash = 0;
        for (node, variable) in self.il.mentions(expr) {
            if let Some(variable) = variable {
                let next = order.len() as u32;
                let (number, count) = variables.entry(variable).or_insert((next, 0));
                *count += 1;
                if *number == next {
                    order.push(variable);
                }
                hash = combine(hash, self.il.kind(node) as u64);
                hash = combine(hash, u64::from(*number));
            } else {
                hash = combine(hash, own_hash(self.il, self.interner, node, js));
            }
            hash = combine(hash, self.il.children(node).len() as u64);
        }
        let mut values = Vec::new();
        for variable in order.into_iter().filter(|it| it.function == 0) {
            let (number, count) = variables[&variable];
            let cid = variable.cid;
            if let Some(&value) = env.get(&cid) {
                values.push(value);
                hash = combine(hash, u64::from(number));
            } else if self.mentions_in_unit(cid) != count {
                // The function around it knows the variable, which has no value yet.
                hash = combine(combine(hash, u64::from(number)), 1 + u64::from(cid));
            }
        }
        (hash, values)
    }

    fn mentions_in_unit(&mut self, cid: u32) -> u32 {
        let mentions = self.unit_mentions.get_or_insert_with(|| {
            let mut mentions: FxHashMap<u32, u32> = FxHashMap::default();
            let unit = self.unit_root.unwrap_or(self.il.root);
            // The unit itself is no inner function.
            let parts = match self.il.kind(unit) {
                NodeKind::Func => self.il.children(unit),
                _ => std::slice::from_ref(&unit),
            };
            let all = parts.iter().flat_map(|&part| self.il.mentions(part));
            for variable in all.filter_map(|(_, variable)| variable) {
                if variable.function == 0 {
                    *mentions.entry(variable.cid).or_default() += 1;
                }
            }
            mentions
        });
        mentions.get(&cid).copied().unwrap_or(0)
    }

    /// The number of a variable without a value among those that the function has read so far.
    pub(super) fn unset_number(&mut self, cid: u32) -> u32 {
        let next = self.unset_numbers.len() as u32;
        *self.unset_numbers.entry(cid).or_insert(next)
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
    let js = is_js(il);
    let mut hashes = vec![0u64; il.nodes.len()];
    for i in 0..il.nodes.len() {
        let id = NodeId(i as u32);
        let mut h = own_hash(il, interner, id, js);
        for &child in il.children(id) {
            h = combine(h, hashes[child.0 as usize]);
        }
        hashes[i] = h;
    }
    hashes
}

fn is_js(il: &Il) -> bool {
    semantics(il.meta.lang)
        .modules()
        .js_like_shadowed_module_bindings()
}

fn own_hash(il: &Il, interner: &Interner, id: NodeId, js: bool) -> u64 {
    let node = il.node(id);
    let mut h = crate::node_tag_valued(node.kind, node.payload, interner);
    // The text of markup, which has no other shape than any text.
    if let (NodeKind::Lit | NodeKind::HtmlText | NodeKind::HtmlElement, Payload::Name(text)) =
        (node.kind, node.payload)
    {
        h = combine(h, interner.symbol_hash(text));
    }
    if let (NodeKind::Var, Payload::Name(name)) = (node.kind, node.payload) {
        h = combine(h, imported_name(il, interner, name).unwrap_or(0));
    }
    if js && matches!(node.payload, Payload::Op(Op::Eq | Op::Ne)) && is_loose(il, id) {
        h = combine(h, LOOSE_EQUALITY);
    }
    h
}
