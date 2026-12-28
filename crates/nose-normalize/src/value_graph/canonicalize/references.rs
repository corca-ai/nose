use super::super::*;

impl<'a> Builder<'a> {
    /// `value` and all values it is computed from, each once. What the variables of a loop get in a
    /// later round is not among them, unlike in [`Self::values_in`].
    pub(in crate::value_graph) fn values_below(
        &self,
        value: ValueId,
    ) -> impl Iterator<Item = ValueId> + '_ {
        let mut seen = FxHashSet::default();
        let mut stack = vec![value];
        std::iter::from_fn(move || loop {
            let value = stack.pop()?;
            if seen.insert(value) {
                stack.extend(&self.nodes[value as usize].args);
                return Some(value);
            }
        })
    }

    /// Whether `target` appears anywhere in `v`'s value subgraph (DAG-safe).
    pub(in crate::value_graph) fn references(&self, v: ValueId, target: ValueId) -> bool {
        self.values_below(v).any(|value| value == target)
    }
    pub(in crate::value_graph) fn references_cached(
        &self,
        v: ValueId,
        target: ValueId,
        cache: &mut ReductionCache,
    ) -> bool {
        let key = (v, target);
        if let Some(&cached) = cache.references.get(&key) {
            return cached;
        }
        let result = self.references(v, target);
        cache.references.insert(key, result);
        result
    }
    pub(in crate::value_graph) fn references_any_cached(
        &self,
        v: ValueId,
        targets: &[ValueId],
        cache: &mut ReductionCache,
    ) -> bool {
        targets
            .iter()
            .copied()
            .any(|target| self.references_cached(v, target, cache))
    }
}
