//! Which variable a mention means. Each function numbers its variables from 0, so a number says
//! nothing without its function, and an inner function has those of the outer ones by name.

use super::Il;
use crate::{NodeId, NodeKind, Payload, Symbol};

/// A variable that the function `inner`, or one inside it, shares with the function around it.
#[derive(Clone, Copy, Debug)]
pub struct Capture {
    /// Where the inner function starts and ends.
    pub inner: (u32, u32),
    pub name: Symbol,
    /// The number of the variable in the function around it.
    pub cid: u32,
}

/// The variable of a function: 0 is the one that the walk started in.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Variable {
    pub function: u32,
    pub cid: u32,
}

/// All nodes below one in the order of the source, with the variables that they mention.
pub struct Mentions<'a> {
    il: &'a Il,
    waiting: Vec<(NodeId, u32)>,
    /// Each function with the one around it. The first is where the walk started.
    functions: Vec<(Option<NodeId>, u32)>,
}

impl Iterator for Mentions<'_> {
    type Item = (NodeId, Option<Variable>);

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        let (node, around) = self.waiting.pop()?;
        let mut function = around;
        if self.il.kind(node) == NodeKind::Func {
            function = self.functions.len() as u32;
            self.functions.push((Some(node), around));
        }
        let kids = self.il.children(node).iter().rev();
        self.waiting.extend(kids.map(|&kid| (kid, function)));
        let variable = match (self.il.kind(node), self.il.node(node).payload) {
            (_, Payload::Cid(cid)) => Some(Variable { function, cid }),
            (NodeKind::Var, Payload::Name(name)) => self.captured(function, name),
            _ => None,
        };
        Some((node, variable))
    }
}

impl Mentions<'_> {
    fn captured(&self, mut function: u32, name: Symbol) -> Option<Variable> {
        while let (Some(inner), around) = self.functions[function as usize] {
            let mut captures = self.il.captures_of(inner);
            if let Some(found) = captures.find(|it| it.name == name) {
                return Some(Variable {
                    function: around,
                    cid: found.cid,
                });
            }
            function = around;
        }
        None
    }
}

impl Il {
    pub fn captures_of(&self, inner: NodeId) -> impl Iterator<Item = &Capture> + '_ {
        let span = self.node(inner).span;
        let place = (span.start_byte, span.end_byte);
        let first = self.captures.partition_point(|it| it.inner < place);
        let captures = self.captures[first..].iter();
        captures.take_while(move |it| it.inner == place)
    }

    /// The code at `root`, which is a part of some function. A function at `root` is an inner one.
    pub fn mentions(&self, root: NodeId) -> Mentions<'_> {
        Mentions {
            il: self,
            waiting: vec![(root, 0)],
            functions: vec![(None, 0)],
        }
    }

    /// The variables that `root` mentions, each as often as it does.
    pub fn variables_in(&self, root: NodeId) -> impl Iterator<Item = u32> + '_ {
        self.mentions(root).filter_map(|(node, variable)| {
            let variable = variable.filter(|it| it.function == 0)?;
            (self.kind(node) == NodeKind::Var).then_some(variable.cid)
        })
    }

    /// [`Self::variables_in`], each once, where it comes first.
    pub fn distinct_variables_in(&self, root: NodeId) -> Vec<u32> {
        let mut found = Vec::new();
        for cid in self.variables_in(root) {
            if !found.contains(&cid) {
                found.push(cid);
            }
        }
        found
    }
}
