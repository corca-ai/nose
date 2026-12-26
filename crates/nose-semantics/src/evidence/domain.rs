use super::*;
use rustc_hash::FxHashMap;
use std::cell::RefCell;

mod swift;

pub use swift::*;

pub fn domain_evidence_from_param_semantic(semantic: ParamSemantic) -> DomainEvidence {
    DomainEvidence::from_param_semantic(semantic)
}
pub fn domain_evidence_at_span(il: &Il, span: Span) -> Option<DomainEvidence> {
    match unique_asserted_evidence_at(
        il,
        span,
        |anchor| anchor.matches_span(span),
        |evidence| match evidence {
            EvidenceKind::Domain(domain) => Some(domain),
            _ => None,
        },
    ) {
        EvidenceResolution::Found(domain) => Some(domain),
        EvidenceResolution::Ambiguous | EvidenceResolution::Missing => None,
    }
}

pub fn domain_evidence_for_param(il: &Il, param: NodeId) -> Option<DomainEvidence> {
    (il.kind(param) == NodeKind::Param)
        .then_some(il.node(param).span)
        .and_then(|span| domain_evidence_at_span(il, span))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DomainRequirement {
    Exact(DomainEvidence),
    AnyOf(&'static [DomainEvidence]),
}

impl DomainRequirement {
    pub const ARRAY: Self = Self::Exact(DomainEvidence::Array);
    pub const BOOLEAN: Self = Self::Exact(DomainEvidence::Boolean);
    pub const BYTE_ARRAY: Self = Self::Exact(DomainEvidence::ByteArray);
    pub const COLLECTION: Self = Self::Exact(DomainEvidence::Collection);
    pub const COLLECTION_OR_SET: Self =
        Self::AnyOf(&[DomainEvidence::Collection, DomainEvidence::Set]);
    pub const COLLECTION_OR_MAP: Self = Self::AnyOf(&[
        DomainEvidence::Array,
        DomainEvidence::Collection,
        DomainEvidence::Set,
        DomainEvidence::Map,
    ]);
    pub const FLOAT: Self = Self::Exact(DomainEvidence::Float);
    pub const FUTURE_LIKE: Self =
        Self::AnyOf(&[DomainEvidence::FutureLike, DomainEvidence::PromiseLike]);
    pub const ARRAY_OR_COLLECTION: Self =
        Self::AnyOf(&[DomainEvidence::Array, DomainEvidence::Collection]);
    pub const ARRAY_COLLECTION_OR_SET: Self = Self::AnyOf(&[
        DomainEvidence::Array,
        DomainEvidence::Collection,
        DomainEvidence::Set,
    ]);
    pub const ITERABLE: Self = Self::Exact(DomainEvidence::Iterable);
    pub const ITERABLE_OR_ITERATOR: Self =
        Self::AnyOf(&[DomainEvidence::Iterable, DomainEvidence::Iterator]);
    pub const ITERATOR: Self = Self::Exact(DomainEvidence::Iterator);
    pub const SET: Self = Self::Exact(DomainEvidence::Set);
    pub const SET_OR_MAP: Self = Self::AnyOf(&[DomainEvidence::Set, DomainEvidence::Map]);
    pub const MAP: Self = Self::Exact(DomainEvidence::Map);
    pub const NUMBER: Self = Self::AnyOf(&[DomainEvidence::Number, DomainEvidence::Float]);
    pub const OPTION: Self = Self::Exact(DomainEvidence::Option);
    pub const PROMISE_LIKE: Self = Self::Exact(DomainEvidence::PromiseLike);
    pub const RECORD: Self = Self::Exact(DomainEvidence::Record);
    pub const RESULT: Self = Self::Exact(DomainEvidence::Result);
    pub const STRING: Self = Self::Exact(DomainEvidence::String);
    pub const INTEGER: Self = Self::Exact(DomainEvidence::Integer);
    pub const INTEGER_OR_NUMBER: Self = Self::AnyOf(&[
        DomainEvidence::Integer,
        DomainEvidence::Float,
        DomainEvidence::Number,
    ]);

    pub const fn exact(domain: DomainEvidence) -> Self {
        Self::Exact(domain)
    }

    pub const fn any_of(domains: &'static [DomainEvidence]) -> Self {
        Self::AnyOf(domains)
    }

    pub fn accepts(self, domain: DomainEvidence) -> bool {
        match self {
            DomainRequirement::Exact(expected) => domain == expected,
            DomainRequirement::AnyOf(domains) => domains.contains(&domain),
        }
    }
}

pub fn nominal_type_domain_at_node(
    il: &Il,
    node: NodeId,
    type_hash: u64,
) -> Option<DomainEvidence> {
    match unique_asserted_evidence_at(
        il,
        il.node(node).span,
        |anchor| anchor == EvidenceAnchor::node(il.node(node).span, il.kind(node)),
        |evidence| match evidence {
            EvidenceKind::Type(TypeEvidenceKind::NominalDomain {
                type_hash: actual_hash,
                domain,
            }) if actual_hash == type_hash => Some(domain),
            _ => None,
        },
    ) {
        EvidenceResolution::Found(domain) => Some(domain),
        EvidenceResolution::Ambiguous | EvidenceResolution::Missing => None,
    }
}

fn domain_evidence_at_exact_anchor(
    il: &Il,
    expected: EvidenceAnchor,
) -> EvidenceResolution<DomainEvidence> {
    unique_asserted_evidence_at(
        il,
        expected.span(),
        |anchor| anchor == expected,
        |evidence| match evidence {
            EvidenceKind::Domain(domain) => Some(domain),
            _ => None,
        },
    )
}

pub fn domain_evidence_for_node(il: &Il, node: NodeId) -> Option<DomainEvidence> {
    match domain_evidence_at_exact_anchor(
        il,
        EvidenceAnchor::node(il.node(node).span, il.kind(node)),
    ) {
        EvidenceResolution::Found(domain) => Some(domain),
        EvidenceResolution::Ambiguous | EvidenceResolution::Missing => None,
    }
}

pub fn domain_evidence_for_binding_lhs(
    il: &Il,
    interner: &Interner,
    lhs: NodeId,
) -> Option<DomainEvidence> {
    match domain_evidence_at_binding_lhs(il, interner, lhs) {
        EvidenceResolution::Found(domain) => Some(domain),
        EvidenceResolution::Ambiguous | EvidenceResolution::Missing => None,
    }
}

pub fn domain_evidence_for_receiver(
    il: &Il,
    interner: &Interner,
    receiver: NodeId,
) -> Option<DomainEvidence> {
    match domain_evidence_at_exact_anchor(
        il,
        EvidenceAnchor::node(il.node(receiver).span, il.kind(receiver)),
    ) {
        EvidenceResolution::Found(domain) => return Some(domain),
        EvidenceResolution::Ambiguous => return None,
        EvidenceResolution::Missing => {}
    }
    match domain_evidence_for_binding_reference(il, interner, receiver) {
        EvidenceResolution::Found(domain) => return Some(domain),
        EvidenceResolution::Ambiguous => return None,
        EvidenceResolution::Missing => {}
    }
    domain_evidence_for_var_reference(il, receiver)
}

pub fn domain_evidence_for_var(
    il: &Il,
    interner: &Interner,
    node: NodeId,
) -> Option<DomainEvidence> {
    (il.kind(node) == NodeKind::Var)
        .then(|| domain_evidence_for_receiver(il, interner, node))
        .flatten()
}

pub fn receiver_satisfies_domain(
    il: &Il,
    interner: &Interner,
    receiver: NodeId,
    requirement: DomainRequirement,
) -> bool {
    domain_evidence_for_receiver(il, interner, receiver)
        .is_some_and(|domain| requirement.accepts(domain))
}

/// Cached receiver-domain resolver for consumers that inspect many call/property receivers.
///
/// The proof policy is identical to [`domain_evidence_for_receiver`]: exact node evidence first,
/// then immutable binding evidence, then scoped parameter evidence, with ambiguous/conflicting or
/// dependency-broken records closing the proof. This type exists so normalize/detect consumers do
/// not need local domain side tables that can drift from the kernel facade.
pub struct ReceiverDomainEvidenceIndex<'a> {
    il: &'a Il,
    interner: &'a Interner,
    cache: RefCell<FxHashMap<NodeId, Option<DomainEvidence>>>,
}

impl<'a> ReceiverDomainEvidenceIndex<'a> {
    pub fn new(il: &'a Il, interner: &'a Interner) -> Self {
        Self {
            il,
            interner,
            cache: RefCell::new(FxHashMap::default()),
        }
    }

    pub fn domain_evidence_for_receiver(&self, receiver: NodeId) -> Option<DomainEvidence> {
        if let Some(domain) = self.cache.borrow().get(&receiver).copied() {
            return domain;
        }
        let domain = domain_evidence_for_receiver(self.il, self.interner, receiver);
        self.cache.borrow_mut().insert(receiver, domain);
        domain
    }

    pub fn receiver_satisfies_domain(
        &self,
        receiver: NodeId,
        requirement: DomainRequirement,
    ) -> bool {
        self.domain_evidence_for_receiver(receiver)
            .is_some_and(|domain| requirement.accepts(domain))
    }
}

/// Resolve domain evidence for a variable occurrence without requiring an interner.
///
/// This is the scoped-parameter fallback used by consumers that operate on canonicalized IL,
/// where `Cid` identity is available but source spellings are not. Unlike
/// [`domain_evidence_for_receiver`], it deliberately does not attempt binding-name resolution.
pub fn domain_evidence_for_var_reference(il: &Il, node: NodeId) -> Option<DomainEvidence> {
    if il.kind(node) != NodeKind::Var {
        return None;
    }
    match il.node(node).payload {
        Payload::Cid(cid) => receiver_cid_param_span(il, node, cid)
            .and_then(|span| domain_evidence_at_span(il, span)),
        Payload::Name(name) => {
            let (scope, param) = nearest_named_param_scope(il, node, name)?;
            if name_is_assigned_in_scope(il, name, scope) {
                return None;
            }
            domain_evidence_for_param(il, param)
        }
        _ => None,
    }
}

/// Whether a variable occurrence is proven to read an immutable function/lambda parameter.
///
/// Callback-effect admission uses this narrower predicate instead of treating every `Var` as a
/// local read. Free names can trigger language hooks such as Ruby `const_missing`/autoload, while
/// unresolved JavaScript globals can throw; neither is effect-closed without binding proof.
pub(crate) fn effect_closed_local_var_reference(il: &Il, node: NodeId) -> bool {
    if il.kind(node) != NodeKind::Var {
        return false;
    }
    match il.node(node).payload {
        Payload::Cid(cid) => receiver_cid_param_span(il, node, cid).is_some(),
        Payload::Name(name) => nearest_named_param_scope(il, node, name)
            .is_some_and(|(scope, _)| !name_is_assigned_in_scope(il, name, scope)),
        _ => false,
    }
}

fn domain_evidence_for_binding_reference(
    il: &Il,
    interner: &Interner,
    node: NodeId,
) -> EvidenceResolution<DomainEvidence> {
    if il.kind(node) != NodeKind::Var {
        return EvidenceResolution::Missing;
    }
    let lhs = match unique_binding_lhs_for_var_reference(il, interner, node) {
        EvidenceResolution::Found(lhs) => lhs,
        EvidenceResolution::Ambiguous => return EvidenceResolution::Ambiguous,
        EvidenceResolution::Missing => return EvidenceResolution::Missing,
    };
    domain_evidence_at_binding_lhs(il, interner, lhs)
}

fn domain_evidence_at_binding_lhs(
    il: &Il,
    interner: &Interner,
    lhs: NodeId,
) -> EvidenceResolution<DomainEvidence> {
    let span = il.node(lhs).span;
    let Some(local_hash) = node_name_hash(il, interner, lhs) else {
        return EvidenceResolution::Missing;
    };
    unique_asserted_evidence_at(
        il,
        span,
        |anchor| {
            matches!(
                anchor,
                EvidenceAnchor::Binding {
                    span: anchor_span,
                    local_hash: anchor_hash,
                } if anchor_span == span && anchor_hash == local_hash
            )
        },
        |evidence| match evidence {
            EvidenceKind::Domain(domain) => Some(domain),
            _ => None,
        },
    )
}

/// The one assignment target visible at `node` that binds the same variable.
///
/// Only assignments in the reference's own scope can match, plus module-level
/// assignments for a free (pre-alpha) name. A free name matches by name hash or by
/// live binding-domain evidence at the target's span. That evidence is looked up
/// once per reference, never per assignment: all names of one import statement
/// share a span, so a per-assignment span lookup rescans the same large bucket.
pub(crate) fn unique_binding_lhs_for_var_reference(
    il: &Il,
    interner: &Interner,
    node: NodeId,
) -> EvidenceResolution<NodeId> {
    let scope = nearest_scope(il, node);
    let mut unique = UniqueVisibleLhs {
        il,
        reference: node,
        found: EvidenceResolution::Missing,
    };
    let Payload::Name(name) = il.node(node).payload else {
        unique.scan(il.assigns_in_scope(scope), |lhs| {
            var_references_same_binding(il, lhs, node)
        });
        return unique.found;
    };
    let hash = interner.symbol_hash(name);
    let evidence_spans: Vec<Span> = live_binding_domain_spans(il, hash).collect();
    for scope in std::iter::once(scope).chain(scope.map(|_| None)) {
        unique.scan(il.assigns_in_scope_named(interner, scope, hash), |_| true);
        if !evidence_spans.is_empty() {
            unique.scan(il.assigns_in_scope(scope), |lhs| {
                evidence_spans.contains(&il.node(lhs).span)
            });
        }
    }
    unique.found
}

struct UniqueVisibleLhs<'a> {
    il: &'a Il,
    reference: NodeId,
    found: EvidenceResolution<NodeId>,
}

