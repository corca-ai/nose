use super::exits::contains_unowned;
use super::*;

/// Guarded breaks nest the rest of an arm one level each; past this depth keep the source shape.
const MAX_GUARDED_BREAKS: u32 = 32;

/// One case group of a `switch`.
pub(crate) struct SwitchArm {
    /// One condition per case label.
    pub tests: Vec<NodeId>,
    /// Whether the group carries a `default` label.
    pub is_default: bool,
    pub body: Vec<NodeId>,
    pub span: Span,
    /// Whether control that reaches the end of `body` runs the next group (C, Java `case X:`,
    /// JS) instead of leaving the switch (Go, Java `case X ->`).
    pub falls_through: bool,
}

/// Lower a C-family `switch` (scrutinee in the `condition` field, case groups in
/// `body`) to an `if`/else-if chain. Case labels become `scrutinee == label`
/// conditions; a default label becomes the final `else`. Frontends supply only
/// which child nodes are case groups (`is_case`) and how to lower expressions and
/// statements.
pub(crate) fn switch_to_if_chain(
    lo: &mut Lowering,
    node: TsNode,
    is_case: impl Fn(&str) -> bool,
    mut lower_expr: impl FnMut(&mut Lowering, TsNode) -> NodeId,
    mut lower_stmt: impl FnMut(&mut Lowering, TsNode) -> Option<NodeId>,
) -> NodeId {
    let span = lo.span(node);
    let scrutinee = node
        .child_by_field_name("condition")
        .map(|c| lower_expr(lo, c))
        .unwrap_or_else(|| lo.empty_block(span));
    let cases = node
        .child_by_field_name("body")
        .map(Lowering::named_children)
        .unwrap_or_default();

    let mut arms: Vec<SwitchArm> = Vec::new();
    for case in cases {
        let case_span = lo.span(case);
        if !is_case(case.kind()) {
            if holds_case(case, &is_case) {
                // `#ifdef X case 3: … #endif`
                let test = lo.raw(case.kind(), case_span, &[]);
                arms.push(SwitchArm {
                    tests: vec![test],
                    is_default: false,
                    body: lower_stmt(lo, case).into_iter().collect(),
                    span: case_span,
                    falls_through: false,
                });
            } else if let Some(arm) = arms.last_mut() {
                // The C grammar ends a case group at a directive; what follows still belongs to it.
                arm.body.extend(lower_stmt(lo, case));
                arm.span = arm.span.merge(case_span);
            }
            // Before the first label, nothing runs.
            continue;
        }
        let (labels, body) = lower_switch_case(lo, case, &mut lower_expr, &mut lower_stmt);
        arms.push(SwitchArm {
            is_default: has_direct_token(case, "default")
                || Lowering::named_children(case).into_iter().any(|child| {
                    child.kind() == "switch_label" && first_named_non_comment(child).is_none()
                }),
            tests: switch_label_tests(lo, case_span, scrutinee, labels),
            body,
            span: case_span,
            falls_through: !has_direct_token(case, "->"),
        });
    }
    switch_arms_to_if_chain(lo, span, arms)
}

/// Whether `node`, a child of the switch body that is no case group, holds one of this switch.
fn holds_case(node: TsNode, is_case: &impl Fn(&str) -> bool) -> bool {
    Lowering::named_children(node).into_iter().any(|child| {
        is_case(child.kind()) || (child.kind() != "switch_statement" && holds_case(child, is_case))
    })
}

fn lower_switch_case<E, S>(
    lo: &mut Lowering,
    case: TsNode,
    lower_expr: &mut E,
    lower_stmt: &mut S,
) -> (Vec<NodeId>, Vec<NodeId>)
where
    E: FnMut(&mut Lowering, TsNode) -> NodeId,
    S: FnMut(&mut Lowering, TsNode) -> Option<NodeId>,
{
    let label = case.child_by_field_name("value").map(|value| value.id());
    let mut labels = Vec::new();
    let mut stmts = Vec::new();
    for child in Lowering::named_children(case) {
        if child.kind() == "switch_label" {
            for label in Lowering::named_children(child) {
                labels.push(lower_expr(lo, label));
            }
        } else if Some(child.id()) == label {
            labels.push(lower_expr(lo, child));
        } else if let Some(id) = lower_stmt(lo, child) {
            stmts.push(id);
        }
    }
    (labels, stmts)
}

