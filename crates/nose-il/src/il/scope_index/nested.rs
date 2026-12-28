//! Finds the innermost function around a span.
use crate::node::NodeId;
use crate::span::Span;

struct Scope {
    span: Span,
    id: NodeId,
    /// The innermost other scope around this one.
    parent: Option<usize>,
}

/// Scopes in the order of the source, each before those inside it. Of several with the same span,
/// only the one with the lowest id.
pub(super) struct NestedScopes {
    scopes: Vec<Scope>,
    /// Whether two scopes overlap and neither holds the other. No source has such functions.
    cross: bool,
}

impl NestedScopes {
    pub(super) fn new(scopes: impl Iterator<Item = (Span, NodeId)>) -> Self {
        let mut found: Vec<(Span, NodeId)> = scopes.collect();
        found.sort_unstable_by_key(|(span, id)| {
            let end = std::cmp::Reverse(span.end_byte);
            (span.file.0, span.start_byte, end, id.0)
        });
        found.dedup_by_key(|(span, _)| (span.file.0, span.start_byte, span.end_byte));
        let mut nested = Self {
            scopes: Vec::with_capacity(found.len()),
            cross: false,
        };
        for (span, id) in found {
            let mut parent = nested.scopes.len().checked_sub(1);
            while let Some(outer) = parent.map(|at| &nested.scopes[at]) {
                if holds(outer.span, span) {
                    break;
                }
                let is_before =
                    outer.span.file != span.file || outer.span.end_byte <= span.start_byte;
                nested.cross |= !is_before;
                parent = outer.parent;
            }
            nested.scopes.push(Scope { span, id, parent });
        }
        nested
    }

    /// The narrowest scope that holds `span`; of several, the one with the lowest id. `near` is
    /// where the search for the last span ended, because most nodes stand close to the one before.
    pub(super) fn nearest(&self, span: Span, near: &mut usize) -> Option<NodeId> {
        let narrowest = |scope: &&Scope| {
            (
                scope.span.end_byte.saturating_sub(scope.span.start_byte),
                scope.id.0,
            )
        };
        if self.cross {
            let around = self.scopes.iter().filter(|scope| holds(scope.span, span));
            return around.min_by_key(narrowest).map(|scope| scope.id);
        }
        let place = (span.file.0, span.start_byte);
        let starts_until = |scope: &Scope| (scope.span.file.0, scope.span.start_byte) <= place;
        let is_same = (*near == 0 || starts_until(&self.scopes[*near - 1]))
            && !self.scopes.get(*near).is_some_and(starts_until);
        if !is_same {
            *near = self.scopes.partition_point(starts_until);
        }
        let inner = self.around(near.checked_sub(1), span);
        if span.start_byte < span.end_byte {
            return inner.map(|scope| scope.id);
        }
        // Between two functions without a space, an empty span is in both.
        let starts_before = |scope: &Scope| (scope.span.file.0, scope.span.start_byte) < place;
        let before = self.scopes[..*near].partition_point(starts_before);
        let before = self.around(before.checked_sub(1), span);
        let narrower = inner.into_iter().chain(before).min_by_key(narrowest);
        narrower.map(|scope| scope.id)
    }

    /// The first scope that holds `span`, from the one at `at` outwards.
    fn around(&self, mut at: Option<usize>, span: Span) -> Option<&Scope> {
        loop {
            let scope = &self.scopes[at?];
            if holds(scope.span, span) {
                return Some(scope);
            }
            at = scope.parent;
        }
    }
}

fn holds(outer: Span, inner: Span) -> bool {
    outer.file == inner.file
        && outer.start_byte <= inner.start_byte
        && inner.end_byte <= outer.end_byte
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::span::FileId;

    /// What `nearest` stands for, without an order or a tree.
    fn narrowest(scopes: &[(Span, NodeId)], span: Span) -> Option<NodeId> {
        let around = scopes.iter().filter(|(outer, _)| holds(*outer, span));
        let width = |span: Span| span.end_byte - span.start_byte;
        let narrowest = around.min_by_key(|(outer, id)| (width(*outer), id.0));
        narrowest.map(|&(_, id)| id)
    }

    #[test]
    fn the_nearest_scope_is_the_narrowest_one_around() {
        let mut state = 7u32;
        let mut below = |limit: u32| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (state >> 16) % limit
        };
        let (mut crossing, mut nested) = (0, 0);
        for _ in 0..3_000 {
            // Short spans in a short file meet, touch, nest and cross in every way.
            let mut span = |files: u32| {
                let (file, start) = (below(files), below(9));
                Span::new(FileId(file), start, start + below(9 - start), 1, 1)
            };
            let scopes: Vec<_> = (0..5).map(|id| (span(2), NodeId(id))).collect();
            let nodes: Vec<Span> = (0..12).map(|_| span(2)).collect();
            let found = NestedScopes::new(scopes.iter().copied());
            *(if found.cross {
                &mut crossing
            } else {
                &mut nested
            }) += 1;
            let mut near = 0;
            for node in nodes {
                let expected = narrowest(&scopes, node);
                assert_eq!(
                    found.nearest(node, &mut near),
                    expected,
                    "{scopes:?} {node:?}"
                );
            }
        }
        assert!(crossing > 300 && nested > 300, "{crossing} {nested}");
    }
}