impl UniqueVisibleLhs<'_> {
    fn scan(&mut self, assigns: &[NodeId], matches: impl Fn(NodeId) -> bool) {
        for &assign in assigns {
            if !assignment_is_visible_at_reference(self.il, assign, self.reference) {
                continue;
            }
            let Some(&lhs) = self.il.children(assign).first() else {
                continue;
            };
            if !matches(lhs) {
                continue;
            }
            self.found = match self.found {
                EvidenceResolution::Missing => EvidenceResolution::Found(lhs),
                EvidenceResolution::Found(existing) if existing == lhs => self.found,
                _ => EvidenceResolution::Ambiguous,
            };
            if self.found == EvidenceResolution::Ambiguous {
                return;
            }
        }
    }
}

pub(crate) fn binding_lhs_matches_local_hash(
    il: &Il,
    interner: &Interner,
    lhs: NodeId,
    local_hash: u64,
) -> bool {
    node_name_hash(il, interner, lhs) == Some(local_hash)
        || live_binding_domain_spans(il, local_hash).any(|span| span == il.node(lhs).span)
}

/// Spans of asserted binding-domain evidence recorded under `local_hash`.
fn live_binding_domain_spans(il: &Il, local_hash: u64) -> impl Iterator<Item = Span> + '_ {
    il.evidence_binding_anchored(local_hash)
        .filter(|record| {
            matches!(record.kind, EvidenceKind::Domain(_))
                && record.status == EvidenceStatus::Asserted
                && il.evidence_dependencies_asserted(record)
        })
        .map(|record| record.anchor.span())
}

