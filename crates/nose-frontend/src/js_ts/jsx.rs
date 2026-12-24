mod expression;

use self::expression::{is_markup, sole_child, Part};
use crate::html::text::{add_text, attribute_value, flow_text, literal_braces, spread_value, Edge};
use crate::lower::Lowering;
use nose_il::{
    Lang, NodeId, NodeKind, Payload, RegionKind, SourceGranularity, Span, UnitBodyKind,
    UnitContainerKind, UnitDomain, UnitDomains, UnitEvidenceFlag, UnitKind, UnitOrigin,
    UnitSubkind,
};
use tree_sitter::Node as TsNode;

pub(super) fn lower_jsx(lo: &mut Lowering, node: TsNode) -> NodeId {
    lower_element(lo, node, false)
}

fn lower_element(lo: &mut Lowering, node: TsNode, pre: bool) -> NodeId {
    let span = lo.span(node);
    let raw_tag = jsx_tag(node).map(|t| lo.text(t));
    let tag = raw_tag.map(canonical_jsx_tag).unwrap_or_default(); // fragment → ""
    let tag_sym = lo.sym(tag);
    let link = tag == "a" && raw_tag != Some("a");
    let mut children = Vec::new();
    let mut has_rendered_attrs = false;
    let mut has_bound_attrs = false;
    let mut names: Vec<String> = Vec::new();
    for attr in jsx_attributes(node) {
        if attr.kind() == "jsx_expression" {
            // `{...props}`
            let value = expression::attribute(lo, attr);
            let value = spread_value(&value, names.iter().map(String::as_str));
            let value = Payload::Name(lo.sym(&value));
            let aspan = lo.span(attr);
            let value = lo.add(NodeKind::Lit, value, aspan, &[]);
            let name = Payload::Name(lo.sym("..."));
            children.push(lo.add(NodeKind::HtmlAttr, name, aspan, &[value]));
            names.push("...".to_string());
            has_bound_attrs = true;
        } else if let Some((name, a)) = lower_jsx_attr(lo, attr, link) {
            has_rendered_attrs = true;
            has_bound_attrs |= a.bound;
            children.push(a.id);
            if names.contains(&name) {
                // The last one wins, which the unordered fingerprint cannot tell.
                children.push(lo.raw("duplicate_attribute", span, &[]));
            }
            names.push(name);
        }
    }
    if !matches!(node.kind(), "jsx_self_closing_element") {
        let pre = pre || matches!(tag, "pre" | "textarea");
        children.extend(lower_content(lo, node, tag, pre));
    }
    let el = lo.add(
        NodeKind::HtmlElement,
        Payload::Name(tag_sym),
        span,
        &children,
    );
    let unit_name = lo.sym(&tag.to_ascii_lowercase());
    lo.push_unit_with_origin(
        el,
        UnitKind::Block,
        Some(unit_name),
        jsx_markup_origin(
            lo.lang,
            raw_tag.is_none(),
            raw_tag.is_some_and(is_jsx_component_tag),
            has_rendered_attrs,
            has_bound_attrs,
        ),
    );
    el
}

fn jsx_markup_origin(
    lang: Lang,
    fragment: bool,
    component_tag: bool,
    has_rendered_attrs: bool,
    has_bound_attrs: bool,
) -> UnitOrigin {
    let mut origin = UnitOrigin::new(
        UnitDomains::of(UnitDomain::Markup),
        if fragment {
            UnitSubkind::MarkupFragment
        } else {
            UnitSubkind::HtmlElement
        },
        UnitBodyKind::DeclarativeDenotation,
        if fragment {
            SourceGranularity::Fragment
        } else {
            SourceGranularity::Element
        },
        RegionKind::Markup,
    )
    .with_container(if lang == Lang::TypeScript {
        UnitContainerKind::Tsx
    } else {
        UnitContainerKind::Jsx
    });
    if component_tag {
        origin = origin.with_evidence(UnitEvidenceFlag::ComponentTag);
    }
    if has_bound_attrs {
        origin = origin.with_evidence(UnitEvidenceFlag::BoundAttributes);
    } else if has_rendered_attrs {
        origin = origin.with_evidence(UnitEvidenceFlag::StaticAttrsOnly);
    }
    origin
}

