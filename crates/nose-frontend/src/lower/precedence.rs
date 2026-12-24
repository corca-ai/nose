//! Groups binary operators by the precedence of the language, for grammars that do not.

use super::Lowering;
use nose_il::{NodeId, Span};
use tree_sitter::Node as TsNode;

/// Operators with a higher `level` are applied first.
#[derive(Clone, Copy)]
pub(crate) struct Precedence {
    pub(crate) level: u8,
    pub(crate) right_associative: bool,
}

/// One part of an expression in source order. A parenthesized expression is an `Operand`, so
/// it keeps its own grouping.
pub(crate) enum OperatorPart<'t> {
    Operand(TsNode<'t>),
    /// Applies to the next operand only: `-a + b` is `(-a) + b`.
    Prefix(TsNode<'t>),
    Infix {
        /// The syntax node that holds the operator; the grammar's operands in it are not used.
        node: TsNode<'t>,
        precedence: Precedence,
        /// The `b` of `a ? b : c`.
        middle: Option<TsNode<'t>>,
    },
}

/// `apply` gets the syntax node of an operator and its operands, in source order.
pub(crate) fn group_operators<'t>(
    lo: &mut Lowering,
    parts: &[OperatorPart<'t>],
    lower_operand: fn(&mut Lowering, TsNode) -> NodeId,
    apply: fn(&mut Lowering, TsNode<'t>, Span, &[NodeId]) -> NodeId,
) -> Option<NodeId> {
    struct Pending<'t> {
        node: TsNode<'t>,
        precedence: Precedence,
        middle: Option<NodeId>,
    }
    fn reduce<'t>(
        lo: &mut Lowering,
        operator: &Pending<'t>,
        values: &mut Vec<(NodeId, Span)>,
        apply: fn(&mut Lowering, TsNode<'t>, Span, &[NodeId]) -> NodeId,
    ) -> Option<()> {
        let (right, right_span) = values.pop()?;
        let (left, left_span) = values.pop()?;
        let span = left_span.merge(right_span);
        let value = match operator.middle {
            Some(middle) => apply(lo, operator.node, span, &[left, middle, right]),
            None => apply(lo, operator.node, span, &[left, right]),
        };
        values.push((value, span));
        Some(())
    }

    let mut prefixes: Vec<TsNode> = Vec::new();
    let mut operators: Vec<Pending> = Vec::new();
    let mut values: Vec<(NodeId, Span)> = Vec::new();
    for part in parts {
        match *part {
            OperatorPart::Prefix(node) => prefixes.push(node),
            OperatorPart::Operand(node) => {
                let mut value = lower_operand(lo, node);
                let mut span = lo.span(node);
                while let Some(prefix) = prefixes.pop() {
                    let start = lo.span(prefix);
                    span.start_byte = start.start_byte;
                    span.start_line = start.start_line;
                    value = apply(lo, prefix, span, &[value]);
                }
                values.push((value, span));
            }
            OperatorPart::Infix {
                node,
                precedence,
                middle,
            } => {
                while let Some(before) = operators.pop() {
                    let same = before.precedence.level == precedence.level;
                    if before.precedence.level < precedence.level
                        || (same && precedence.right_associative)
                    {
                        operators.push(before);
                        break;
                    }
                    reduce(lo, &before, &mut values, apply)?;
                }
                let middle = middle.map(|middle| lower_operand(lo, middle));
                operators.push(Pending {
                    node,
                    precedence,
                    middle,
                });
            }
        }
    }
    while let Some(operator) = operators.pop() {
        reduce(lo, &operator, &mut values, apply)?;
    }
    values.pop().map(|(value, _)| value)
}
