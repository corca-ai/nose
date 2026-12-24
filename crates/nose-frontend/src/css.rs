//! CSS → declarative IL lowering.
//!
//! CSS is *declarative*: a rule's meaning is its **computed style**, not imperative
//! behavior. So CSS rules are NOT lowered through the imperative value graph (GVN).
//! Each `CssRule` becomes a detection unit; the exact `semantic` fingerprint for a
//! CSS unit is produced later by the CSS canonicalizer plus a domain-namespaced hash
//! (`nose-normalize::css_canon`), dispatched in `value_graph::api` by the unit-root
//! kind. Here we build only a faithful, span-accurate declarative tree.
//!
//! Shape: `stylesheet` → a `Module` of `CssRule`s; each rule is
//! `CssRule[ CssSelector*, CssDecl(prop)[ Lit(value-token)... ]... ]`. At-rules
//! (`@media`, `@supports`, `@keyframes`) wrap their nested rules in a `CssRule` whose
//! `CssSelector` carries the at-rule prelude, and the inner rules are also their own
//! units. Anything unrecognized becomes `Raw`, so `nose stats` keeps an honest
//! Raw-node ratio (no panics, ever).

mod value;

use self::value::head_text;
pub(crate) use self::value::value_tokens;
use crate::lower::Lowering;
use nose_il::{
    FileId, Il, Interner, Lang, NodeId, NodeKind, Payload, RegionKind, SourceGranularity, Span,
    UnitBodyKind, UnitContainerKind, UnitDomain, UnitDomains, UnitEvidenceFlag, UnitKind,
    UnitOrigin, UnitSubkind,
};
use tree_sitter::Node as TsNode;

pub(crate) fn lower(
    file: FileId,
    path: &str,
    src: &[u8],
    interner: &Interner,
) -> anyhow::Result<Il> {
    lower_with_container(file, path, src, UnitContainerKind::StandaloneFile, interner)
}

pub(crate) fn lower_with_container(
    file: FileId,
    path: &str,
    src: &[u8],
    container_kind: UnitContainerKind,
    interner: &Interner,
) -> anyhow::Result<Il> {
    crate::lower::lower_file(
        file,
        path,
        src,
        interner,
        crate::lower::grammar::CSS,
        || tree_sitter_css::LANGUAGE.into(),
        Lang::Css,
        |lo, root| lower_stylesheet(lo, root, container_kind),
    )
}

/// The stylesheet root → a `Module` whose children are the top-level rules.
fn lower_stylesheet(lo: &mut Lowering, root: TsNode, container_kind: UnitContainerKind) -> NodeId {
    let span = lo.span(root);
    let mut rules = Vec::new();
    collect_rules(lo, root, &mut rules, true, container_kind);
    lo.add(NodeKind::Module, Payload::None, span, &rules)
}

/// Walk a container (`stylesheet` or an at-rule `block`) collecting rule nodes into
/// `out`. Only TOP-LEVEL rules register as detection units (`register`): an at-rule's
/// inner rules and CSS-nested rules roll into their enclosing rule's fingerprint
/// instead, so a `@media`-scoped rule never false-merges with an identical
/// unconditional one (the enclosing context is part of the fingerprint).
fn collect_rules(
    lo: &mut Lowering,
    node: TsNode,
    out: &mut Vec<NodeId>,
    register: bool,
    container_kind: UnitContainerKind,
) {
    for child in Lowering::named_children(node) {
        match child.kind() {
            "rule_set" => {
                if let Some(rule) = lower_rule_set(lo, child, register, container_kind) {
                    out.push(rule);
                }
            }
            "media_statement"
            | "supports_statement"
            | "keyframes_statement"
            | "keyframe_block_list"
            | "at_rule" => {
                lower_at_rule(lo, child, out, register, container_kind);
            }
            // Declaration-level statements with no clone value (and handled, not Raw).
            "import_statement" | "charset_statement" | "namespace_statement" => {}
            other => {
                if css_ignorable_extension_kind(other) {
                    continue;
                }
                let span = lo.span(child);
                out.push(lo.raw(other, span, &[]));
            }
        }
    }
}

