//! Declarative (CSS) fingerprint: the value-graph bypass for CSS units.
//!
//! CSS is declarative — a rule's meaning is its **computed style**, not imperative
//! behavior — so CSS units are NOT lowered through the imperative value graph (GVN).
//! Instead the exact `semantic` fingerprint of a `CssRule` is the canonical multiset
//! of its declarations, computed here and dispatched from
//! [`crate::value_graph::api`] by the unit-root kind.
//!
//! Soundness (the moat's *equal fingerprint ⟹ equal behavior* contract, specialized
//! to CSS as *equal fingerprint ⟹ equal computed style*) rests on three properties of
//! this multiset:
//!
//! 1. **Domain namespacing.** Every hash is mixed with [`CSS_DOMAIN`], so a CSS
//!    fingerprint can never equal an imperative (or future HTML) one — the
//!    cross-domain false-merge guard for the otherwise language-blind exact channel.
//! 2. **Property→value binding.** Each declaration contributes a hash binding its
//!    property to its *ordered* value tokens (`margin: 1px 2px` ≠ `margin: 2px 1px`),
//!    so two rules merge only when they declare the same property/value pairs. The
//!    multiset is order-INdependent *across* declarations (`{a;b}` ≡ `{b;a}`), which
//!    is correct: declaration order does not affect computed style — EXCEPT for
//!    repeated properties, handled next.
//! 3. **Cascade (last-wins) dedup.** Within a rule, a repeated property keeps only its
//!    last declaration, or its last `!important` one, so `{color:red; color:blue}` ≢
//!    `{color:blue; color:red}`. Two properties that set a common longhand (`margin` and
//!    `margin-top`, see [`cascade`]) add a hash of their order.
//!
//! Selectors are deliberately EXCLUDED from a normal rule's fingerprint: a duplicated
//! declaration block under different selectors (`.btn` vs `.cta`) is the canonical CSS
//! clone. At-rule context (`@media (...)`) IS included, so a `@media`-scoped rule does
//! not merge with an unconditional one (their computed styles differ by condition). Each
//! rule inside another one also adds a hash of its own, so that declarations cannot move
//! between them; where several share a context, their selectors count up to renaming.
//!
//! Computed-equivalence: each declaration's value tokens are canonicalized by
//! [`crate::css_value`] (color → canonical hex, number/length → canonical spelling,
//! box shorthands collapsed) before hashing, so `#fff` ≡ `#ffffff` ≡ `white` and
//! `margin: 0 0 0 0` ≡ `margin: 0`. The frontend stores RAW value text (`Lit(Name)`),
//! so the computed-style oracle can re-derive computed style independently.

mod cascade;

use nose_il::{stable_symbol_hash, Il, NodeId, NodeKind, Payload};
use rustc_hash::FxHashMap;

/// Mixed into every CSS value hash so the CSS fingerprint space is disjoint from the
/// imperative value graph's (and from any other declarative domain's).
const CSS_DOMAIN: u64 = 0xC55_0000_0000_0001;

// Distinct sub-tags keep per-declaration, property, value-token, and context hashes in
// disjoint spaces so they never alias each other inside the multiset.
const TAG_DECL: u64 = 1;
const TAG_PROP: u64 = 2;
const TAG_VAL: u64 = 3;
const TAG_CTX: u64 = 4;
const TAG_SEQ: u64 = 5;
const TAG_RULE: u64 = 6;

/// Deterministic 64-bit mix (no random seed — determinism is a hard invariant).
fn combine(a: u64, b: u64) -> u64 {
    (a.rotate_left(5) ^ b).wrapping_mul(0x5851_f42d_4c95_7f2d)
}

fn tagged(tag: u64, h: u64) -> u64 {
    combine(CSS_DOMAIN ^ combine(tag, 0x9E37_79B9_7F4A_7C15), h)
}

/// The declarative fingerprint of a CSS unit: `(value, lits, returns)` sorted hash
/// multisets, or `None` when `root` is not a declarative (CSS) unit (caller then falls
/// back to the imperative value graph). `value` is the exact-channel multiset, `lits`
/// the value-token constants (for the data-table gate), `returns` the per-declaration
/// "what it computes" multiset (for the return-signature gate).
pub(crate) fn declarative_fingerprint(
    il: &Il,
    root: NodeId,
    interner: &nose_il::Interner,
) -> Option<(Vec<u64>, Vec<u64>, Vec<u64>)> {
    if il.kind(root) != NodeKind::CssRule {
        return None;
    }
    let mut value = Vec::new();
    let mut lits = Vec::new();
    let mut returns = Vec::new();
    collect_rule(il, interner, root, &mut value, &mut lits, &mut returns);
    value.sort_unstable();
    lits.sort_unstable();
    returns.sort_unstable();
    Some((value, lits, returns))
}

