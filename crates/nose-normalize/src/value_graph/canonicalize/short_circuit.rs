//! Operand order of Boolean `and`/`or` whose operands can fail.

use super::super::*;

/// A value whose failure makes an operand fail. The flag marks the reads of a collection at
/// constant indices, which count as one point: see [`Builder::own_failure_point`].
pub(in crate::value_graph) type FailurePoint = (ValueId, bool);

impl<'a> Builder<'a> {
    /// Sort the leaves of a Boolean `and`/`or` chain as far as short-circuiting allows.
    ///
    /// `i < len(a) and a[i] == k` guards the read: swapped, it raises. Two neighbours may
    /// trade places only when they fail on exactly the same inputs, which covers operands
    /// that cannot fail (`a < b and b < c`) and operands that read the same places
    /// (`p.x == 1 && p.y == 2`). Every maximal run of such leaves is sorted on its own.
    pub(super) fn sort_short_circuit_leaves(&mut self, leaves: &mut [ValueId]) {
        let failures: Vec<_> = leaves.iter().map(|&v| self.failure_points(v)).collect();
        let mut start = 0;
        while start < leaves.len() {
            let mut end = start + 1;
            while end < leaves.len()
                && failures[start].is_some()
                && failures[end] == failures[start]
            {
                end += 1;
            }
            leaves[start..end].sort_unstable_by_key(|&v| self.vhash[v as usize]);
            start = end;
        }
    }

    /// The places whose failure makes evaluating `v` fail, or `None` when that set is
    /// unknown (a call, an opaque construct) or depends on a branch inside `v`.
    fn failure_points(&mut self, v: ValueId) -> Option<Vec<FailurePoint>> {
        if let Some(cached) = self.failure_points_cache.get(&v) {
            return cached.clone();
        }
        let points = self.compute_failure_points(v);
        self.failure_points_cache.insert(v, points.clone());
        points
    }

    fn compute_failure_points(&self, v: ValueId) -> Option<Vec<FailurePoint>> {
        let mut always = FxHashSet::default();
        let mut sometimes = FxHashSet::default();
        let mut seen = FxHashSet::default();
        let mut stack = vec![(v, false)];
        while let Some((n, conditional)) = stack.pop() {
            if !seen.insert((n, conditional)) {
                continue;
            }
            let node = &self.nodes[n as usize];
            if let Some(point) = self.own_failure_point(n)? {
                if conditional {
                    sometimes.insert(point);
                } else {
                    always.insert(point);
                }
            }
            let short_circuits = match node.op {
                ValOp::Phi => true,
                ValOp::Bin(op) => op == Op::And as u32 || op == Op::Or as u32,
                _ => false,
            };
            for (i, &arg) in node.args.iter().enumerate() {
                stack.push((arg, conditional || (short_circuits && i > 0)));
            }
        }
        if !sometimes.is_subset(&always) {
            return None;
        }
        let mut points: Vec<_> = always.into_iter().collect();
        points.sort_unstable();
        Some(points)
    }

    /// `Some(None)`: evaluating the node itself cannot fail. `Some(Some(p))`: it fails
    /// exactly when `p` does. `None`: unknown.
    ///
    /// `xs[0] > 0 and xs[1] > 0` may commute although a one-element list tells the orders
    /// apart: guards over fixed positions are taken to describe one record shape.
    pub(in crate::value_graph) fn own_failure_point(
        &self,
        v: ValueId,
    ) -> Option<Option<FailurePoint>> {
        let node = &self.nodes[v as usize];
        let receiver = node.args.first().map(|&receiver| (receiver, false));
        // JS reads fail only on a nullish receiver, never on a missing member. Elsewhere a
        // member read also fails on its receiver alone, unless members are looked up by name
        // at run time.
        let by_receiver = match node.op {
            ValOp::Field(_) => !matches!(self.il.meta.lang, Lang::Python | Lang::Ruby),
            ValOp::Index => self.is_js_like_lang(),
            _ => false,
        };
        match node.op {
            // A Rust field read is a place projection; it has no failing case.
            ValOp::Field(_) if self.il.meta.lang == Lang::Rust => Some(None),
            ValOp::Field(_) | ValOp::Index if by_receiver => Some(receiver),
            ValOp::Index if self.int_const_value(*node.args.get(1)?).is_some() => {
                Some(receiver.map(|(collection, _)| (collection, true)))
            }
            ValOp::Field(_) | ValOp::Index => Some(Some((v, false))),
            ValOp::Call(tag) if tag == builtin_tag(Builtin::Len) => Some(receiver),
            // `typeof x` is an operator that accepts every value.
            ValOp::Call(_)
                if self.is_js_like_lang()
                    && node.args.len() == 2
                    && self.is_free_name_value(node.args[0], "typeof") =>
            {
                Some(None)
            }
            ValOp::Bin(op)
                if matches!(
                    op_from_code(op),
                    Some(Op::Div | Op::Mod | Op::FloorDiv | Op::TrueDiv)
                ) && !self.is_js_like_lang() =>
            {
                let nonzero = node.args.get(1).is_some_and(|&d| {
                    matches!(
                        self.nodes[d as usize].op,
                        ValOp::Const { kind: ConstKind::Int, bits } if bits != 0
                    )
                });
                Some((!nonzero).then_some((v, false)))
            }
            ValOp::Opaque(_) if self.opaque_comparisons.contains(&v) => Some(None),
            ValOp::Call(_)
            | ValOp::Hof(_)
            | ValOp::Reduce(_)
            | ValOp::Formula(_)
            | ValOp::Opaque(_) => None,
            _ => Some(None),
        }
    }
}
