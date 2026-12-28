//! `let x = match e { Some(v) => v, None => { log(); return 1 } }` assigns `x` in one arm and
//! leaves in the other. As a value it would hide the statements of its arms, so what is done with
//! the value moves into the arms: `if .. { x = v } else { log(); return 1 }`.
use super::*;

/// What a statement does with a value.
#[derive(Clone, Copy)]
enum Sink {
    Assign(NodeId),
    Return,
    Discard,
}

impl Rebuilder<'_> {
    /// Emit `old_id` with its value taken apart, or return `false` if the value has no statements.
    pub(super) fn emit_value_arms(&mut self, old_id: NodeId, out: &mut Vec<NodeId>) -> bool {
        let kids = self.old.children(old_id);
        let (sink, value) = match (self.old.kind(old_id), kids) {
            (NodeKind::Assign, &[target, value]) if self.old.kind(target) == NodeKind::Var => {
                (Sink::Assign(target), value)
            }
            (NodeKind::Return, &[value]) => (Sink::Return, value),
            (NodeKind::ExprStmt, &[value]) => (Sink::Discard, value),
            _ => return false,
        };
        let is_choice = matches!(self.old.kind(value), NodeKind::If | NodeKind::Block);
        if !is_choice || !self.has_statements(value) {
            return false;
        }
        self.emit_value(value, sink, out);
        true
    }

    /// Whether a value runs statements before it is known.
    fn has_statements(&self, value: NodeId) -> bool {
        let kids = self.old.children(value);
        match self.old.kind(value) {
            NodeKind::Block => match kids {
                [] => false,
                [only] => self.has_statements(*only),
                _ => true,
            },
            NodeKind::If => kids[1..].iter().any(|&arm| self.has_statements(arm)),
            NodeKind::ExprStmt | NodeKind::Assign | NodeKind::Loop | NodeKind::Try => true,
            kind => is_leaving(kind),
        }
    }

    fn emit_value(&mut self, value: NodeId, sink: Sink, out: &mut Vec<NodeId>) {
        let kids = self.old.children(value).to_vec();
        match self.old.kind(value) {
            NodeKind::Block => {
                if let Some((&last, before)) = kids.split_last() {
                    for &statement in before {
                        self.emit_stmt(statement, out);
                    }
                    self.emit_value(last, sink, out);
                }
            }
            NodeKind::If if matches!(sink, Sink::Discard) => self.emit_stmt(value, out),
            NodeKind::If if kids.len() == 3 && self.has_statements(value) => {
                let cond = self.go(kids[0]);
                let then = self.value_block(kids[1], sink);
                let leaves = self.new_block_leaves(then);
                let mut parts = vec![cond, then];
                if !leaves {
                    let other = self.value_block(kids[2], sink);
                    if !self.b.children(other).is_empty() {
                        parts.push(other);
                    }
                }
                let span = self.old.node(value).span;
                out.push(self.b.add(NodeKind::If, Payload::None, span, &parts));
                if leaves {
                    self.emit_value(kids[2], sink, out);
                }
            }
            NodeKind::ExprStmt | NodeKind::Assign | NodeKind::Loop | NodeKind::Try => {
                self.emit_stmt(value, out);
            }
            kind if is_leaving(kind) => self.emit_stmt(value, out),
            _ => {
                let span = self.old.node(value).span;
                let new = self.go(value);
                let statement = match sink {
                    Sink::Assign(target) => {
                        let target = self.go(target);
                        self.b
                            .add(NodeKind::Assign, Payload::None, span, &[target, new])
                    }
                    Sink::Return => self.b.add(NodeKind::Return, Payload::None, span, &[new]),
                    Sink::Discard => self.b.add(NodeKind::ExprStmt, Payload::None, span, &[new]),
                };
                out.push(statement);
            }
        }
    }

    fn value_block(&mut self, arm: NodeId, sink: Sink) -> NodeId {
        let mut out = Vec::new();
        self.emit_value(arm, sink, &mut out);
        let span = self.old.node(arm).span;
        self.b.add(NodeKind::Block, Payload::None, span, &out)
    }

    fn new_block_leaves(&self, block: NodeId) -> bool {
        let last = self.b.children(block).last();
        self.opts.cfg_norm && last.is_some_and(|&last| crate::is_terminator(self.b.kind(last)))
    }
}

fn is_leaving(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::Return | NodeKind::Throw | NodeKind::Break | NodeKind::Continue
    )
}
