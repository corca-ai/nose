mod assignment;
mod context;
mod loop_effect;
mod sequence;

use super::tree::{parent_of, subtree_spans_within};
use super::UnitRoot;
use crate::fragment::FragmentKind;
pub(in crate::units) use assignment::strict_exact_self_field_fragment_safe;
use assignment::{exact_assignment_fragment_kind, exact_function_body_self_field_fragment_root};
#[cfg(test)]
pub(in crate::units) use context::call_may_mutate_blocked_cid;
pub(crate) use context::top_level_statement_fragment_context_safe;
use loop_effect::exact_loop_effect_fragment_root;
use nose_il::{Il, Interner, NodeId, NodeKind, UnitKind, UnitOrigin};
use sequence::empty_or_single_direct_exact_statement_block;

/// Collect sub-function blocks and exact statement fragments in one DFS.
pub(super) fn collect_extra_unit_roots<'a>(
    il: &'a Il,
    root: NodeId,
    parents: &[Option<NodeId>],
    interner: &Interner,
    out: &mut Vec<UnitRoot<'a>>,
) {
    let mut candidates = ExtraUnitRoots {
        il,
        parents,
        interner,
        blocks: Vec::new(),
        exact: Vec::new(),
    };
    candidates.collect(root, &[], true);
    out.extend(candidates.blocks);
    for (root, header, kind) in candidates.exact {
        push_or_upgrade_exact_fragment_root(out, root, header, kind);
    }
}

struct ExtraUnitRoots<'a, 'b> {
    il: &'a Il,
    parents: &'b [Option<NodeId>],
    interner: &'b Interner,
    blocks: Vec<UnitRoot<'a>>,
    exact: Vec<(NodeId, &'a [NodeId], FragmentKind)>,
}

impl<'a> ExtraUnitRoots<'a, '_> {
    fn collect(&mut self, node: NodeId, header: &'a [NodeId], exact_enabled: bool) {
        let (il, interner) = (self.il, self.interner);
        let kids = il.children(node);
        let is_statement_if = il.kind(node) == NodeKind::If
            && kids
                .iter()
                .skip(1)
                .any(|&child| il.kind(child) == NodeKind::Block)
            && !nose_semantics::is_caught_type_test(il, interner, kids[0]);
        if matches!(il.kind(node), NodeKind::Loop | NodeKind::Try) || is_statement_if {
            self.blocks.push(UnitRoot {
                root: self.with_wrapper(node),
                header,
                kind: UnitKind::Block,
                name: None,
                origin: UnitOrigin::unknown(),
                fragment_kind: None,
            });
        }
        if exact_enabled && exact_fragment_candidate_node(il, node) {
            if let Some(contract) =
                crate::fragment::recognize::recognize_contract(il, node, self.parents, interner)
            {
                let kind = contract.kind;
                // The contract path is the production authority. Keep the old predicate
                // matrix as a debug-only differential guard while it remains in-tree.
                debug_assert!(
                    exact_statement_fragment_root(il, node, self.parents, interner)
                        .is_some_and(|predicate_kind| predicate_kind == kind),
                    "predicate path must agree with contract-first fragment production for {kind:?}"
                );
                self.exact.push((node, header, kind));
            }
        }
        let exact_enabled = exact_enabled && il.kind(node) != NodeKind::Lambda;
        for (at, &child) in kids.iter().enumerate() {
            self.collect(child, header_of(il, &kids[..at], child), exact_enabled);
        }
    }

    /// `async for` lowers to a `Raw` node with the loop as its only child. A unit that started at
    /// the loop would equal the plain `for`.
    fn with_wrapper(&self, node: NodeId) -> NodeId {
        match parent_of(self.parents, node) {
            Some(parent)
                if self.il.kind(parent) == NodeKind::Raw && self.il.children(parent) == [node] =>
            {
                parent
            }
            _ => node,
        }
    }
}

