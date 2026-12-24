//! HTML markup → declarative IL lowering.
//!
//! HTML is *declarative*: an element's meaning is the **rendered DOM** it produces, not
//! imperative behavior. So markup is NOT lowered through the imperative value graph —
//! each `HtmlElement` subtree is a detection unit whose exact `semantic` fingerprint is
//! the canonical DOM of that subtree (`nose-normalize::html`, dispatched in
//! `value_graph::api` by the unit-root kind). `<script>`/`<style>` elements are dropped
//! (analyzed as their own JS/CSS regions, see `embedded.rs`).
//!
//! Shape: `document` → a `Module` of `HtmlElement`s; each element is
//! `HtmlElement(tag)[ HtmlAttr(name)[Lit(value)?]..., (child element | HtmlText | HtmlControl)... ]`.
//! A `.vue`/`.svelte` file parses as HTML too, so its `<template>` markup is lowered the
//! same way. To make the markup family converge cross-dialect, dialect idioms are
//! normalized into the common IL: framework directives are classified (events/bookkeeping
//! dropped; `:src`/`bind:value`/`v-model` → the rendered attribute with its expression as
//! value); routing components/props are mapped (`router-link`→`a`, `to`→`href`); and
//! control flow (Vue `v-for`/`v-if`, Svelte `{#each}`/`{#if}`) becomes an `HtmlControl`
//! wrapper — distinct from a single element so a loop never exact-merges with one element.
//! Anything unrecognized becomes `Raw` (no panics).

mod content;
pub(crate) mod text;

use self::content::{header_node, lower_content, Context};
use self::text::{
    attribute_value, compact_expression, split_top_level, spread_value, vue_repeat_header, Edge,
};
use crate::css::add_declaration;
use crate::lower::Lowering;
use nose_il::{
    FileId, Il, Interner, Lang, NodeId, NodeKind, Payload, RegionKind, SourceGranularity, Span,
    Symbol, UnitBodyKind, UnitContainerKind, UnitDomain, UnitDomains, UnitEvidenceFlag, UnitKind,
    UnitOrigin, UnitSubkind,
};
use tree_sitter::Node as TsNode;

pub(crate) fn lower(
    file: FileId,
    path: &str,
    src: &[u8],
    interner: &Interner,
) -> anyhow::Result<Il> {
    lower_with_container(file, path, src, UnitContainerKind::HtmlDocument, interner)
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
        crate::lower::grammar::HTML,
        || tree_sitter_html::LANGUAGE.into(),
        Lang::Html,
        |lo, root| lower_document(lo, root, container_kind),
    )
}

fn lower_document(lo: &mut Lowering, root: TsNode, container_kind: UnitContainerKind) -> NodeId {
    let span = lo.span(root);
    let context = Context {
        pre: false,
        inside: Edge::Block,
        container_kind,
        span,
    };
    let nodes = root.named_children(&mut root.walk()).collect::<Vec<_>>();
    let kids = lower_content(lo, &nodes, 0, lo.src.len(), context);
    lo.add(NodeKind::Module, Payload::None, span, &kids)
}

#[derive(Clone, Copy)]
enum MarkupControlKind {
    Repeat,
    Conditional,
}

impl MarkupControlKind {
    const fn name(self) -> &'static str {
        match self {
            Self::Repeat => "repeat",
            Self::Conditional => "if",
        }
    }

    const fn evidence(self) -> UnitEvidenceFlag {
        match self {
            Self::Repeat => UnitEvidenceFlag::RepeatControl,
            Self::Conditional => UnitEvidenceFlag::ConditionalControl,
        }
    }
}

/// The canonical name of an element, or of its start tag.
fn tag_name(lo: &Lowering, node: TsNode, container_kind: UnitContainerKind) -> String {
    let tag = match node.kind() {
        "element" => node
            .named_child(0)
            .filter(|c| matches!(c.kind(), "start_tag" | "self_closing_tag")),
        _ => Some(node),
    };
    let raw = tag
        .and_then(|tag| tag.named_child(0))
        .map_or("", |name| lo.text(name));
    let lower = raw.to_ascii_lowercase();
    let name = canonical_tag_name(&lower);
    // `<Button>` in a component file is a component, `<button>` an element.
    let component = container_kind != UnitContainerKind::HtmlDocument
        && raw.starts_with(|c: char| c.is_ascii_uppercase());
    if component && name == lower {
        raw.to_string()
    } else {
        name.to_string()
    }
}