/// `selectors { block }` → a `CssRule`. Selectors become `CssSelector` children;
/// declarations become `CssDecl` children. Registered as a unit only when `register`
/// (top level); the first selector names the unit (cosmetic, for human reports).
fn lower_rule_set(
    lo: &mut Lowering,
    node: TsNode,
    register: bool,
    container_kind: UnitContainerKind,
) -> Option<NodeId> {
    let span = lo.span(node);
    let mut children = Vec::new();
    let mut name = None;
    for c in Lowering::named_children(node) {
        match c.kind() {
            "selectors" => {
                for sel in Lowering::named_children(c) {
                    let sym = lower_selector(lo, sel);
                    if name.is_none() {
                        name = Some(sym);
                    }
                    let sspan = lo.span(sel);
                    children.push(lo.add(NodeKind::CssSelector, Payload::Name(sym), sspan, &[]));
                }
            }
            "block" => collect_block(lo, c, &mut children, container_kind),
            // A single bare selector (some grammars omit the `selectors` wrapper).
            k if is_selector_kind(k) => {
                let sym = lower_selector(lo, c);
                if name.is_none() {
                    name = Some(sym);
                }
                let sspan = lo.span(c);
                children.push(lo.add(NodeKind::CssSelector, Payload::Name(sym), sspan, &[]));
            }
            _ => {}
        }
    }
    if children.is_empty() {
        return None;
    }
    let rule = lo.add(NodeKind::CssRule, Payload::None, span, &children);
    if register {
        lo.push_unit_with_origin(
            rule,
            UnitKind::Block,
            name,
            css_rule_origin(container_kind, false),
        );
    }
    Some(rule)
}

/// The interned (raw) text of a selector. Canonicalization (whitespace, list order)
/// happens later in `css_canon`; here we keep the source spelling for the report.
fn lower_selector(lo: &mut Lowering, sel: TsNode) -> nose_il::Symbol {
    let text = normalize_ws(lo.exact_text(sel.byte_range()));
    lo.sym(&text)
}

/// Collect a `{ ... }` block's declarations (and any nested rule sets) into `out`.
fn collect_block(
    lo: &mut Lowering,
    block: TsNode,
    out: &mut Vec<NodeId>,
    container_kind: UnitContainerKind,
) {
    for c in Lowering::named_children(block) {
        match c.kind() {
            "declaration" => {
                if let Some(decl) = lower_declaration(lo, c) {
                    out.push(decl);
                }
            }
            // CSS nesting: a rule set inside a block. Never a top-level unit — it rolls
            // into the enclosing rule's fingerprint (which carries the parent selector
            // as context).
            "rule_set" => {
                if let Some(rule) = lower_rule_set(lo, c, false, container_kind) {
                    out.push(rule);
                }
            }
            // A nested at-rule (e.g. `@media` inside a rule, CSS nesting) — roll it in.
            "media_statement" | "supports_statement" | "keyframes_statement" | "at_rule" => {
                lower_at_rule(lo, c, out, false, container_kind);
            }
            other => {
                if css_ignorable_extension_kind(other) {
                    let statement = lower_statement(lo, c);
                    out.push(statement);
                    continue;
                }
                let span = lo.span(c);
                out.push(lo.raw(other, span, &[]));
            }
        }
    }
}

/// `property: value...;` → `CssDecl(property)[ Lit(Name=raw-value-token)... ]`. The
/// property name is lowercased (CSS property names are case-insensitive — a lossless
/// fact), except for a custom property. Value tokens keep their RAW source text as a
/// `Lit(Name)` so the fingerprint and the computed-style oracle can each
/// normalize them INDEPENDENTLY (the moat: a value-normalization bug can't hide if the
/// oracle re-derives computed style from the raw text by a different route). Lit nodes
/// are used (not `Var`) so they carry no binding semantics; `strict_exact` treats a
/// CSS declaration's value tokens as constant data (see `strict_exact_safe_tree`).
fn lower_declaration(lo: &mut Lowering, node: TsNode) -> Option<NodeId> {
    let span = lo.span(node);
    let property = *Lowering::named_children(node).first()?;
    let value = source(lo, property.end_byte(), node.end_byte());
    let value = value.trim_start().trim_start_matches(':');
    let value = value.trim_end().trim_end_matches(';');
    Some(add_declaration(
        lo,
        lo.exact_text(property.byte_range()),
        value,
        span,
    ))
}

/// Lower one declaration from its source text.
pub(crate) fn add_declaration(
    lo: &mut Lowering,
    property: &str,
    value: &str,
    span: Span,
) -> NodeId {
    let property = property.trim();
    let property = if property.starts_with("--") {
        lo.sym(property)
    } else {
        lo.sym(&property.to_ascii_lowercase())
    };
    let tokens: Vec<NodeId> = value_tokens(value)
        .iter()
        .map(|token| {
            let token = Payload::Name(lo.sym(token));
            lo.add(NodeKind::Lit, token, span, &[])
        })
        .collect();
    lo.add(NodeKind::CssDecl, Payload::Name(property), span, &tokens)
}

