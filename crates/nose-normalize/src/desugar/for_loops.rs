//! C-style `for` → `while`, with the update on every path to the next iteration.
//!
//! `continue` in a `for` still runs the update, so appending the update to the body is only
//! right for a body without one. `if c { A; continue } B` is rebuilt as `if c { A } else { B }`,
//! which leaves one update after the body. A `continue` that has no such form (inside a `try`,
//! or in a branch that can also fall through) gets its own copy of the update.

use super::Rebuilder;
use nose_il::{Il, LoopKind, NodeId, NodeKind, Op, Payload, Span};

impl Rebuilder<'_> {
    /// `[init, cond, update, body]` → `while(cond) { body; update }`. The caller places `init`.
    pub(super) fn while_from_for(&mut self, kids: &[NodeId], span: Span) -> NodeId {
        let (update, body) = (kids[2], kids[3]);
        let cond = self.go(kids[1]);
        let mut stmts = Vec::new();
        let body_stmts = self.flat_statements(body);
        if !has_own_continue(self.old, body) || self.flat_statements(update).is_empty() {
            self.emit_stmt(body, &mut stmts);
        } else if self.continues_are_structured(&body_stmts) {
            self.emit_structured(&body_stmts, &mut stmts);
        } else {
            let outer = self.continue_update.replace(update);
            self.emit_stmt(body, &mut stmts);
            self.continue_update = outer;
        }
        self.emit_stmt(update, &mut stmts);
        let body = self.b.add(NodeKind::Block, Payload::None, span, &stmts);
        self.b.add(
            NodeKind::Loop,
            Payload::Loop(LoopKind::While),
            span,
            &[cond, body],
        )
    }

    /// The statements of `node` with nested statement-position blocks opened.
    fn flat_statements(&self, node: NodeId) -> Vec<NodeId> {
        if self.old.kind(node) != NodeKind::Block || self.unit_root_set.contains(&node.0) {
            return vec![node];
        }
        self.old
            .children(node)
            .iter()
            .flat_map(|&child| self.flat_statements(child))
            .collect()
    }

    /// Split `stmts` at the first statement that holds a `continue` of this loop.
    fn split_at_continue(&self, stmts: &[NodeId]) -> Option<ContinueSplit> {
        let at = stmts.iter().position(|&s| has_own_continue(self.old, s))?;
        let stmt = stmts[at];
        let kids = self.old.children(stmt);
        let is_if = self.old.kind(stmt) == NodeKind::If
            && kids.len() >= 2
            && !has_own_continue(self.old, kids[0]);
        if !is_if {
            return Some(ContinueSplit {
                at,
                branches: None,
                bare: self.old.kind(stmt) == NodeKind::Continue,
            });
        }
        let mut then = self.flat_statements(kids[1]);
        let mut els = kids
            .get(2)
            .map_or_else(Vec::new, |&e| self.flat_statements(e));
        let exits = |branch: &[NodeId]| {
            branch
                .last()
                .is_some_and(|&last| crate::is_terminator(self.old.kind(last)))
        };
        let rest = &stmts[at + 1..];
        let branches = match (exits(&then), exits(&els)) {
            (true, true) => Some((then, els)),
            (true, false) => {
                els.extend_from_slice(rest);
                Some((then, els))
            }
            (false, true) => {
                then.extend_from_slice(rest);
                Some((then, els))
            }
            (false, false) => rest.is_empty().then_some((then, els)),
        };
        Some(ContinueSplit {
            at,
            branches,
            bare: false,
        })
    }

    /// Whether every `continue` of this loop in `stmts` can become the end of a branch.
    fn continues_are_structured(&self, stmts: &[NodeId]) -> bool {
        match self.split_at_continue(stmts) {
            None => true,
            Some(split) => match split.branches {
                Some((then, els)) => {
                    self.continues_are_structured(&then) && self.continues_are_structured(&els)
                }
                None => split.bare,
            },
        }
    }

    /// Emit `stmts` without their `continue`s; see [`Self::continues_are_structured`].
    fn emit_structured(&mut self, stmts: &[NodeId], out: &mut Vec<NodeId>) {
        let split = self.split_at_continue(stmts);
        let straight = split.as_ref().map_or(stmts.len(), |split| split.at);
        for &stmt in &stmts[..straight] {
            self.emit_stmt(stmt, out);
        }
        // What follows a bare `continue` never runs.
        let Some((then, els)) = split.and_then(|split| split.branches) else {
            return;
        };
        let kids = self.old.children(stmts[straight]);
        let (old_cond, old_then) = (kids[0], kids[1]);
        let span = self.old.node(stmts[straight]).span;
        let cond = self.go(old_cond);
        let mut then_stmts = Vec::new();
        self.emit_structured(&then, &mut then_stmts);
        let mut else_stmts = Vec::new();
        self.emit_structured(&els, &mut else_stmts);
        let (cond, first, second) = if then_stmts.is_empty() && !else_stmts.is_empty() {
            let not = self
                .b
                .add(NodeKind::UnOp, Payload::Op(Op::Not), span, &[cond]);
            (not, else_stmts, then_stmts)
        } else {
            (cond, then_stmts, else_stmts)
        };
        let leaves_loop = first
            .last()
            .is_some_and(|&last| crate::is_terminator(self.b.kind(last)));
        let first = self.b.add(NodeKind::Block, Payload::None, span, &first);
        if second.is_empty() {
            let guard = &[cond, first];
            out.push(self.b.add(NodeKind::If, Payload::None, span, guard));
        } else if leaves_loop && self.opts.cfg_norm {
            // The same shape and span as `emit_if`.
            let span = self
                .old
                .node(old_cond)
                .span
                .merge(self.old.node(old_then).span);
            let guard = &[cond, first];
            out.push(self.b.add(NodeKind::If, Payload::None, span, guard));
            out.extend(second);
        } else {
            let second = self.b.add(NodeKind::Block, Payload::None, span, &second);
            let branch = &[cond, first, second];
            out.push(self.b.add(NodeKind::If, Payload::None, span, branch));
        }
    }
}

struct ContinueSplit {
    at: usize,
    /// The branches of the `if` at `at`, with the statements after it moved into the one that
    /// reaches them. `None` when that would need two copies of those statements.
    branches: Option<(Vec<NodeId>, Vec<NodeId>)>,
    bare: bool,
}

/// Whether `node` holds a `continue` of the loop it stands in.
fn has_own_continue(il: &Il, node: NodeId) -> bool {
    let mut pending = vec![node];
    while let Some(node) = pending.pop() {
        match il.kind(node) {
            NodeKind::Continue => return true,
            NodeKind::Loop | NodeKind::Lambda | NodeKind::Func => {}
            _ => pending.extend(il.children(node)),
        }
    }
    false
}
