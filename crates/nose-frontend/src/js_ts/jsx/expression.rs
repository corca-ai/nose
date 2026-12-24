//! JSX expressions that hold markup: what they repeat over or depend on, spelled without
//! formatting, and the elements they render.

use crate::html::text::{must_stay_apart, repeat_header, squeeze_markup};
use crate::lower::Lowering;
use tree_sitter::Node as TsNode;

/// One rendered part of an expression.
pub(super) enum Part<'t> {
    Header(String),
    Element(TsNode<'t>),
}

pub(super) struct Control<'t> {
    pub(super) kind: &'static str,
    pub(super) parts: Vec<Part<'t>>,
}

/// The control a `{…}` container renders, or its spelling when it holds no element.
///
/// `xs.map((x) => <li/>)` and `c ? <a/> : <b/>` get the headers of the Svelte blocks that
/// render the same. Any other expression is its own header, with a mark for each element.
pub(super) fn control<'t>(lo: &Lowering, container: TsNode<'t>) -> Result<Control<'t>, String> {
    let (spelled, elements) = spell(lo, container);
    if elements.is_empty() {
        return Err(spelled);
    }
    let kind = if spelled.contains(".map(") || spelled.contains(".flatMap(") {
        "repeat"
    } else {
        "if"
    };
    let expression = sole_child(container).map(without_parentheses);
    let parts = expression
        .and_then(|expression| repeat(lo, expression).or_else(|| branches(lo, expression, "")))
        .unwrap_or_else(|| {
            let elements = elements.into_iter().map(Part::Element);
            std::iter::once(Part::Header(spelled))
                .chain(elements)
                .collect()
        });
    Ok(Control { kind, parts })
}

/// The spelling of an expression that is an attribute value.
pub(super) fn attribute(lo: &Lowering, value: TsNode) -> String {
    let mut speller = Speller::new(lo, false);
    speller.walk(value);
    speller.out
}

fn spell<'t>(lo: &Lowering, node: TsNode<'t>) -> (String, Vec<TsNode<'t>>) {
    let mut speller = Speller::new(lo, true);
    speller.walk(node);
    (speller.out, speller.elements)
}

/// The spelling of an expression without markup.
fn plain(lo: &Lowering, node: TsNode) -> Option<String> {
    let (spelled, elements) = spell(lo, node);
    elements.is_empty().then_some(spelled)
}

/// `xs.map((x, i) => <li/>)`.
fn repeat<'t>(lo: &Lowering, call: TsNode<'t>) -> Option<Vec<Part<'t>>> {
    let callee = call.child_by_field_name("function")?;
    let method = callee.child_by_field_name("property")?;
    if call.kind() != "call_expression" || !matches!(lo.text(method), "map" | "flatMap") {
        return None;
    }
    let callback = sole_child(call.child_by_field_name("arguments")?)?;
    let is_async = callback.child(0).is_some_and(|c| c.kind() == "async");
    if callback.kind() != "arrow_function" || is_async {
        return None;
    }
    let mut body = callback.child_by_field_name("body")?;
    if body.kind() == "statement_block" {
        let statement = sole_child(body).filter(|s| s.kind() == "return_statement")?;
        body = sole_child(statement)?;
    }
    let element = Some(without_parentheses(body)).filter(|body| is_markup(*body))?;
    let mut iterable = plain(lo, callee.child_by_field_name("object")?)?;
    let mut links = callee.walk();
    if callee
        .children(&mut links)
        .any(|c| c.kind() == "optional_chain")
    {
        iterable.push('?');
    }
    let binding = callback
        .child_by_field_name("parameter")
        .or_else(|| callback.child_by_field_name("parameters"))?;
    let header = repeat_header(&iterable, &plain(lo, binding)?);
    Some(vec![Part::Header(header), Part::Element(element)])
}

/// `a ? <x/> : b ? <y/> : <z/>`, or with `null` in the last place.
fn branches<'t>(lo: &Lowering, ternary: TsNode<'t>, prefix: &str) -> Option<Vec<Part<'t>>> {
    if ternary.kind() != "ternary_expression" {
        return None;
    }
    let field = |name| ternary.child_by_field_name(name).map(without_parentheses);
    let condition = plain(lo, field("condition")?)?;
    let consequence = field("consequence").filter(|node| is_markup(*node))?;
    let mut parts = vec![
        Part::Header(format!("{prefix}{condition}")),
        Part::Element(consequence),
    ];
    let alternative = field("alternative")?;
    if is_markup(alternative) {
        parts.push(Part::Header(":else".to_string()));
        parts.push(Part::Element(alternative));
    } else if alternative.kind() != "null" {
        parts.extend(branches(lo, alternative, ":else if ")?);
    }
    Some(parts)
}

