//! The types of number literals. `1L << n` and `1 << n`, or `x * 0.1f` and `x * 0.1`, compute
//! different values, so a literal keeps what its suffix says. Where the code around it converts
//! the value to a type of its own, as `long n = 0L` does, the suffix changes nothing.

use super::*;

/// The use of a number literal.
pub(crate) struct NumberUse<'t> {
    /// The literal with the parentheses and signs around it.
    pub(crate) value: TsNode<'t>,
    pub(crate) user: TsNode<'t>,
    /// Whether a `-` or `~` applies to the literal.
    pub(crate) is_negated: bool,
}

impl<'t> NumberUse<'t> {
    pub(crate) fn of(literal: TsNode<'t>) -> Option<Self> {
        let mut value = literal;
        let mut is_negated = false;
        loop {
            let user = value.parent()?;
            let operator = user.child_by_field_name("operator");
            let operator = operator.map_or("", |operator| operator.kind());
            match (user.kind(), operator) {
                ("parenthesized_expression", _) | ("unary_expression", "+") => {}
                ("unary_expression", "-" | "~") => is_negated = true,
                _ => {
                    return Some(Self {
                        value,
                        user,
                        is_negated,
                    })
                }
            }
            value = user;
        }
    }

    /// The operator of the expression that the literal is an operand of, if any.
    pub(crate) fn operator(&self) -> &'static str {
        let operator = self.user.child_by_field_name("operator");
        operator.map_or("", |operator| operator.kind())
    }

    pub(crate) fn is_field(&self, field: &str) -> bool {
        self.user.child_by_field_name(field) == Some(self.value)
    }
}

pub(crate) fn is_comparison(operator: &str) -> bool {
    matches!(operator, "==" | "!=" | "<" | "<=" | ">" | ">=")
}

pub(crate) fn is_hex_or_binary(digits: &str) -> bool {
    let prefix = digits.get(..2).unwrap_or_default();
    prefix.eq_ignore_ascii_case("0x") || prefix.eq_ignore_ascii_case("0b")
}

impl Lowering<'_> {
    /// An integer literal that has the type of its suffix.
    pub(crate) fn typed_int_lit(&mut self, digits: &str, suffix: &str, span: Span) -> NodeId {
        let value = self.int_lit(digits, span);
        self.tagged_operand(&format!("number {suffix}"), span, value)
    }

    /// A `float` literal without its suffix. `is_converted` tells that the code around it gives the
    /// value a type, which matters only for a number that both types hold exactly.
    pub(crate) fn single_float_lit(
        &mut self,
        digits: &str,
        span: Span,
        is_converted: bool,
    ) -> NodeId {
        let is_exact = |value: f64| f64::from(value as f32) == value;
        if is_converted && digits.parse().is_ok_and(is_exact) {
            return self.float_lit(digits, span);
        }
        self.float_lit(&format!("{digits}f"), span)
    }
}