/// Lower an element subtree → `HtmlElement(tag)`. Every element registers as a detection unit;
/// the size gate keeps trivial single elements from matching.
///
/// `pre`: are we inside a whitespace-PRESERVING element (`<pre>`/`<textarea>`)? There
/// the renderer keeps whitespace verbatim, so collapsing it would merge DOM-distinct
/// blocks — a false merge. Elsewhere [`text::flow_text`] decides what renders.
fn lower_element(
    lo: &mut Lowering,
    node: TsNode,
    pre: bool,
    container_kind: UnitContainerKind,
) -> NodeId {
    let span = lo.span(node);
    let mut tag = None;
    let mut children = Vec::new();
    let mut has_rendered_attrs = false;
    let mut has_bound_attrs = false;
    // Vue control directives (`v-for`/`v-if`) on this element wrap it in an HtmlControl.
    let mut controls = Vec::new();
    let mut content = Vec::new();
    let (mut from, mut to) = (node.end_byte(), node.end_byte());
    for c in node.named_children(&mut node.walk()) {
        match c.kind() {
            "start_tag" | "self_closing_tag" => {
                let lowered = lower_tag(lo, c, container_kind);
                if tag.is_none() {
                    tag = lowered.tag;
                    controls = lowered.controls;
                    from = c.end_byte();
                }
                has_rendered_attrs |= lowered.has_rendered_attrs;
                has_bound_attrs |= lowered.has_bound_attrs;
                children.extend(lowered.attrs);
            }
            "end_tag" => to = c.start_byte(),
            _ => content.push(c),
        }
    }
    let tag_sym = tag.unwrap_or_else(|| lo.sym(""));
    let name = lo.interner.resolve(tag_sym);
    let preserves = matches!(name, "pre" | "textarea");
    if preserves {
        // The parser drops a line break right after the start tag.
        let rest = lo.src.get(from..to).unwrap_or_default();
        from += [&b"\r\n"[..], b"\n"]
            .iter()
            .find(|line| rest.starts_with(line))
            .map_or(0, |line| line.len());
    }
    let context = Context {
        pre: pre || preserves,
        inside: Edge::inside(name),
        container_kind,
        span,
    };
    children.extend(lower_content(lo, &content, from, to, context));
    let el = lo.add(
        NodeKind::HtmlElement,
        Payload::Name(tag_sym),
        span,
        &children,
    );
    let unit_name = tag.map(|_| lo.sym(&name.to_ascii_lowercase()));
    lo.push_unit_with_origin(
        el,
        UnitKind::Block,
        unit_name,
        html_element_origin(
            container_kind,
            &controls,
            has_rendered_attrs,
            has_bound_attrs,
        ),
    );
    controls.iter().rev().fold(el, |inner, (kind, header)| {
        let header = header_node(lo, header, span);
        let kind = Payload::Name(lo.sym(kind.name()));
        lo.add(NodeKind::HtmlControl, kind, span, &[header, inner])
    })
}

fn html_element_origin(
    container_kind: UnitContainerKind,
    controls: &[(MarkupControlKind, String)],
    has_rendered_attrs: bool,
    has_bound_attrs: bool,
) -> UnitOrigin {
    let mut origin = UnitOrigin::new(
        UnitDomains::of(UnitDomain::Markup),
        UnitSubkind::HtmlElement,
        UnitBodyKind::DeclarativeDenotation,
        SourceGranularity::Element,
        RegionKind::Markup,
    )
    .with_container(container_kind);
    for (control, _) in controls {
        origin = origin
            .with_evidence(UnitEvidenceFlag::ContainsMarkupControl)
            .with_evidence(control.evidence());
    }
    if has_bound_attrs {
        origin = origin.with_evidence(UnitEvidenceFlag::BoundAttributes);
    } else if has_rendered_attrs {
        origin = origin.with_evidence(UnitEvidenceFlag::StaticAttrsOnly);
    }
    origin
}