pub(super) fn is_markup(node: TsNode) -> bool {
    matches!(
        node.kind(),
        "jsx_element" | "jsx_self_closing_element" | "jsx_fragment"
    )
}

/// The only named child besides comments.
pub(super) fn sole_child(node: TsNode) -> Option<TsNode> {
    let mut children = Lowering::named_children(node)
        .into_iter()
        .filter(|child| child.kind() != "comment");
    let first = children.next()?;
    children.next().is_none().then_some(first)
}

/// Whether parentheses only lay out the code, as in `c ? (<a/>) : ('…')`.
fn are_redundant(parentheses: TsNode) -> bool {
    let inner = without_parentheses(parentheses).kind();
    let Some(parent) = parentheses.parent() else {
        return false;
    };
    // Still parenthesized: more than one node inside, as in a Flow cast `(x: T)`.
    if matches!(
        inner,
        "object" | "sequence_expression" | "parenthesized_expression"
    ) || inner.contains("function")
    {
        return false;
    }
    match parent.kind() {
        "ternary_expression" => {
            let is_condition = parent.child_by_field_name("condition") == Some(parentheses);
            let binds_looser = matches!(
                inner,
                "ternary_expression" | "assignment_expression" | "augmented_assignment_expression"
            );
            !(is_condition && binds_looser)
        }
        kind => {
            is_markup(without_parentheses(parentheses))
                || matches!(
                    kind,
                    "jsx_expression"
                        | "return_statement"
                        | "arrow_function"
                        | "arguments"
                        | "parenthesized_expression"
                )
        }
    }
}

fn without_parentheses(mut node: TsNode) -> TsNode {
    while node.kind() == "parenthesized_expression" {
        let Some(inner) = sole_child(node) else { break };
        node = inner;
    }
    node
}

struct Speller<'a, 'l, 't> {
    lo: &'l Lowering<'a>,
    /// Leave a mark for an element instead of its source.
    mark_elements: bool,
    elements: Vec<TsNode<'t>>,
    out: String,
}

impl<'a, 'l, 't> Speller<'a, 'l, 't> {
    fn new(lo: &'l Lowering<'a>, mark_elements: bool) -> Self {
        Self {
            lo,
            mark_elements,
            elements: Vec::new(),
            out: String::new(),
        }
    }

    fn walk(&mut self, node: TsNode<'t>) {
        match node.kind() {
            "comment" | "type_annotation" => {}
            _ if is_markup(node) && self.mark_elements => {
                self.elements.push(node);
                self.token("<>");
            }
            _ if is_markup(node) => self.token(&squeeze_markup(self.lo.text(node))),
            "string" | "regex" => self.token(self.lo.text(node)),
            "parenthesized_expression" if are_redundant(node) => {
                self.walk(without_parentheses(node));
            }
            // `(x) => …` is `x => …`.
            "formal_parameters" if self.sole_name(node).is_some() => {
                let name = self.sole_name(node).unwrap_or_default();
                self.token(name);
            }
            _ if node.child_count() == 0 => self.token(self.lo.text(node)),
            kind => {
                let is_block = kind == "statement_block";
                for child in node.children(&mut node.walk()) {
                    self.walk(child);
                    // A line break may be all that ends a statement.
                    if is_block && child.is_named() && !self.out.ends_with([';', '}']) {
                        self.token(";");
                    }
                }
            }
        }
    }

    fn sole_name(&self, parameters: TsNode<'t>) -> Option<&'a str> {
        let mut parameter = sole_child(parameters)?;
        if parameter.kind() == "required_parameter" {
            let typed = parameter.child_by_field_name("type").is_some();
            if parameter.named_child_count() != 1 + usize::from(typed) {
                return None;
            }
            parameter = parameter.child_by_field_name("pattern")?;
        }
        (parameter.kind() == "identifier").then(|| self.lo.text(parameter))
    }

    fn token(&mut self, token: &str) {
        // A trailing comma is formatting, except in `[,]`.
        if matches!(token, ")" | "]" | "}")
            && self.out.ends_with(',')
            && !self.out.ends_with("[,")
            && !self.out.ends_with(",,")
        {
            self.out.pop();
        }
        if let (Some(left), Some(right)) = (self.out.chars().last(), token.chars().next()) {
            if must_stay_apart(left, right) {
                self.out.push(' ');
            }
        }
        self.out.push_str(token);
    }
}