pub(crate) fn assignment_is_visible_at_reference(
    il: &Il,
    assign: NodeId,
    reference: NodeId,
) -> bool {
    il.node(assign).span.end_byte <= il.node(reference).span.start_byte
}

pub(crate) fn var_references_same_binding(il: &Il, lhs: NodeId, reference: NodeId) -> bool {
    if il.kind(lhs) != NodeKind::Var || il.kind(reference) != NodeKind::Var {
        return false;
    }
    binding_payloads_match(il, lhs, reference)
}

pub(crate) fn var_references_param_binding(il: &Il, reference: NodeId, param: NodeId) -> bool {
    if il.kind(reference) != NodeKind::Var || il.kind(param) != NodeKind::Param {
        return false;
    }
    binding_payloads_match(il, reference, param)
}

fn binding_payloads_match(il: &Il, lhs: NodeId, reference: NodeId) -> bool {
    match (il.node(lhs).payload, il.node(reference).payload) {
        (Payload::Cid(lhs_cid), Payload::Cid(reference_cid)) => lhs_cid == reference_cid,
        (Payload::Name(lhs_name), Payload::Name(reference_name)) => lhs_name == reference_name,
        (Payload::Cid(lhs_cid), Payload::Name(reference_name))
        | (Payload::Name(reference_name), Payload::Cid(lhs_cid)) => il
            .cid_names
            .get(lhs_cid as usize)
            .is_some_and(|&lhs_name| lhs_name == reference_name),
        _ => false,
    }
}