struct LoweredTag {
    tag: Option<Symbol>,
    attrs: Vec<NodeId>,
    controls: Vec<(MarkupControlKind, String)>,
    has_rendered_attrs: bool,
    has_bound_attrs: bool,
}

/// Extract `(tag, attributes)` from a `start_tag` / `self_closing_tag`.
fn lower_tag(lo: &mut Lowering, tag_node: TsNode, container_kind: UnitContainerKind) -> LoweredTag {
    let mut tag = None;
    let mut attrs = Vec::new();
    let mut has_rendered_attrs = false;
    let mut has_bound_attrs = false;
    let mut link = false;
    let mut names: Vec<String> = Vec::new();
    for c in Lowering::named_children(tag_node) {
        match c.kind() {
            "tag_name" if tag.is_none() => {
                let name = tag_name(lo, tag_node, container_kind);
                link = name == "a" && !lo.text(c).eq_ignore_ascii_case("a");
                tag = Some(lo.sym(&name));
            }
            "attribute" => {
                let name = attr_name(lo, c);
                // The parser keeps the first of two attributes with one name.
                if names.contains(&name) {
                    continue;
                }
                let expressions = container_kind == UnitContainerKind::SvelteComponent;
                let lowered = lower_attr(lo, c, &name, link, expressions, &names);
                names.push(name);
                if let Some(a) = lowered {
                    has_rendered_attrs = true;
                    has_bound_attrs |= a.bound;
                    attrs.push(a.id);
                }
            }
            _ => {}
        }
    }
    let controls = if names.iter().any(|name| name.starts_with("v-")) {
        vue_controls(lo, tag_node)
    } else {
        Vec::new()
    };
    LoweredTag {
        tag,
        attrs,
        controls,
        has_rendered_attrs,
        has_bound_attrs,
    }
}

/// The Vue control directives on a start tag, outermost first, each with what it depends on:
/// `v-for` → a `repeat`, `v-if`/`v-else-if`/`v-else`/`v-show` → an `if`.
fn vue_controls(lo: &Lowering, tag_node: TsNode) -> Vec<(MarkupControlKind, String)> {
    let mut controls = Lowering::named_children(tag_node)
        .into_iter()
        .filter(|c| c.kind() == "attribute")
        .filter_map(|c| {
            let expression = attr_value(lo, c).unwrap_or("");
            let compact = compact_expression(expression);
            Some(match attr_name(lo, c).as_str() {
                "v-if" => (0, MarkupControlKind::Conditional, compact),
                "v-else-if" => (
                    0,
                    MarkupControlKind::Conditional,
                    format!(":else if {compact}"),
                ),
                "v-else" => (0, MarkupControlKind::Conditional, ":else".to_string()),
                "v-for" => (1, MarkupControlKind::Repeat, vue_repeat_header(expression)),
                "v-show" => (
                    2,
                    MarkupControlKind::Conditional,
                    format!("v-show {compact}"),
                ),
                _ => return None,
            })
        })
        .collect::<Vec<_>>();
    controls.sort_by_key(|(order, ..)| *order);
    controls
        .into_iter()
        .map(|(_, kind, header)| (kind, header))
        .collect()
}

/// The lowercased name of an attribute, with Vue shorthands spelled out.
fn attr_name(lo: &Lowering, attr: TsNode) -> String {
    attr.named_child(0)
        .filter(|c| c.kind() == "attribute_name")
        .map(|name| match lo.exact_text(name.byte_range()) {
            expression if expression.starts_with('{') => expression.to_string(),
            name => canonical_attr_name(&name.to_ascii_lowercase()),
        })
        .unwrap_or_default()
}

