//! Operators that work on strings and collections as well as on numbers.

use super::*;

impl<'a> Builder<'a> {
    /// Whether the operands of a `&`, `|` or `^` chain may trade places. When one operand is
    /// no collection, the others are not either, or the operator raises in every order.
    pub(super) fn bitwise_chain_commutes(&mut self, op: u32, operands: &[ValueId]) -> bool {
        let operators = semantics(self.il.meta.lang).operators();
        let ordered =
            op_from_code(op).is_some_and(|op| operators.combines_collections_in_order(op));
        !ordered || operands.iter().any(|&v| self.proven_non_concat(v))
    }

    /// Whether the result of `op` (neither `+` nor `*`) is never a string or a list.
    pub(super) fn never_yields_collection(&mut self, op: Op, args: &[ValueId]) -> bool {
        match (self.il.meta.lang, op) {
            // `fmt % x` formats; Ruby's `list << x` appends. The left operand decides.
            (Lang::Python | Lang::Ruby, Op::Mod | Op::FloorMod) | (Lang::Ruby, Op::Shl) => args
                .first()
                .is_some_and(|&left| self.proven_non_concat(left)),
            // Array difference, intersection and union. `Neg` is here because `a - b` is
            // stored as `a + (-b)`.
            (Lang::Ruby, Op::Sub | Op::Neg | Op::BitAnd | Op::BitOr) => {
                args.iter().any(|&arg| self.proven_non_concat(arg))
            }
            _ => true,
        }
    }
}
