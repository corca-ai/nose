//! Keeps the elements of nested iterations over one source apart.
//!
//! `Elem(xs)` stands for "the current element of `xs`". In `for a in xs: for b in xs` both
//! variables would be that one node, so `a < b` equalled `a < a`; the same held for `i` and
//! `j` over one range. While an iteration over a source is active, a nested one gets element
//! and index nodes marked with its depth. A loop that is not nested keeps the plain form.

use super::super::*;

const NESTED_SOURCE_TAG: u64 = 0x4E45_5354_4544_5352;

impl<'a> Builder<'a> {
    /// The key of an element or index node for the source `base`, at the current depth.
    pub(super) fn iteration_key(&self, base: u64) -> u64 {
        let depth = self.active_sources.iter().filter(|&&k| k == base).count();
        if depth == 0 {
            base
        } else {
            combine(combine(NESTED_SOURCE_TAG, base), depth as u64)
        }
    }

    pub(super) fn bound_source(&self, bound: ValueId, cmp: ValueId) -> u64 {
        combine(self.vhash[bound as usize], self.vhash[cmp as usize])
    }

    /// Mark the sources behind the iteration variables bound to `values` as active. Pass the
    /// result to [`Self::leave_sources`] when the body is done.
    pub(in crate::value_graph) fn enter_sources(&mut self, values: &[ValueId]) -> usize {
        let from = self.active_sources.len();
        let sources = self.iteration_sources(values);
        self.active_sources.extend(sources);
        from
    }

    pub(in crate::value_graph) fn leave_sources(&mut self, from: usize) {
        self.active_sources.truncate(from);
    }

    /// The element of `coll` as the current loop binds it, seen from inside that loop.
    pub(in crate::value_graph) fn current_loop_elem(&mut self, coll: ValueId) -> ValueId {
        let inner = self.active_sources.split_off(self.loop_sources_from);
        let elem = self.elem(coll);
        self.active_sources.extend(inner);
        elem
    }

    /// Whether `value` holds an element or index of a source that is being iterated.
    pub(super) fn reads_active_source(&self, value: ValueId) -> bool {
        !self.active_sources.is_empty()
            && self
                .iteration_sources(&[value])
                .iter()
                .any(|source| self.active_sources.contains(source))
    }

    fn iteration_sources(&self, values: &[ValueId]) -> Vec<u64> {
        let mut sources = Vec::new();
        let mut seen = FxHashSet::default();
        let mut stack = values.to_vec();
        while let Some(v) = stack.pop() {
            if !seen.insert(v) {
                continue;
            }
            let node = &self.nodes[v as usize];
            let source = match (&node.op, &node.args[..]) {
                (ValOp::Elem(_) | ValOp::Idx(_), [coll]) => self.vhash[*coll as usize],
                (ValOp::Idx(_), [bound, cmp]) => self.bound_source(*bound, *cmp),
                (_, args) => {
                    stack.extend(args.iter().copied());
                    continue;
                }
            };
            if !sources.contains(&source) {
                sources.push(source);
            }
        }
        sources
    }

    /// The outermost elements and indices that `values` are computed from.
    pub(in crate::value_graph) fn source_elements(&self, values: &[ValueId]) -> Vec<ValueId> {
        let mut seen = FxHashSet::default();
        let mut stack: Vec<ValueId> = values.iter().rev().copied().collect();
        let mut elements = Vec::new();
        while let Some(v) = stack.pop() {
            if !seen.insert(v) {
                continue;
            }
            let node = &self.nodes[v as usize];
            if matches!(node.op, ValOp::Elem(_) | ValOp::Idx(_)) {
                elements.push(v);
            } else {
                stack.extend(node.args.iter().rev().copied());
            }
        }
        elements
    }

    /// A map whose values do not show the `elements` it runs over.
    pub(in crate::value_graph) fn source_bound_map(
        &mut self,
        contribution: ValueId,
        elements: Vec<ValueId>,
        predicate: Option<ValueId>,
    ) -> ValueId {
        let mut args = vec![contribution];
        args.extend(elements);
        args.extend(predicate);
        self.mk(ValOp::Opaque(SOURCE_INDEPENDENT_MAP_TAG), args)
    }

    /// `value` once per element of the sources in `elements`: what `sum(1 for x in xs)` adds.
    pub(in crate::value_graph) fn per_iteration(
        &mut self,
        value: ValueId,
        elements: Vec<ValueId>,
    ) -> ValueId {
        if elements.is_empty() {
            return value;
        }
        let repeated = self.source_bound_map(value, elements, None);
        self.elem(repeated)
    }
}