/// The value of an attribute without its quotes, or `None` for a boolean attribute.
fn attr_value<'a>(lo: &Lowering<'a>, attr: TsNode) -> Option<&'a str> {
    Lowering::named_children(attr)
        .into_iter()
        .find_map(|c| match c.kind() {
            "attribute_value" => Some(lo.exact_text(c.byte_range())),
            "quoted_attribute_value" => {
                let range = c.byte_range();
                Some(lo.exact_text(range.start + 1..range.end.saturating_sub(1)))
            }
            _ => None,
        })
}

/// `name="value"` → `HtmlAttr(name)[Lit(Name=raw value)]`; a boolean attribute has no
/// value child. The name is lowercased (HTML attribute names are case-insensitive); the
/// value keeps its raw text so the DOM fingerprint and a checker can normalize
/// independently.
struct LoweredAttr {
    id: NodeId,
    bound: bool,
}

fn lower_attr(
    lo: &mut Lowering,
    node: TsNode,
    name: &str,
    link: bool,
    expressions: bool,
    earlier: &[String],
) -> Option<LoweredAttr> {
    let span = lo.span(node);
    let value = attr_value(lo, node);
    // Classify the (possibly dialect-specific) attribute. A directive binding of a real
    // DOM attribute (`:src`→`src`, Svelte `bind:value`→`value`, `v-model`→`value`) keeps
    // the rendered attribute name; its value is the binding EXPRESSION text in braces, as
    // Svelte and JSX spell it (NOT collapsed to a hole), so the exact fingerprint stays
    // faithful — a binding equals neither another expression nor the same text as a literal.
    // The `near` channel abstracts the value (node_tag) so cross-dialect shells still
    // converge structurally.
    let braced = |expression: &str| match compact_expression(expression) {
        // Svelte writes the braces itself; in Vue they are an object literal.
        bound if expressions && bound.starts_with('{') => bound,
        bound => format!("{{{bound}}}"),
    };
    let literal_style =
        name == "style" && value.is_some_and(|style| !style.contains('{') && !style.contains("/*"));
    let (name, value, bound) = match classify_attr(name) {
        AttrKind::Drop => return None,
        AttrKind::Bound(real) => {
            let value = braced(value.unwrap_or(&real));
            (real, Some(value), true)
        }
        AttrKind::Expression => (name.to_string(), value.map(compact_expression), true),
        AttrKind::Shorthand(real) => {
            let value = format!("{{{real}}}");
            (real, Some(value), true)
        }
        AttrKind::Spread(object) => {
            let object = object.as_deref().or(value).unwrap_or("");
            let earlier = earlier.iter().map(String::as_str);
            ("...".to_string(), Some(spread_value(object, earlier)), true)
        }
        AttrKind::Plain => {
            let value = value.map(|value| attribute_value(name, value, expressions));
            (name.to_string(), value, false)
        }
    };
    let name = canonical_rendered_attr(&name, link).to_string();
    let nsym = lo.sym(&name);
    let children = match value {
        // Inline `style="…"` is a CSS declaration block — lower it as a (selector-less)
        // `CssRule` child so the markup fingerprint reuses the full CSS computed-style
        // canonicalization (color/shorthand/unit/cascade) for it. A bound or templated
        // style is a dynamic expression, not a literal block — keep it as a plain attribute.
        Some(style) if literal_style => {
            vec![lower_inline_style(lo, &style, span)]
        }
        Some(value) => {
            let value = Payload::Name(lo.sym(&value));
            vec![lo.add(NodeKind::Lit, value, span, &[])]
        }
        None => Vec::new(),
    };
    Some(LoweredAttr {
        id: lo.add(NodeKind::HtmlAttr, Payload::Name(nsym), span, &children),
        bound,
    })
}

/// Map framework routing components that render a plain anchor to
/// `a`, so a Vue `<router-link>` / Nuxt `<nuxt-link>` / SvelteKit usage converges with a
/// hand-written `<a>`. Other tags pass through (already lowercased).
fn canonical_tag_name(name: &str) -> &str {
    match name {
        "router-link" | "nuxt-link" | "routerlink" => "a",
        other => other,
    }
}

