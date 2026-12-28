//! What a unit takes from outside itself. The value of a constant or of a called function stands in
//! its values, but not what the source says there besides: that `K` is a `float64`.
use super::*;

/// Where such a definition starts and ends.
pub(super) type Definition = (u32, u32);

#[derive(Default)]
pub(super) struct Outside {
    /// The definitions that the unit used, in the order of their first use.
    used: Vec<Definition>,
    /// The definitions behind each outer name with a value.
    of_names: FxHashMap<Symbol, Vec<Definition>>,
}

impl Outside {
    fn add(&mut self, definition: Definition) {
        if !self.used.contains(&definition) {
            self.used.push(definition);
        }
    }

    pub(super) fn into_used(self) -> Vec<Definition> {
        self.used
    }
}

impl Builder<'_> {
    /// Forget what was used so far, which belongs to something else.
    pub(super) fn start_outside(&mut self) {
        self.outside.used.clear();
    }

    /// Give the outer `name` its `value`, which the statement or function `definition` defines.
    /// What was used since [`Self::start_outside`] is what the definition uses.
    pub(super) fn define_outside(&mut self, name: Symbol, value: ValueId, definition: NodeId) {
        let is_import = matches!(
            self.nodes[value as usize].op,
            ValOp::ImportNamespace { .. } | ValOp::ImportBinding { .. }
        );
        // The value of an import says all that its source does, also if it is that of a literal in
        // another file.
        let is_copy = self.il.children(definition).last().is_some_and(|&from| {
            let (span, kind) = (self.il.node(from).span, self.il.kind(from));
            nose_semantics::imported_literal_snapshot_evidence_at_span(self.il, span, kind)
        });
        if !is_import && !is_copy {
            self.use_outside(definition);
        }
        let used = std::mem::take(&mut self.outside.used);
        self.outside.of_names.insert(name, used);
        self.global_env.insert(name, value);
    }

    pub(super) fn use_outside_name(&mut self, name: Symbol) {
        let known = self.outside.of_names.get(&name).cloned();
        for definition in known.into_iter().flatten() {
            self.outside.add(definition);
        }
    }

    pub(super) fn use_outside(&mut self, definition: NodeId) {
        let span = self.il.node(definition).span;
        self.outside.add((span.start_byte, span.end_byte));
    }

    /// The value of `call`, with the definitions that `evaluate` used only if there is one.
    pub(super) fn with_outside(
        &mut self,
        evaluate: impl FnOnce(&mut Self) -> Option<ValueId>,
    ) -> Option<ValueId> {
        let before = self.outside.used.len();
        let value = evaluate(self);
        if value.is_none() {
            self.outside.used.truncate(before);
        }
        value
    }
}
