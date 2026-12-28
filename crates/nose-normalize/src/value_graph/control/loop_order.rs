//! Which of two nested loops is the outer one.
//!
//! `for x in xs { for y in ys { p(x, y) } }` makes the same calls as with the loops swapped, but
//! in another order. When the inner loop goes through a part of the outer element, as in
//! `for y in x.parts`, the elements already say how the loops are nested.

use super::super::*;
use super::loop_results::IteratedSource;

impl Builder<'_> {
    /// Leave a loop over `sources`; `outer` are the elements that its outer loop had so far.
    pub(super) fn leave_nested_loop(
        &mut self,
        mut outer: Vec<ValueId>,
        sources: &[IteratedSource],
    ) {
        outer.append(&mut self.nested_elements);
        for source in sources {
            outer.push(source.element);
            if source.bound != source.element {
                outer.push(source.bound);
            }
        }
        outer.sort_unstable();
        outer.dedup();
        self.nested_elements = outer;
    }

    /// The elements of the current loop if `value` comes from a loop in it that does not depend
    /// on them.
    pub(super) fn outer_elements(
        &self,
        value: ValueId,
        sources: &[IteratedSource],
    ) -> Vec<ValueId> {
        let shown = self.values_in(value);
        let is_own = |element: &ValueId| {
            sources
                .iter()
                .any(|source| source.element == *element || source.bound == *element)
        };
        let independent = self.nested_elements.iter().any(|element| {
            shown.contains(element)
                && !is_own(element)
                && !self.values_in(*element).iter().any(is_own)
        });
        let mut elements: Vec<ValueId> = Vec::new();
        for source in sources.iter().filter(|_| independent) {
            if !elements.contains(&source.element) {
                elements.push(source.element);
            }
        }
        elements
    }

    /// Whether all the loop does, from the sink `from` on, is to return one constant when it
    /// finds something. It finds it in any order.
    pub(super) fn only_finds_something(&self, from: usize, calls: CallPoint) -> bool {
        let mut outcomes = self.sinks[from..]
            .iter()
            .filter(|sink| !matches!(sink.kind, SinkKind::Cond));
        let (Some(only), None) = (outcomes.next(), outcomes.next()) else {
            return false;
        };
        let mut value = only.value;
        while let (ValOp::Phi, &[_, found, _]) = (
            &self.nodes[value as usize].op,
            &self.nodes[value as usize].args[..],
        ) {
            value = found;
        }
        matches!(only.kind, SinkKind::Return)
            && matches!(self.nodes[value as usize].op, ValOp::Const { .. })
            && self.calls_made_since(calls).next().is_none()
    }
}