/// A preprocessor statement among the declarations, such as `@apply px-4;` or
/// `@include box(1px);` → `CssDecl(@apply)[ px-4 ]`. What it expands to is unknown, but the
/// same statement expands to the same style.
fn lower_statement(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let text = lo
        .exact_text(node.byte_range())
        .trim_end_matches(';')
        .trim();
    let (keyword, arguments) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    // Without its keyword the node is a fragment of a statement the grammar broke up.
    let keyword = if keyword.starts_with('@') {
        keyword
    } else {
        "@"
    };
    let arguments = if keyword == "@" { text } else { arguments };
    add_declaration(lo, keyword, arguments, span)
}

fn source<'a>(lo: &Lowering<'a>, from: usize, to: usize) -> &'a str {
    lo.exact_text(from..to)
}

/// The text before the block of a rule or keyframe.
fn head(lo: &Lowering, node: TsNode) -> String {
    let end = block_of(node).map_or(node.end_byte(), |block| block.start_byte());
    head_text(source(lo, node.start_byte(), end))
}

fn block_of(node: TsNode) -> Option<TsNode> {
    Lowering::named_children(node)
        .into_iter()
        .find(|c| matches!(c.kind(), "block" | "keyframe_block_list"))
}

/// An at-rule (`@media`/`@supports`/`@keyframes`) → a `CssRule` whose `CssSelector`
/// carries the prelude, wrapping the nested rules. The wrapper is the matchable unit
/// (registered only at top level); its inner rules are NOT separate units — they roll
/// into the wrapper's fingerprint, which includes the prelude as context, so a
/// `@media`-scoped rule cannot merge with an identical unconditional one.
fn lower_at_rule(
    lo: &mut Lowering,
    node: TsNode,
    out: &mut Vec<NodeId>,
    register: bool,
    container_kind: UnitContainerKind,
) {
    let span = lo.span(node);
    let mut inner = Vec::new();
    // The prelude is the ENTIRE at-rule head (every non-block child), not just the
    // keyword — `@container foo (max-width: 768px)` and `@container foo (min-width:
    // 769px)` are different CONDITIONS and must not merge. Capturing only the first
    // child (`@container`) was a false merge surfaced on the bulma corpus.
    // It starts with `@<type>`: (1) that distinguishes a `@media (X)` context from a
    // `@supports (X)` / `@container (X)` one; and (2) it lets the fingerprint tell an at-rule
    // prelude (canonicalizable as a query) from a CSS-nesting parent selector (case-sensitive,
    // must stay raw — a selector never starts with `@`).
    let Some(block) = block_of(node) else {
        // At the top level `@layer a, b;` and the like style nothing by themselves.
        if !register {
            let statement = lower_statement(lo, node);
            out.push(statement);
        }
        return;
    };
    collect_at_rule_body(lo, block, &mut inner, container_kind);
    if inner.is_empty() {
        return;
    }
    let prelude_text = head(lo, node);
    let prelude = (!prelude_text.is_empty()).then(|| lo.sym(&prelude_text));
    let mut children = Vec::new();
    if let Some(sym) = prelude {
        children.push(lo.add(NodeKind::CssSelector, Payload::Name(sym), span, &[]));
    }
    children.extend(inner);
    let wrapper = lo.add(NodeKind::CssRule, Payload::None, span, &children);
    if register {
        lo.push_unit_with_origin(
            wrapper,
            UnitKind::Block,
            prelude,
            css_rule_origin(container_kind, true),
        );
    }
    out.push(wrapper);
}

fn css_rule_origin(container_kind: UnitContainerKind, at_rule: bool) -> UnitOrigin {
    let mut origin = UnitOrigin::new(
        UnitDomains::of(UnitDomain::Style),
        UnitSubkind::CssRule,
        UnitBodyKind::DeclarativeDenotation,
        SourceGranularity::Rule,
        RegionKind::Style,
    )
    .with_container(container_kind)
    .with_evidence(UnitEvidenceFlag::ComputedStyleEquivalent)
    .with_evidence(UnitEvidenceFlag::SelectorExcludedFromProof);
    if container_kind == UnitContainerKind::StandaloneFile {
        origin = origin.with_evidence(UnitEvidenceFlag::StandaloneStylesheet);
    } else {
        origin = origin.with_evidence(UnitEvidenceFlag::EmbeddedStyleBlock);
    }
    if at_rule {
        origin = origin.with_evidence(UnitEvidenceFlag::AtRuleContext);
    }
    origin
}