/// Lower what stands between the opening and the closing tag.
fn lower_content(lo: &mut Lowering, element: TsNode, tag: &str, pre: bool) -> Vec<NodeId> {
    let mut content = Content {
        pre,
        text: String::new(),
        before: Edge::inside(tag),
        children: Vec::new(),
    };
    let nodes = Lowering::named_children(element);
    let mut from = element.start_byte();
    for node in nodes {
        match node.kind() {
            "jsx_opening_element" => from = node.end_byte(),
            // Read from the range up to the next element, which also holds the whitespace the
            // grammar leaves out.
            "jsx_text" | "html_character_reference" => {}
            kind => {
                content
                    .text
                    .push_str(&line_text(lo, from, node.start_byte()));
                from = node.end_byte();
                let span = lo.span(node);
                match kind {
                    "jsx_closing_element" => content.push_text(lo, Edge::inside(tag), span),
                    "jsx_expression" => lower_expression(lo, node, &mut content),
                    _ if is_markup(node) => {
                        let tag = jsx_tag(node).map_or("", |tag| lo.text(tag));
                        let edge = Edge::outside(canonical_jsx_tag(tag));
                        content.push_text(lo, edge, span);
                        let child = lower_element(lo, node, pre);
                        content.push(child, edge);
                    }
                    other => {
                        let child = lo.raw(other, span, &[]);
                        content.push(child, Edge::Inline);
                    }
                }
            }
        }
    }
    content.children
}

/// A string without its quotes.
fn string_text<'a>(lo: &Lowering<'a>, string: TsNode) -> &'a str {
    lo.exact_text(string.start_byte() + 1..string.end_byte().saturating_sub(1))
}

/// The text of a range of JSX: a line break and the indentation around it do not render.
fn line_text(lo: &Lowering, from: usize, to: usize) -> String {
    let source = lo.exact_text(from..to);
    let lines = source.split('\n').collect::<Vec<_>>();
    let last = lines.len() - 1;
    let blank = |c: char| matches!(c, ' ' | '\t' | '\r');
    let lines = lines.into_iter().enumerate().map(|(index, mut line)| {
        if index > 0 {
            line = line.trim_start_matches(blank);
        }
        if index < last {
            line = line.trim_end_matches(blank);
        }
        line
    });
    let lines = lines.filter(|line| !line.is_empty()).collect::<Vec<_>>();
    literal_braces(&lines.join(" "))
}

/// `{title}` → a text node carrying the expression (exact keeps it distinct; near abstracts
/// it). `{items.map(x => <li/>)}` → a `repeat` control wrapping the template; `{c && <a/>}` /
/// `{a ? <X/> : <Y/>}` → an `if` control. The control node keeps a loop distinct from one
/// element, and its headers one loop or condition distinct from another.
fn lower_expression(lo: &mut Lowering, node: TsNode, content: &mut Content) {
    let span = lo.span(node);
    let inner = sole_child(node);
    // `{" "}` is text.
    if let Some(string) = inner.filter(|inner| inner.kind() == "string") {
        let text = string_text(lo, string);
        if !text.contains('\\') {
            content.text.push_str(&literal_braces(text));
            return;
        }
    }
    match expression::control(lo, node) {
        Err(comment) if comment == "{}" => {}
        Err(text) => {
            content.push_text(lo, Edge::Text, span);
            let text = Payload::Name(lo.sym(&text));
            let text = lo.add(NodeKind::HtmlText, text, span, &[]);
            content.push(text, Edge::Text);
        }
        Ok(control) => {
            content.push_text(lo, Edge::Inline, span);
            let mut children = Vec::new();
            for part in control.parts {
                children.push(match part {
                    Part::Element(element) => lower_element(lo, element, content.pre),
                    Part::Header(header) => {
                        let header = Payload::Name(lo.sym(&header));
                        lo.add(NodeKind::Lit, header, span, &[])
                    }
                });
            }
            let kind = Payload::Name(lo.sym(control.kind));
            let control = lo.add(NodeKind::HtmlControl, kind, span, &children);
            content.push(control, Edge::Inline);
        }
    }
}