/// Accumulate one rule's declaration hashes. Recurses into nested rules (CSS nesting /
/// at-rule blocks) so a wrapper rule carries its nested declarations.
fn collect_rule(
    il: &Il,
    interner: &nose_il::Interner,
    rule: NodeId,
    value: &mut Vec<u64>,
    lits: &mut Vec<u64>,
    returns: &mut Vec<u64>,
) {
    let kids = il.children(rule);
    let nested = kids
        .iter()
        .filter(|&&c| il.kind(c) == NodeKind::CssRule)
        .count();
    let mut names = SelectorNames::default();
    // Whether the selectors of the nested rules tell which of them applies: beside another
    // rule, or relative to the selector of this one.
    let mut selectors_count = nested > 1;
    let mut index = 0u64;
    let mut winners = Winners::default();

    for &c in kids {
        match il.kind(c) {
            NodeKind::CssDecl => winners.declare(declaration(il, interner, c)),
            NodeKind::CssSelector => {
                let Payload::Name(s) = il.node(c).payload else {
                    continue;
                };
                let selector = interner.resolve(s);
                let is_at_rule = selector.starts_with('@');
                if nested > 0 && !is_at_rule {
                    names.rename(selector);
                    selectors_count = true;
                }
                // At-rule prelude / nesting context — keep it so a `@media`-scoped rule
                // does not merge with an unconditional one. An at-rule prelude (`@…`) is
                // canonicalized as a query (whitespace/value/and-order) so equivalent
                // media/supports/container conditions converge; a nesting parent selector
                // (non-`@`) is left raw (case-sensitive). See `css_value`.
                if nested > 0 || is_at_rule {
                    let canon = crate::css_value::canonicalize_at_rule_prelude(selector);
                    let ch = tagged(TAG_CTX, stable_symbol_hash(&canon));
                    value.push(ch);
                    returns.push(ch);
                }
            }
            NodeKind::CssRule => {
                let mut own = Vec::new();
                let mut own_returns = Vec::new();
                collect_rule(il, interner, c, &mut own, lits, &mut own_returns);
                own.sort_unstable();
                // Later rules win over earlier ones, so their order counts.
                let mut h = index;
                index += 1;
                if selectors_count {
                    // An at-rule head is part of `own` already.
                    let heads = selectors(il, interner, c);
                    for selector in heads.filter(|head| !head.starts_with('@')) {
                        h = combine(h, stable_symbol_hash(&names.rename(selector)));
                    }
                }
                let h = tagged(TAG_RULE, own.iter().fold(h, |h, &v| combine(h, v)));
                value.append(&mut own);
                value.push(h);
                returns.append(&mut own_returns);
                returns.push(h);
            }
            _ => {}
        }
    }

    let winners = winners.in_order();
    for winner in &winners {
        value.push(tagged(TAG_DECL, winner.decl));
        returns.push(tagged(TAG_DECL, winner.decl));
        value.push(tagged(TAG_PROP, stable_symbol_hash(winner.property)));
        for &t in &winner.tokens {
            value.push(tagged(TAG_VAL, t));
            lits.push(tagged(TAG_VAL, t));
        }
    }

    // Cascade-ambiguity guard (soundness). The per-property multiset above is order-
    // INdependent, which is correct EXCEPT when a shorthand and one of its longhands
    // co-occur (`margin` + `margin-top`, `border-top` + `border-color`): there the cascade
    // is order-SENSITIVE (`margin:0; margin-top:5px` ≠ the reverse). Add a hash of the
    // order of each such pair, so a reorder of the two cannot merge.
    let ordinary = winners.iter().filter(|w| !w.property.starts_with("--"));
    let ordinary = ordinary.collect::<Vec<_>>();
    for (at, first) in ordinary.iter().enumerate() {
        for second in &ordinary[at + 1..] {
            if first.order_matters(second) {
                let h = tagged(TAG_SEQ, combine(first.decl, second.decl));
                value.push(h);
                returns.push(h);
            }
        }
    }
}

fn selectors<'a>(
    il: &'a Il,
    interner: &'a nose_il::Interner,
    rule: NodeId,
) -> impl Iterator<Item = &'a str> {
    il.children(rule)
        .iter()
        .filter_map(|&c| match (il.kind(c), il.node(c).payload) {
            (NodeKind::CssSelector, Payload::Name(s)) => Some(interner.resolve(s)),
            _ => None,
        })
}

