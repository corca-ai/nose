//! What lowering has read of the source, by the places of the IL.
use super::*;

/// What the IL knows about one span.
#[derive(Default)]
pub(super) struct Read {
    pub(super) node: bool,
    /// A literal, a name or a path.
    pub(super) plain: bool,
    /// A known library call.
    pub(super) known_call: bool,
    /// The same for names only: `typeof x === "object"` is one comparison.
    pub(super) names_inside: bool,
    /// The same for a call that became a tagged sequence.
    pub(super) tagged: bool,
    pub(super) name: Option<Symbol>,
    pub(super) more_names: Vec<Symbol>,
    /// Some node of the span is more than a literal or a name.
    pub(super) compound: bool,
}

/// Parameters that lowering knows to be sequences, such as `List<T>`, `Queue<T>` or `&[T]`.
pub(super) fn collection_parameters(il: &Il) -> FxHashSet<u32> {
    let records = il.evidence.iter().filter(|record| {
        let sequence = matches!(
            record.kind,
            EvidenceKind::Domain(DomainEvidence::Collection | DomainEvidence::Array)
        );
        sequence && record.status == EvidenceStatus::Asserted
    });
    records
        .filter_map(|record| match record.anchor {
            EvidenceAnchor::Param { span } => Some(span.start_byte),
            _ => None,
        })
        .collect()
}

pub(super) fn read_spans(il: &Il) -> FxHashMap<(u32, u32), Read> {
    let mut read: FxHashMap<(u32, u32), Read> = FxHashMap::default();
    read.reserve(il.nodes.len());
    for node in &il.nodes {
        if node.kind == NodeKind::Block {
            continue;
        }
        let entry = read
            .entry((node.span.start_byte, node.span.end_byte))
            .or_default();
        entry.node |= node.kind != NodeKind::Param;
        let plain = matches!(node.kind, NodeKind::Lit | NodeKind::Var);
        entry.compound |= !plain;
        entry.plain |= plain;
        entry.known_call |= matches!(node.payload, Payload::Builtin(_));
        entry.names_inside |= matches!(node.kind, NodeKind::BinOp | NodeKind::UnOp | NodeKind::HoF);
        entry.tagged |= node.kind == NodeKind::Seq && matches!(node.payload, Payload::Name(_));
        if let Payload::Name(name) = node.payload {
            match entry.name {
                None => entry.name = Some(name),
                Some(known) if known == name => {}
                Some(_) => entry.more_names.push(name),
            }
        }
    }
    read
}

impl Read {
    /// The frontend made the node from the text itself, so types inside are part of what it
    /// recognized. In `int c = a;` the variable may have the span of the whole declaration; that
    /// says nothing about the type.
    pub(super) fn reads_types(&self) -> bool {
        self.known_call || self.plain && !self.compound
    }

    pub(super) fn reads_names(&self, kind: Kind) -> bool {
        self.known_call || self.plain || self.names_inside || self.tagged && kind.is(Kind::CALL)
    }

    pub(super) fn names(&self, name: Option<Symbol>) -> bool {
        name.is_some() && (self.name == name || name.is_some_and(|n| self.more_names.contains(&n)))
    }

    /// Whether it is an inner variable `name` that hides an outer one.
    pub(super) fn names_hiding(&self, name: &str, interner: &Interner) -> bool {
        let mut names = self.name.iter().chain(&self.more_names);
        names.any(|&it| {
            let hiding = interner.resolve(it).strip_prefix(nose_il::HIDING_VARIABLE);
            hiding.is_some_and(|it| it.trim_start_matches(nose_il::HIDING_VARIABLE) == name)
        })
    }
}
