//! What stands somewhere inside each node. Many steps look for something that most expressions do
//! not have, for every unit around the expression again. One pass over the file answers them all.

use super::call_order::{asked_for_null, reads_member};
use super::*;
use crate::state_reads::{fails_itself, reads_own_state, runs_unknown_code};

/// A set of the constants below, for a node and all nodes inside it.
#[derive(Clone, Copy, Default)]
pub(super) struct Inside(u8);

impl Inside {
    /// An assignment, or a reference to a variable that something else may write to.
    pub(super) const WRITE: u8 = 1;
    /// An operation that can fail.
    pub(super) const FAILURE: u8 = 1 << 1;
    /// A member that is read, or a length.
    pub(super) const MEMBER: u8 = 1 << 2;
    /// A question whether something is null.
    pub(super) const NULL_QUESTION: u8 = 1 << 3;
    /// Code that is not known here.
    pub(super) const UNKNOWN_CODE: u8 = 1 << 4;
    pub(super) const LAMBDA: u8 = 1 << 5;
    /// A read of state or of a variable, other than in the statements inside.
    pub(super) const READ: u8 = 1 << 6;

    pub(super) fn has(self, any: u8) -> bool {
        self.0 & any != 0
    }
}

/// For every node. Children precede their parent.
fn all(il: &Il, interner: &Interner) -> Vec<Inside> {
    let reference = interner.get(&format!("\\{}", nose_semantics::REFERENCE_MARKER));
    let reference = reference.map(Payload::Name);
    let mut inside = vec![Inside::default(); il.nodes.len()];
    for at in 0..il.nodes.len() {
        let node = NodeId(at as u32);
        let (kind, payload) = (il.kind(node), il.node(node).payload);
        let kids = il.children(node);
        let mut has = kids
            .iter()
            .fold(0, |has, kid| has | inside[kid.0 as usize].0);
        if is_statement_list(kind) {
            has &= !Inside::READ;
        } else if reads_own_state(il, node) || il.var_cid(node).is_some() {
            has |= Inside::READ;
        }
        let mut asks = false;
        asked_for_null(il, node, |_| asks = true);
        let own = [
            (Inside::WRITE, kind == NodeKind::Assign),
            (
                Inside::WRITE,
                kind == NodeKind::Field && Some(payload) == reference,
            ),
            (Inside::FAILURE, fails_itself(il, node)),
            (Inside::MEMBER, reads_member(il, node)),
            (Inside::NULL_QUESTION, asks),
            (Inside::UNKNOWN_CODE, runs_unknown_code(il, node)),
            (Inside::LAMBDA, kind == NodeKind::Lambda),
        ];
        for (flag, holds) in own {
            has |= if holds { flag } else { 0 };
        }
        inside[at] = Inside(has);
    }
    inside
}

/// What such a node does is no part of the expression around it.
pub(super) fn is_statement_list(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::Func | NodeKind::Lambda | NodeKind::Block | NodeKind::Loop | NodeKind::Try
    )
}

/// What the units of a file share about its nodes.
#[derive(Default)]
pub(super) struct NodeFacts {
    pub(super) subtree_hashes: OnceLock<Vec<u64>>,
    pub(super) valued_subtree_hashes: OnceLock<Vec<u64>>,
    inside: OnceLock<Vec<Inside>>,
}

impl Builder<'_> {
    pub(super) fn node_facts(&self) -> &NodeFacts {
        self.shared_facts.unwrap_or(&self.own_facts)
    }

    pub(super) fn inside(&self, node: NodeId) -> Inside {
        let inside = &self.node_facts().inside;
        let inside = inside.get_or_init(|| all(self.il, self.interner));
        inside[node.0 as usize]
    }
}