/// Fold the case groups of a switch into nested `If`s, with the default group as the innermost
/// `else` wherever it is written. A `break` that leaves the switch is consumed here: kept as a
/// `Break`, it would leave the loop around the switch.
pub(crate) fn switch_arms_to_if_chain(
    lo: &mut Lowering,
    span: Span,
    arms: Vec<SwitchArm>,
) -> NodeId {
    let last = arms.iter().rposition(|arm| !arm.body.is_empty());
    let end = arms.last().map_or(span, |arm| arm.span);
    let mut branches = Vec::new();
    let mut default_block = None;
    let mut tests = Vec::new();
    let mut is_default = false;
    let mut group_start = None;
    for (index, arm) in arms.into_iter().enumerate() {
        let start = *group_start.get_or_insert(arm.span);
        tests.extend(arm.tests);
        is_default |= arm.is_default;
        let runs_next = arm.falls_through && last.is_some_and(|last| index < last);
        if arm.body.is_empty() && runs_next {
            continue; // `case A: case B: …` labels one group.
        }
        let (mut body, exit) = consume_switch_breaks(lo, &arm.body, 0);
        if exit.falls && runs_next {
            // The IL has no edge into the next arm, so stay closed.
            body.push(lo.raw("fallthrough_statement", arm.span, &[]));
        }
        let block = lo.add(NodeKind::Block, Payload::None, arm.span, &body);
        let cond = fold_or_conditions(lo, start.merge(arm.span), tests.drain(..));
        if std::mem::take(&mut is_default) {
            default_block = Some(block); // Labels beside `default` select the same group.
        } else if let Some(cond) = cond {
            // The first `If` is the switch. A later one holds only its own arm and those after it,
            // so a match of that tail must not claim the arms before it.
            let if_span = if branches.is_empty() {
                span
            } else {
                start.merge(end)
            };
            branches.push((if_span, cond, block));
        }
        group_start = None;
    }

    let mut rest = default_block;
    for (if_span, cond, block) in branches.into_iter().rev() {
        // Without a `default`, the last `If` has no `else`, like the `if` that it equals.
        let kids: Vec<NodeId> = [cond, block].into_iter().chain(rest).collect();
        rest = Some(lo.add(NodeKind::If, Payload::None, if_span, &kids));
    }
    rest.unwrap_or_else(|| lo.empty_block(span))
}

/// How control leaves a statement list inside a switch arm: past its end, or by `break`.
/// Neither means that every path returns, throws or jumps.
#[derive(Clone, Copy)]
struct ArmExit {
    falls: bool,
    breaks: bool,
}

/// Rewrite statements so that leaving the switch means reaching the end of the list:
/// `if (c) { a; break; } b; break;` becomes `if (c) { a } else { b }`. A break that needs a
/// copy of the code after it stays under a closed `switch_break` node.
fn consume_switch_breaks(
    lo: &mut Lowering,
    stmts: &[NodeId],
    depth: u32,
) -> (Vec<NodeId>, ArmExit) {
    let mut out = Vec::new();
    let mut exit = ArmExit {
        falls: true,
        breaks: false,
    };
    for (index, &stmt) in stmts.iter().enumerate() {
        // Once `exit.falls` is false, the rest is unreachable unless a label follows: it stays,
        // but its breaks no longer count as leaving the switch.
        let rest = &stmts[index + 1..];
        let kind = lo.b.kind(stmt);
        if kind == NodeKind::Break {
            exit.breaks |= exit.falls;
            exit.falls = false;
            return (out, exit);
        }
        if !contains_switch_break(lo, stmt) {
            out.push(stmt);
            exit.falls = exit.falls && falls_off_end(lo, stmt);
            continue;
        }
        let span = lo.b.node(stmt).span;
        let children = lo.b.children(stmt).to_vec();
        let rewritten = match (kind, children.as_slice()) {
            _ if depth >= MAX_GUARDED_BREAKS => None,
            (NodeKind::Block, inner) => {
                let (inner, inner_exit) = consume_switch_breaks(lo, inner, depth + 1);
                let block = lo.add(NodeKind::Block, Payload::None, span, &inner);
                // Such a block may be an `#ifdef X break; #endif`: what follows it can still run.
                (!inner_exit.breaks || rest.is_empty()).then_some((block, inner_exit))
            }
            (NodeKind::If, &[cond, then, ..]) => {
                let alternative = children.get(2).copied();
                rewrite_guarded_break(lo, span, [cond, then], alternative, rest, depth)
            }
            _ => None,
        };
        match rewritten {
            Some((stmt, inner_exit)) => {
                out.push(stmt);
                exit.breaks |= exit.falls && inner_exit.breaks;
                exit.falls = exit.falls && inner_exit.falls;
                // A rewritten `If` already holds the rest of the list.
                if kind == NodeKind::If {
                    return (out, exit);
                }
            }
            None => out.push(lo.raw("switch_break", span, &[stmt])),
        }
    }
    (out, exit)
}