/// Map a framework component's prop to the DOM attribute it renders,
/// so `<router-link :to="x">` (→ `<a href>`) converges with a hand-written `<a href>`.
fn canonical_rendered_attr(name: &str, link: bool) -> &str {
    match name {
        "to" if link => "href",
        other => other,
    }
}

/// How an attribute maps onto rendered DOM.
enum AttrKind {
    /// Framework control/event/bookkeeping — not a rendered attribute. Dropped.
    Drop,
    /// A dynamic binding of a real DOM attribute; the `String` is the rendered name and
    /// the value is an expression (`v-bind:src`→`src`, `bind:value`→`value`, `v-model`→`value`).
    Bound(String),
    /// A directive that renders something of its own (`v-html`, `v-slot:name`, `class:name`).
    Expression,
    /// Svelte `{name}` for `name={name}`.
    Shorthand(String),
    /// All attributes of an object: `v-bind="object"`, `{...object}`.
    Spread(Option<String>),
    /// An ordinary rendered attribute (static or `{…}`-valued).
    Plain,
}

fn classify_attr(name: &str) -> AttrKind {
    // Event handlers, lifecycle/animation, and per-dialect bookkeeping render nothing.
    if name.starts_with("v-on:")
        || name.starts_with("on:")
        || name.starts_with("use:")
        || name.starts_with("transition:")
        || name.starts_with("in:")
        || name.starts_with("out:")
        || name.starts_with("animate:")
        || matches!(name, "key" | "ref" | "bind:this")
        || matches!(
            name,
            "v-for"
                | "v-if"
                | "v-else"
                | "v-else-if"
                | "v-show"
                | "v-cloak"
                | "v-once"
                | "v-bind:key"
                | "v-bind:ref"
        )
    {
        return AttrKind::Drop;
    }
    if matches!(name, "v-html" | "v-text" | "v-slot")
        || name.starts_with("v-slot:")
        || name.starts_with("class:")
        || name.starts_with("style:")
    {
        return AttrKind::Expression;
    }
    if let Some(real) = name.strip_prefix('{').and_then(|n| n.strip_suffix('}')) {
        return match real.strip_prefix("...") {
            Some(object) => AttrKind::Spread(Some(object.to_string())),
            None => AttrKind::Shorthand(real.to_string()),
        };
    }
    if name == "v-bind" {
        return AttrKind::Spread(None);
    }
    if name == "v-model" {
        return AttrKind::Bound("value".to_string());
    }
    if let Some(real) = name
        .strip_prefix("v-bind:")
        .or_else(|| name.strip_prefix("bind:"))
    {
        return AttrKind::Bound(real.to_string());
    }
    AttrKind::Plain
}

/// Canonicalize Vue/Svelte directive shorthands so the two spellings of one binding
/// match: `:x` ≡ `v-bind:x`, `@x` ≡ `v-on:x`, `#x` ≡ `v-slot:x`. Other names pass through (already
/// lowercased). Svelte's explicit `bind:`/`on:` are left as-is.
fn canonical_attr_name(name: &str) -> String {
    if let Some(rest) = name.strip_prefix(':') {
        format!("v-bind:{rest}")
    } else if let Some(rest) = name.strip_prefix('@') {
        format!("v-on:{rest}")
    } else if let Some(rest) = name.strip_prefix('#') {
        format!("v-slot:{rest}")
    } else {
        name.to_string()
    }
}

/// Parse an inline-style value (`color: red; margin: 0`) into a selector-less `CssRule`
/// of `CssDecl(prop)[Lit(Name=token)…]`, mirroring the CSS frontend so value tokens keep
/// their RAW text and the CSS fingerprint can canonicalize them.
fn lower_inline_style(lo: &mut Lowering, value: &str, span: Span) -> NodeId {
    let mut decls = Vec::new();
    for part in split_top_level(value, ';') {
        if let Some((property, value)) = part.split_once(':') {
            if !property.trim().is_empty() {
                decls.push(add_declaration(lo, property, value, span));
            }
        }
    }
    lo.add(NodeKind::CssRule, Payload::None, span, &decls)
}