/// The statements that lowering hoisted out of the loop, `if` or `try` that they are written in.
/// Two regions of one source text differ when these differ, so they count as a part of `node`.
fn header_of<'a>(il: &Il, before: &'a [NodeId], node: NodeId) -> &'a [NodeId] {
    if !matches!(il.kind(node), NodeKind::Loop | NodeKind::If | NodeKind::Try) {
        return &[];
    }
    let span = il.node(node).span;
    let inside = |&&statement: &&NodeId| {
        let at = il.node(statement).span;
        at.file == span.file
            && span.start_byte <= at.start_byte
            && at.end_byte <= span.end_byte
            && at.start_byte < at.end_byte
    };
    &before[before.len() - before.iter().rev().take_while(inside).count()..]
}

fn exact_fragment_candidate_node(il: &Il, node: NodeId) -> bool {
    matches!(
        il.kind(node),
        NodeKind::Return
            | NodeKind::Throw
            | NodeKind::Assign
            | NodeKind::ExprStmt
            | NodeKind::If
            | NodeKind::Loop
            | NodeKind::Block
    )
}

fn push_or_upgrade_exact_fragment_root<'a>(
    out: &mut Vec<UnitRoot<'a>>,
    root: NodeId,
    header: &'a [NodeId],
    kind: FragmentKind,
) {
    if let Some(existing) = out.iter_mut().find(|candidate| candidate.root == root) {
        existing.fragment_kind = Some(kind);
    } else {
        out.push(UnitRoot {
            root,
            header,
            kind: UnitKind::Block,
            name: None,
            origin: UnitOrigin::unknown(),
            fragment_kind: Some(kind),
        });
    }
}

/// Classify `node` as an exact sub-function fragment root, or `None` if it is not one.
///
/// `Some(kind)` is returned for exactly the nodes the previous boolean recognizer
/// accepted (`true`); the [`FragmentKind`] names which recognizer branch matched. This
/// is the single dispatch that lowers the standalone shape predicates into the fragment
/// substrate (issue #33, step 1).
pub(crate) fn exact_statement_fragment_root(
    il: &Il,
    node: NodeId,
    parents: &[Option<NodeId>],
    interner: &Interner,
) -> Option<FragmentKind> {
    if !subtree_spans_within(il, node, il.node(node).span) {
        return None;
    }
    if exact_function_body_self_field_fragment_root(il, interner, parents, node) {
        return Some(FragmentKind::SelfFieldBody);
    }
    if !top_level_statement_fragment_context_safe(il, node, parents, interner) {
        return None;
    }
    let kids = il.children(node);
    match il.kind(node) {
        NodeKind::Return => (kids.len() == 1
            && !matches!(il.kind(kids[0]), NodeKind::Var | NodeKind::Lit))
        .then_some(FragmentKind::DirectReturn),
        NodeKind::Throw => (kids.len() == 1
            && !matches!(il.kind(kids[0]), NodeKind::Var | NodeKind::Lit))
        .then_some(FragmentKind::DirectThrow),
        NodeKind::Assign => exact_assignment_fragment_kind(il, interner, node),
        NodeKind::ExprStmt => {
            exact_expr_statement_fragment_root(il, node).then_some(FragmentKind::ExprEffect)
        }
        NodeKind::If => exact_conditional_fragment_root(il, interner, node)
            .then_some(FragmentKind::ConditionalGuard),
        NodeKind::Loop => {
            exact_loop_effect_fragment_root(il, interner, node).then_some(FragmentKind::LoopEffect)
        }
        _ => None,
    }
}

pub(super) fn exact_expr_statement_fragment_root(il: &Il, node: NodeId) -> bool {
    let kids = il.children(node);
    kids.len() == 1
        && !matches!(
            il.kind(kids[0]),
            NodeKind::Return
                | NodeKind::Throw
                | NodeKind::Break
                | NodeKind::Continue
                | NodeKind::Var
                | NodeKind::Lit
        )
}

pub(super) fn exact_conditional_fragment_root(il: &Il, interner: &Interner, node: NodeId) -> bool {
    let kids = il.children(node);
    if !(kids.len() == 2 || kids.len() == 3) {
        return false;
    }
    let mut has_exact_statement = false;
    for &branch in kids.iter().skip(1) {
        let Some(branch_has_exact_statement) =
            empty_or_single_direct_exact_statement_block(il, interner, branch)
        else {
            return false;
        };
        has_exact_statement |= branch_has_exact_statement;
    }
    has_exact_statement
}