struct Content {
    pre: bool,
    /// Text read since the last child.
    text: String,
    before: Edge,
    children: Vec<NodeId>,
}

impl Content {
    fn push(&mut self, child: NodeId, edge: Edge) {
        self.children.push(child);
        self.before = edge;
    }

    fn push_text(&mut self, lo: &mut Lowering, after: Edge, span: Span) {
        let text = std::mem::take(&mut self.text);
        let rendered = if self.pre {
            (!text.is_empty()).then_some(text)
        } else {
            flow_text(&text, self.before, after)
        };
        if let Some(text) = rendered {
            add_text(lo, &text, span, &mut self.children);
        }
    }
}

/// DOM tag for a JSX element name: a component keeps its case, which tells `<Select>` from
/// `<select>`; React-Router link components are mapped to `a`.
fn canonical_jsx_tag(name: &str) -> &str {
    match name {
        "Link" | "NavLink" | "RouterLink" => "a",
        other => other,
    }
}

fn is_jsx_component_tag(name: &str) -> bool {
    name.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
}

/// Map a JSX attribute to its rendered DOM attribute, or `None` to drop it (events,
/// React bookkeeping). `className`→`class`, `htmlFor`→`for`, router `to`→`href` on a `link`.
fn canonical_jsx_attr(name: &str, link: bool) -> Option<String> {
    match name {
        "className" => Some("class".to_string()),
        "htmlFor" => Some("for".to_string()),
        "to" if link => Some("href".to_string()),
        "key" | "ref" => None,
        n if n.starts_with("on") && n.len() > 2 && n.as_bytes()[2].is_ascii_uppercase() => None,
        n => Some(n.to_ascii_lowercase()),
    }
}

struct LoweredJsxAttr {
    id: NodeId,
    bound: bool,
}

/// `name="str"` → `HtmlAttr(name)[Lit(value)]`; `name={expr}` → the expression in braces;
/// bare → boolean. Returns `None` for dropped (event/bookkeeping) attributes.
fn lower_jsx_attr(lo: &mut Lowering, attr: TsNode, link: bool) -> Option<(String, LoweredJsxAttr)> {
    let span = lo.span(attr);
    let kids = Lowering::named_children(attr);
    let raw_name = lo.text(*kids.first()?);
    let name = canonical_jsx_attr(raw_name, link)?;
    let value = kids.get(1);
    let bound = value.is_some_and(|value| value.kind() != "string");
    let value = value.map(|value| {
        if bound {
            // Exact distinguishes different bound expressions; near abstracts the value node.
            expression::attribute(lo, *value)
        } else {
            let text = string_text(lo, *value);
            attribute_value(&name, text, false)
        }
    });
    let children: Vec<NodeId> = value
        .map(|value| {
            let value = Payload::Name(lo.sym(&value));
            lo.add(NodeKind::Lit, value, span, &[])
        })
        .into_iter()
        .collect();
    let nsym = lo.sym(&name);
    let id = lo.add(NodeKind::HtmlAttr, Payload::Name(nsym), span, &children);
    Some((name, LoweredJsxAttr { id, bound }))
}

fn jsx_tag(node: TsNode) -> Option<TsNode> {
    if let Some(n) = node.child_by_field_name("name") {
        return Some(n);
    }
    Lowering::named_children(node)
        .into_iter()
        .find(|c| c.kind() == "jsx_opening_element")
        .and_then(|o| o.child_by_field_name("name"))
}

fn jsx_attr_host(node: TsNode) -> Option<TsNode> {
    if node.kind() == "jsx_element" {
        Lowering::named_children(node)
            .into_iter()
            .find(|c| c.kind() == "jsx_opening_element")
    } else {
        Some(node)
    }
}

fn jsx_attributes(node: TsNode) -> Vec<TsNode> {
    match jsx_attr_host(node) {
        Some(h) => Lowering::named_children(h)
            .into_iter()
            .filter(|c| matches!(c.kind(), "jsx_attribute" | "jsx_expression"))
            .collect(),
        None => Vec::new(),
    }
}