struct Declaration<'a> {
    property: &'a str,
    important: bool,
    /// Tailwind leaves out a declaration if its `--value(..)` or `--modifier(..)` finds nothing,
    /// and then an earlier one counts.
    may_be_left_out: bool,
    /// Hash of the property with its ordered value tokens.
    decl: u64,
    tokens: Vec<u64>,
}

impl Declaration<'_> {
    /// Whether swapping `self` and a later declaration can change the computed style.
    fn order_matters(&self, later: &Declaration) -> bool {
        // An important declaration wins wherever it stands. Two vendor spellings with one
        // value agree.
        self.important == later.important
            && cascade::may_overlap(self.property, later.property)
            && !(self.tokens == later.tokens
                && cascade::unprefixed(self.property) == cascade::unprefixed(later.property))
    }
}

fn declaration<'a>(il: &'a Il, interner: &'a nose_il::Interner, node: NodeId) -> Declaration<'a> {
    let property = il.name_text(node, interner);
    // Resolve the raw value tokens and canonicalize the value toward
    // computed equivalence (color/number/shorthand) before hashing.
    let raw: Vec<&str> = il
        .children(node)
        .iter()
        .filter_map(|&v| match il.node(v).payload {
            Payload::Name(s) => Some(interner.resolve(s)),
            _ => None,
        })
        .collect();
    let tokens = crate::css_value::canonicalize_value(property, &raw)
        .iter()
        .map(|token| stable_symbol_hash(token))
        .collect::<Vec<_>>();
    let looks_up = |token: &&str| token.contains("--value(") || token.contains("--modifier(");
    Declaration {
        property,
        important: raw.last() == Some(&"!important"),
        may_be_left_out: raw.iter().any(looks_up),
        decl: tokens
            .iter()
            .fold(stable_symbol_hash(property), |h, &t| combine(h, t)),
        tokens,
    }
}

/// The declarations of one rule that win the cascade among those of the same property.
#[derive(Default)]
struct Winners<'a> {
    declarations: Vec<Option<Declaration<'a>>>,
    by_property: FxHashMap<u64, usize>,
}

impl<'a> Winners<'a> {
    fn declare(&mut self, next: Declaration<'a>) {
        // `@apply a; @apply b` are two statements, not two values of one property.
        let key = if next.property.starts_with('@') || next.may_be_left_out {
            next.decl
        } else {
            stable_symbol_hash(next.property)
        };
        if let Some(&at) = self.by_property.get(&key) {
            let current = &mut self.declarations[at];
            if current.as_ref().is_some_and(|c| c.important) && !next.important {
                return;
            }
            *current = None;
        }
        self.by_property.insert(key, self.declarations.len());
        self.declarations.push(Some(next));
    }

    fn in_order(self) -> Vec<Declaration<'a>> {
        self.declarations.into_iter().flatten().collect()
    }
}

/// Numbers class and id names by first use, so that a group of rules is compared up to a
/// consistent renaming, as a single rule is compared up to its selector. The space around a
/// combinator is dropped: `a > b` is `a>b`.
#[derive(Default)]
struct SelectorNames {
    numbers: FxHashMap<String, usize>,
}

impl SelectorNames {
    fn rename(&mut self, selector: &str) -> String {
        let mut out = String::with_capacity(selector.len());
        let mut rest = selector;
        while let Some(c) = rest.chars().next() {
            let end = match c {
                '.' | '#' => name_len(&rest[1..]) + 1,
                // An attribute selector or a string holds no class name.
                '[' => rest.find(']').map_or(rest.len(), |end| end + 1),
                '"' | '\'' => rest[1..].find(c).map_or(rest.len(), |end| end + 2),
                _ => c.len_utf8(),
            };
            let (token, after) = rest.split_at(end);
            if matches!(c, '.' | '#') && end > 1 {
                let next = self.numbers.len();
                let number = *self.numbers.entry(token.to_string()).or_insert(next);
                out.push(c);
                out.push_str(&number.to_string());
            } else if c != ' '
                || !(out.ends_with(['>', '+', '~', ',', '('])
                    || after.starts_with(['>', '+', '~', ',', ')']))
            {
                out.push_str(token);
            }
            rest = after;
        }
        out
    }
}

fn name_len(text: &str) -> usize {
    let mut escaped = false;
    text.find(|c: char| {
        let is_name = std::mem::take(&mut escaped)
            || c.is_alphanumeric()
            || matches!(c, '-' | '_' | '\\')
            || !c.is_ascii();
        escaped = c == '\\';
        !is_name
    })
    .unwrap_or(text.len())
}