/// An at-rule body holds a MIX depending on the at-rule: declarations directly
/// (`@font-face`, `@page`), nested rule sets (`@media`, `@supports`), or keyframe
/// blocks (`@keyframes`). Lower each into the wrapper's children so none fall to `Raw`.
fn collect_at_rule_body(
    lo: &mut Lowering,
    body: TsNode,
    out: &mut Vec<NodeId>,
    container_kind: UnitContainerKind,
) {
    for c in Lowering::named_children(body) {
        match c.kind() {
            "declaration" => {
                if let Some(d) = lower_declaration(lo, c) {
                    out.push(d);
                }
            }
            "rule_set" => {
                if let Some(r) = lower_rule_set(lo, c, false, container_kind) {
                    out.push(r);
                }
            }
            "keyframe_block" => {
                if let Some(r) = lower_keyframe_block(lo, c, container_kind) {
                    out.push(r);
                }
            }
            "media_statement" | "supports_statement" | "keyframes_statement" | "at_rule" => {
                lower_at_rule(lo, c, out, false, container_kind);
            }
            other => {
                if css_ignorable_extension_kind(other) {
                    let statement = lower_statement(lo, c);
                    out.push(statement);
                    continue;
                }
                let s = lo.span(c);
                out.push(lo.raw(other, s, &[]));
            }
        }
    }
}

/// A `@keyframes` step `0% { … }` / `from { … }` → a `CssRule`. The offset is SEMANTIC
/// (a `0%` step ≠ a `100%` step), so it is lowered as a synthetic significant
/// declaration (`@keyframe-offset: 0%`) rather than an excluded selector.
fn lower_keyframe_block(
    lo: &mut Lowering,
    node: TsNode,
    container_kind: UnitContainerKind,
) -> Option<NodeId> {
    let span = lo.span(node);
    let mut decls = Vec::new();
    for c in Lowering::named_children(node) {
        if c.kind() == "block" {
            collect_block(lo, c, &mut decls, container_kind);
        }
    }
    let mut children = Vec::new();
    let offset = head(lo, node);
    if !offset.is_empty() {
        children.push(add_declaration(lo, "@keyframe-offset", &offset, span));
    }
    children.extend(decls);
    if children.is_empty() {
        return None;
    }
    Some(lo.add(NodeKind::CssRule, Payload::None, span, &children))
}

/// True for tree-sitter-css selector node kinds (used only for the rare bare-selector
/// shape; the common case goes through the `selectors` wrapper).
fn is_selector_kind(kind: &str) -> bool {
    matches!(
        kind,
        "class_selector"
            | "id_selector"
            | "tag_name"
            | "universal_selector"
            | "attribute_selector"
            | "pseudo_class_selector"
            | "pseudo_element_selector"
            | "descendant_selector"
            | "child_selector"
            | "sibling_selector"
            | "adjacent_sibling_selector"
            | "nesting_selector"
    )
}

fn css_ignorable_extension_kind(kind: &str) -> bool {
    matches!(
        kind,
        "at_keyword"
            | "keyword_query"
            | "postcss_statement"
            | "declaration"
            | "import_statement"
            | "from"
    )
}

/// Collapse internal whitespace runs to single spaces and trim — so source
/// formatting differences (newlines/indentation inside a selector or value) do not
/// by themselves split a clone family.
fn normalize_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw_names(src: &str) -> Vec<String> {
        let interner = Interner::new();
        let il = lower(FileId(0), "t.css", src.as_bytes(), &interner).expect("lower css");
        il.nodes
            .iter()
            .filter_map(|node| {
                if node.kind != NodeKind::Raw {
                    return None;
                }
                let Payload::Name(name) = node.payload else {
                    return None;
                };
                Some(interner.resolve(name).to_string())
            })
            .collect()
    }

    #[test]
    fn postcss_extension_surfaces_do_not_become_lowering_gap_raw() {
        let raw = raw_names(
            r#"
@custom-media --small (max-width: 30em);
@custom-selector :--heading h1, h2, h3;
@include mix(1px, 2px, $arg2: 10, 2px 4px 6px);
.toolbar {
  @apply --toolbar-theme;
  color: red;
}
"#,
        );
        for unexpected in ["at_keyword", "postcss_statement", "declaration", "at_rule"] {
            assert!(
                !raw.iter().any(|name| name == unexpected),
                "{unexpected} should be handled as non-computed-style CSS extension surface, got {raw:?}"
            );
        }
    }
}
