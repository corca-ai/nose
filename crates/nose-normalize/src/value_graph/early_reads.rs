//! Reads that run before the test which should protect them.
//!
//! `x = p.f; if (!p) return` fails for a missing `p`, and `if (!p) return; x = p.f` does not. A
//! variable stands for its value, so both use the same `p.f` below the same condition. A marker
//! tells them apart: it says that `p.f` was read into a variable before `p` was tested.

use super::*;

/// Values one search may visit. What it misses gets no marker.
const SEARCH_BUDGET: usize = 64;

/// What makes a read fail, the read itself or its receiver, and an operand of the read.
pub(super) type EarlyRead = (ValueId, ValueId);

impl<'a> Builder<'a> {
    /// A variable now holds `value`.
    pub(super) fn note_early_reads(&mut self, value: ValueId) {
        let mut seen = FxHashSet::default();
        let mut stack = vec![value];
        while let Some(v) = stack.pop() {
            if seen.len() == SEARCH_BUDGET || !seen.insert(v) {
                continue;
            }
            let args = &self.nodes[v as usize].args;
            if let Some(Some((point, _))) = self.own_failure_point(v) {
                for &operand in args {
                    let constant = matches!(self.nodes[operand as usize].op, ValOp::Const { .. });
                    if !constant && !self.early_reads.contains(&(point, operand)) {
                        self.early_reads.push((point, operand));
                    }
                }
            }
            stack.extend(self.evaluated_operands(v));
        }
    }

    /// `cond` decides which code runs next.
    pub(super) fn mark_early_reads(&mut self, cond: ValueId) {
        if self.early_reads.is_empty() {
            return;
        }
        let tested = self.values_tested_by(cond);
        let reads = std::mem::take(&mut self.early_reads);
        let (early, other) = reads
            .into_iter()
            .partition(|(_, operand)| tested.contains(operand));
        self.early_reads = other;
        let early: Vec<EarlyRead> = early;
        for (point, operand) in early {
            let kind = self.sentinel_const(sentinel::READ_BEFORE_TEST);
            let marker = self.mk(ValOp::Call(0), vec![kind, point, operand]);
            self.mark_call(marker);
        }
    }

    /// The values that `cond` looks at itself. `p.kind == 3` reads a field of `p`, so it says
    /// nothing about a missing `p`.
    fn values_tested_by(&self, cond: ValueId) -> FxHashSet<ValueId> {
        let mut seen = FxHashSet::default();
        let mut stack = vec![cond];
        while let Some(v) = stack.pop() {
            if seen.len() == SEARCH_BUDGET || !seen.insert(v) {
                continue;
            }
            // `v, ok := m[k]` in Go: such a read of a missing key does not fail.
            let go_lookup = self.il.meta.lang == Lang::Go
                && matches!(self.nodes[v as usize].op, ValOp::Bin(op) if op == Op::In as u32);
            if !go_lookup && !matches!(self.own_failure_point(v), Some(Some(_))) {
                stack.extend(&self.nodes[v as usize].args);
            }
        }
        seen
    }

    /// The operands of `v` that are evaluated whenever `v` is.
    fn evaluated_operands(&self, v: ValueId) -> &[ValueId] {
        let node = &self.nodes[v as usize];
        let first_only = match node.op {
            ValOp::Phi => true,
            ValOp::Bin(op) => op == Op::And as u32 || op == Op::Or as u32,
            _ => false,
        };
        match node.args.get(..1) {
            Some(first) if first_only => first,
            _ => &node.args,
        }
    }
}