pub(crate) fn receiver_cid_param_span(il: &Il, receiver: NodeId, cid: u32) -> Option<Span> {
    let Some(mut scope) = il.nearest_scope(receiver) else {
        return unique_param_span_for_cid(il, il.params_with_cid(cid));
    };
    loop {
        if cid_is_assigned_in_scope(il, cid, scope) {
            return None;
        }
        if let Some(span) = unique_param_span_for_cid(il, params_in_scope_with_cid(il, scope, cid))
        {
            return (il.scope_cid_param_count(scope, cid) == 1).then_some(span);
        }
        if il.scope_cid_param_count(scope, cid) != 0 {
            return None;
        }
        // Alpha-renaming resets its cid namespace at every Func; only Lambda
        // scopes share cids with their enclosing function. Never interpret an
        // equal numeric cid beyond the first owning Func as an outer capture.
        if il.kind(scope) == NodeKind::Func {
            return None;
        }
        scope = il.parent_scope(scope)?;
    }
}

fn params_in_scope_with_cid(il: &Il, scope: NodeId, cid: u32) -> impl Iterator<Item = NodeId> + '_ {
    il.children(scope).iter().copied().filter(move |&child| {
        il.kind(child) == NodeKind::Param
            && matches!(il.node(child).payload, Payload::Cid(param_cid) if param_cid == cid)
    })
}