/// Move the statements after a guarded break into the branch that still reaches them.
fn rewrite_guarded_break(
    lo: &mut Lowering,
    span: Span,
    [cond, then]: [NodeId; 2],
    alternative: Option<NodeId>,
    rest: &[NodeId],
    depth: u32,
) -> Option<(NodeId, ArmExit)> {
    let block_items = |lo: &Lowering, id: NodeId| match lo.b.kind(id) {
        NodeKind::Block => lo.b.children(id).to_vec(),
        _ => vec![id],
    };
    let then_items = block_items(lo, then);
    let else_items = alternative
        .map(|id| block_items(lo, id))
        .unwrap_or_default();
    let (mut then_body, mut then_exit) = consume_switch_breaks(lo, &then_items, depth + 1);
    let (mut else_body, mut else_exit) = consume_switch_breaks(lo, &else_items, depth + 1);
    if !rest.is_empty() {
        let mixed = |exit: ArmExit| exit.falls && exit.breaks;
        if mixed(then_exit) || mixed(else_exit) || (then_exit.falls && else_exit.falls) {
            return None;
        }
        let (rest, rest_exit) = consume_switch_breaks(lo, rest, depth + 1);
        if then_exit.falls {
            then_body.extend(rest);
            then_exit = rest_exit;
        } else if else_exit.falls {
            else_body.extend(rest);
            else_exit = rest_exit;
        }
    }
    let then = lo.add(
        NodeKind::Block,
        Payload::None,
        lo.b.node(then).span,
        &then_body,
    );
    let mut children = vec![cond, then];
    if alternative.is_some() || !else_body.is_empty() {
        let else_span = alternative.map_or(span, |id| lo.b.node(id).span);
        children.push(lo.add(NodeKind::Block, Payload::None, else_span, &else_body));
    }
    let exit = ArmExit {
        falls: then_exit.falls || else_exit.falls,
        breaks: then_exit.breaks || else_exit.breaks,
    };
    Some((lo.add(NodeKind::If, Payload::None, span, &children), exit))
}

/// A statement that always transfers control somewhere other than the end of the switch.
fn is_jump(lo: &Lowering, stmt: NodeId) -> bool {
    match (lo.b.kind(stmt), lo.b.payload(stmt)) {
        (NodeKind::Return | NodeKind::Throw | NodeKind::Continue, _) => true,
        (NodeKind::Seq | NodeKind::Raw, Payload::Name(tag)) => is_labeled_jump_tag(lo, tag),
        _ => false,
    }
}

fn is_labeled_jump_tag(lo: &Lowering, tag: Symbol) -> bool {
    let tag = lo.interner.resolve(tag);
    tag.ends_with("_labeled_break")
        || tag.ends_with("_labeled_continue")
        || tag == "c_goto"
        || tag.starts_with("go_goto ")
        || tag == "yield_statement"
}

/// Whether control can reach the statement after `stmt`, for a statement without a switch break.
fn falls_off_end(lo: &Lowering, stmt: NodeId) -> bool {
    match lo.b.kind(stmt) {
        NodeKind::Block => {
            lo.b.children(stmt)
                .iter()
                .all(|&child| falls_off_end(lo, child))
        }
        NodeKind::If => match lo.b.children(stmt) {
            &[_, then, alternative] => falls_off_end(lo, then) || falls_off_end(lo, alternative),
            _ => true,
        },
        _ => !is_jump(lo, stmt),
    }
}

/// Whether `node` holds an unlabeled `Break` that is not owned by a loop inside it. Nested
/// switches have consumed theirs already.
fn contains_switch_break(lo: &Lowering, node: NodeId) -> bool {
    contains_unowned(lo, node, NodeKind::Break)
}

fn switch_label_tests(
    lo: &mut Lowering,
    span: Span,
    scrutinee: NodeId,
    labels: Vec<NodeId>,
) -> Vec<NodeId> {
    labels
        .into_iter()
        .map(|label| {
            lo.add(
                NodeKind::BinOp,
                Payload::Op(Op::Eq),
                span,
                &[scrutinee, label],
            )
        })
        .collect()
}

pub(crate) fn fold_switch_labels(
    lo: &mut Lowering,
    span: Span,
    scrutinee: NodeId,
    labels: Vec<NodeId>,
) -> Option<NodeId> {
    let tests = switch_label_tests(lo, span, scrutinee, labels);
    fold_or_conditions(lo, span, tests)
}
