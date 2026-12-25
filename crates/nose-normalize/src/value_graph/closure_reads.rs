//! Variables that a function shares with the functions inside it.
//!
//! In `t.on(() => b); b = 2` the closure returns 2 when it runs later, so the store has an effect
//! even if the function around it never reads `b` again.

use super::*;

/// `[variable, value]`: a store to a variable that a closure reads.
const CLOSURE_VARIABLE_TAG: u64 = 0x434C_5641_5253;

/// A function whose inner function changes its variables.
const INNER_STORE_TAG: u64 = 0x494E_5354_4F52;

/// Where the first closure that names a variable starts, and how many such variables came before.
type ClosureReads = FxHashMap<u32, (u32, u32)>;

impl<'a> Builder<'a> {
    /// Note that `assign` stored `value` in the variable `cid`.
    pub(super) fn store_for_closures(&mut self, assign: NodeId, cid: u32, value: ValueId) {
        let scope = self.inline_stack.last().copied().or(self.unit_root);
        let Some(scope) = scope else {
            return;
        };
        if !self.closure_reads.contains_key(&scope) {
            let mut reads = ClosureReads::default();
            self.collect_closure_reads(scope, None, &mut reads);
            self.closure_reads.insert(scope, reads);
        }
        let Some(&(start, number)) = self.closure_reads[&scope].get(&cid) else {
            return;
        };
        if self.il.node(assign).span.start_byte > start {
            let number = self.int_const(number);
            let store = self.mk(ValOp::Opaque(CLOSURE_VARIABLE_TAG), vec![number, value]);
            self.push_effect(store);
        }
    }

    /// Several variables: `b, d = 2, 3`.
    pub(super) fn stores_for_closures(
        &mut self,
        assign: NodeId,
        target: NodeId,
        env: &FxHashMap<u32, ValueId>,
    ) {
        if self.il.kind(target) != NodeKind::Seq {
            return;
        }
        let mut written = Vec::new();
        crate::variable_writes::written_variables(self.il, target, &mut written);
        for cid in written {
            if let Some(&value) = env.get(&cid) {
                self.store_for_closures(assign, cid, value);
            }
        }
    }

    /// In `let p = 1; function k() { p = 2; } k(); return p` the IL keeps the store in `k` by the
    /// name of the variable, and nothing says that the call of `k` changes `p`. Such a function
    /// equals only one with the same code.
    pub(super) fn keep_order_around_inner_stores(&mut self, inner: NodeId) {
        let Some(root) = self.unit_root else {
            return;
        };
        if self.il.kind(inner) == NodeKind::Func && self.stores_outside(inner) {
            let tag = combine(INNER_STORE_TAG, self.valued_subtree_hash(root));
            let whole = self.mk(ValOp::Opaque(tag), vec![]);
            self.push_effect(whole);
        }
    }

    fn stores_outside(&self, node: NodeId) -> bool {
        let kids = self.il.children(node);
        let stores = self.il.kind(node) == NodeKind::Assign
            && kids.first().is_some_and(|&target| {
                nose_semantics::is_outer_place(self.il, self.interner, target)
            });
        stores || kids.iter().any(|&kid| self.stores_outside(kid))
    }

    /// `start` is the start of the outermost loop around `node`: a store in that loop may come
    /// after the closure of the iteration before.
    fn collect_closure_reads(&self, node: NodeId, start: Option<u32>, reads: &mut ClosureReads) {
        let own_start = self.il.node(node).span.start_byte;
        let kids = self.il.children(node);
        let start = match self.il.kind(node) {
            NodeKind::Loop => start.or(Some(own_start)),
            _ => start,
        };
        for &kid in kids {
            if self.il.kind(kid) == NodeKind::Lambda {
                // The callback of a known `map` or `filter` has run when the call returns.
                if self.il.kind(node) != NodeKind::HoF {
                    self.collect_names(
                        kid,
                        start.unwrap_or(self.il.node(kid).span.start_byte),
                        reads,
                    );
                }
            } else {
                self.collect_closure_reads(kid, start, reads);
            }
        }
    }

    fn collect_names(&self, node: NodeId, start: u32, reads: &mut ClosureReads) {
        if let (NodeKind::Var, Payload::Cid(cid)) = (self.il.kind(node), self.il.node(node).payload)
        {
            let number = reads.len() as u32;
            reads.entry(cid).or_insert((start, number));
        }
        for &kid in self.il.children(node) {
            self.collect_names(kid, start, reads);
        }
    }
}