fn unique_param_span_for_cid(il: &Il, params: impl Iterator<Item = NodeId>) -> Option<Span> {
    let mut found = None;
    for param in params {
        let span = il.node(param).span;
        match found {
            None => found = Some(span),
            Some(existing) if existing == span => {}
            Some(_) => return None,
        }
    }
    found
}

pub(crate) fn nearest_named_param_scope(
    il: &Il,
    node: NodeId,
    name: Symbol,
) -> Option<(NodeId, NodeId)> {
    let mut scope = il.nearest_scope(node)?;
    loop {
        // A same-name assignment in any intervening scope shadows an outer
        // pre-alpha parameter. Stop there rather than borrowing the outer
        // parameter's domain/purity proof; the Cid path enforces the same
        // reassignment boundary after alpha-renaming.
        if name_is_assigned_in_scope(il, name, scope) {
            return None;
        }
        if let Some(param) = il.children(scope).iter().copied().find(|&child| {
            il.kind(child) == NodeKind::Param && il.node(child).payload == Payload::Name(name)
        }) {
            return (il.scope_name_param_count(scope, name) == 1).then_some((scope, param));
        }
        // A non-direct Param (for example a catch-style binder) or another
        // alpha local binder in this intervening scope shadows any outer Param.
        if il.scope_binds_name(scope, name) {
            return None;
        }
        scope = il.parent_scope(scope)?;
    }
}

fn name_is_assigned_in_scope(il: &Il, name: Symbol, scope: NodeId) -> bool {
    il.scope_writes_name(scope, name)
}

/// Cid-keyed counterpart of [`name_is_assigned_in_scope`]: is the alpha-renamed binding
/// `cid` the target of a reassignment inside `scope`? Used to keep a reassigned
/// parameter from proving its declared domain on the normalized (Cid) IL.
fn cid_is_assigned_in_scope(il: &Il, cid: u32, scope: NodeId) -> bool {
    il.scope_writes_cid(scope, cid)
}

pub(crate) fn nearest_scope(il: &Il, node: NodeId) -> Option<NodeId> {
    il.nearest_scope(node)
}
