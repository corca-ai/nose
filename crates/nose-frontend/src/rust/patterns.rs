//! What a Rust pattern binds, and what it tests.
//!
//! Both sides address the matched value by position (`value.1`, `value.name`), so `(x, _)` and
//! `(_, x)`, or `Some(0)` and `Some(1)`, stay different.

use super::*;
use crate::lower::{is_trivia, last_named_non_comment};
use crate::tree_sitter_ext::child_at;

/// One step from a matched value to the part that a sub-pattern matches.
#[derive(Clone, PartialEq)]
enum Step {
    Field(String),
    Index(usize),
    /// Counted from the end (`(.., x)`), or different in the alternatives of an or-pattern.
    Unknown(usize),
}

struct Binding {
    name: String,
    path: Vec<Step>,
}

/// The name bound by a pattern that binds its whole value: `x`, `mut x`, `ref x` or `&x`.
pub(super) fn ident_of(lo: &Lowering, pattern: TsNode) -> Option<Symbol> {
    match pattern.kind() {
        "identifier" | "type_identifier" | "field_identifier" => {
            Some(lo.sym(&lo.scoped_name(pattern)))
        }
        "mut_pattern" | "ref_pattern" | "reference_pattern" => {
            ident_of(lo, reference_pattern_inner(pattern)?)
        }
        _ => None,
    }
}

fn reference_pattern_inner(pattern: TsNode) -> Option<TsNode> {
    last_named_non_comment(pattern)
}

/// The assignments that bind the names of `pattern` to the parts of `value`.
pub(super) fn rust_bind_pattern(
    lo: &mut Lowering,
    pattern: TsNode,
    value: NodeId,
    span: Span,
) -> Vec<NodeId> {
    let mut bindings = Vec::new();
    collect_bindings(lo, pattern, &mut Vec::new(), &mut bindings);
    let mut assigns = Vec::new();
    let mut base = value;
    if bindings.len() > 1 && !can_repeat(lo, value, &bindings) {
        base = bind_temporary(lo, pattern, value, span, &mut assigns);
    }
    for binding in bindings {
        let lhs = lo.var(&binding.name, span);
        let rhs = project(lo, base, &binding.path, span);
        assigns.push(lo.add(NodeKind::Assign, Payload::None, span, &[lhs, rhs]));
    }
    assigns
}

/// What each name that `pattern` binds stands for: a part of `value`.
pub(super) fn pattern_places(
    lo: &mut Lowering,
    pattern: TsNode,
    value: NodeId,
    span: Span,
) -> Vec<(Symbol, NodeId)> {
    let mut bindings = Vec::new();
    collect_bindings(lo, pattern, &mut Vec::new(), &mut bindings);
    let mut places = Vec::new();
    for binding in bindings {
        let place = project(lo, value, &binding.path, span);
        places.push((lo.sym(&binding.name), place));
    }
    places
}

/// A condition that reads the names in `places`: the guard of an arm, or a later part of an
/// `if let` chain.
pub(super) fn lower_condition_with(
    lo: &mut Lowering,
    condition: TsNode,
    places: &[(Symbol, NodeId)],
) -> NodeId {
    let declared = crate::lower::declared_names(lo, condition, name_use);
    let lowered =
        crate::lower::with_bound_places(lo, places.to_vec(), |lo| lower_expr(lo, condition));
    if places.iter().any(|(name, _)| declared.contains(name)) {
        // `x if xs.any(|x| ..)`: two variables share the name, so the condition stays opaque.
        return lo.raw("rust_guard_scope", lo.span(condition), &[lowered]);
    }
    lowered
}

/// Evaluate `value` once and use the result by name.
pub(super) fn bind_temporary(
    lo: &mut Lowering,
    pattern: TsNode,
    value: NodeId,
    span: Span,
    assigns: &mut Vec<NodeId>,
) -> NodeId {
    let lhs = lo.matched_var(pattern, span);
    assigns.push(lo.add(NodeKind::Assign, Payload::None, span, &[lhs, value]));
    lo.matched_var(pattern, span)
}

/// Whether `value` can be read again after each of `bindings` has been assigned.
fn can_repeat(lo: &Lowering, value: NodeId, bindings: &[Binding]) -> bool {
    match (lo.b.kind(value), lo.b.payload(value)) {
        (NodeKind::Var, Payload::Name(name)) => {
            let name = lo.interner.resolve(name);
            bindings.iter().all(|binding| binding.name != name)
        }
        (NodeKind::Lit, _) => true,
        (NodeKind::Seq, Payload::Name(tag)) if lo.interner.resolve(tag) == "tuple_expression" => {
            lo.b.children(value)
                .iter()
                .all(|&element| can_repeat(lo, element, bindings))
        }
        _ => false,
    }
}

fn project(lo: &mut Lowering, base: NodeId, path: &[Step], span: Span) -> NodeId {
    path.iter().fold(base, |base, step| match step {
        Step::Field(field) => {
            if let Some(element) = tuple_element(lo, base, field) {
                return element;
            }
            let field = lo.sym(field);
            lo.add(NodeKind::Field, Payload::Name(field), span, &[base])
        }
        Step::Index(index) => {
            let index = lo.int_lit(&index.to_string(), span);
            lo.add(NodeKind::Index, Payload::None, span, &[base, index])
        }
        Step::Unknown(index) => {
            let index = lo.int_lit(&index.to_string(), span);
            lo.raw("rust_pattern_position", span, &[base, index])
        }
    })
}

/// `(a, b).1` is `b`.
fn tuple_element(lo: &Lowering, base: NodeId, field: &str) -> Option<NodeId> {
    let (NodeKind::Seq, Payload::Name(tag)) = (lo.b.kind(base), lo.b.payload(base)) else {
        return None;
    };
    if lo.interner.resolve(tag) != "tuple_expression" {
        return None;
    }
    lo.b.children(base)
        .get(field.parse::<usize>().ok()?)
        .copied()
}

fn collect_bindings(lo: &Lowering, pattern: TsNode, path: &mut Vec<Step>, out: &mut Vec<Binding>) {
    match pattern.kind() {
        "identifier" | "shorthand_field_identifier" if is_binding_name(lo.text(pattern)) => {
            out.push(Binding {
                name: lo.scoped_name(pattern).into_owned(),
                path: path.clone(),
            });
        }
        "match_pattern" => {
            if let Some(inner) = first_named_non_comment(pattern) {
                collect_bindings(lo, inner, path, out);
            }
        }
        "mut_pattern" | "ref_pattern" | "reference_pattern" => {
            if let Some(inner) = reference_pattern_inner(pattern) {
                collect_bindings(lo, inner, path, out);
            }
        }
        "captured_pattern" => {
            for part in Lowering::named_children(pattern) {
                collect_bindings(lo, part, path, out);
            }
        }
        "or_pattern" => collect_or_bindings(lo, pattern, path, out),
        _ => {
            for (step, part) in pattern_parts(lo, pattern) {
                path.push(step);
                collect_bindings(lo, part, path, out);
                path.pop();
            }
        }
    }
}

/// Every alternative binds the same names, but `A(x, _) | B(_, x)` binds them to other parts.
fn collect_or_bindings(
    lo: &Lowering,
    pattern: TsNode,
    path: &mut Vec<Step>,
    out: &mut Vec<Binding>,
) {
    let mut alternatives = Vec::new();
    for part in Lowering::named_children(pattern) {
        let mut bindings = Vec::new();
        collect_bindings(lo, part, path, &mut bindings);
        alternatives.push(bindings);
    }
    let mut alternatives = alternatives.into_iter();
    let mut bindings = alternatives.next().unwrap_or_default();
    for other in alternatives {
        for (index, binding) in bindings.iter_mut().enumerate() {
            let agrees = other
                .iter()
                .any(|other| other.name == binding.name && other.path == binding.path);
            if !agrees {
                binding.path = path.clone();
                binding.path.push(Step::Unknown(index));
            }
        }
    }
    out.append(&mut bindings);
}

/// The sub-patterns of a tuple, slice, tuple-struct or struct pattern with their positions.
/// `_` is an anonymous token, so the named children alone do not give the position.
fn pattern_parts<'a>(lo: &Lowering, pattern: TsNode<'a>) -> Vec<(Step, TsNode<'a>)> {
    if pattern.kind() == "struct_pattern" {
        return Lowering::named_children(pattern)
            .into_iter()
            .filter(|child| child.kind() == "field_pattern")
            .filter_map(|field| {
                let name = field.child_by_field_name("name")?;
                let part = field.child_by_field_name("pattern").unwrap_or(name);
                Some((Step::Field(lo.text(name).to_string()), part))
            })
            .collect();
    }
    let is_slice = pattern.kind() == "slice_pattern";
    if !is_slice && !matches!(pattern.kind(), "tuple_pattern" | "tuple_struct_pattern") {
        return Vec::new();
    }
    let path = (pattern.kind() == "tuple_struct_pattern")
        .then(|| constructor_path_node(pattern))
        .flatten()
        .map(|path| path.id());
    let mut parts = Vec::new();
    let mut after_rest = false;
    for child in (0..pattern.child_count()).filter_map(|index| child_at(pattern, index)) {
        let is_part = child.is_named() && Some(child.id()) != path && !is_trivia(child.kind());
        if child.kind() == "remaining_field_pattern" {
            after_rest = true;
        } else if is_part || child.kind() == "_" {
            let position = parts.len();
            let step = if after_rest {
                Step::Unknown(position)
            } else if is_slice {
                Step::Index(position)
            } else {
                Step::Field(position.to_string())
            };
            parts.push((step, child));
        }
    }
    parts
}

/// Rust resolves a bare identifier pattern by scope: `None` and `MAX` are compared, `x` binds.
/// The naming lints make the case of the first letter a reliable sign.
pub(super) fn is_binding_name(name: &str) -> bool {
    let name = name.strip_prefix("r#").unwrap_or(name);
    !name.trim_start_matches('_').starts_with(char::is_uppercase)
}

/// Whether `pattern` accepts every value: a binding, `_`, or a tuple of those.
pub(super) fn is_irrefutable(lo: &Lowering, pattern: TsNode) -> bool {
    match pattern.kind() {
        "_" | "wildcard_pattern" | "remaining_field_pattern" => true,
        "identifier" | "shorthand_field_identifier" => is_binding_name(lo.text(pattern)),
        "mut_pattern" | "ref_pattern" | "reference_pattern" => {
            reference_pattern_inner(pattern).is_some_and(|inner| is_irrefutable(lo, inner))
        }
        "tuple_pattern" => pattern_parts(lo, pattern)
            .iter()
            .all(|(_, part)| is_irrefutable(lo, *part)),
        _ => false,
    }
}

/// One test per refutable part of a compound pattern, for example `value.0 == 0` for `Some(0)`.
pub(super) fn rust_part_tests(
    lo: &mut Lowering,
    pattern: TsNode,
    value: NodeId,
    span: Span,
) -> Vec<NodeId> {
    let mut tests = Vec::new();
    for (step, part) in pattern_parts(lo, pattern) {
        if is_irrefutable(lo, part) {
            continue;
        }
        let value = project(lo, value, &[step], span);
        if pattern.kind() == "tuple_pattern" && part.kind() == "tuple_struct_pattern" {
            // The Rust-specific shape of a constructor inside a tuple stays visible and closed.
            let part = lower_expr(lo, part);
            tests.push(lo.add(NodeKind::BinOp, Payload::Op(Op::Eq), span, &[value, part]));
            continue;
        }
        tests.extend(lower_match_pattern_condition(lo, value, part, span));
    }
    tests
}

/// `_` is an anonymous token, so it needs its own node for `[1, _]` to differ from `[_, 1]`.
pub(super) fn lower_slice_pattern(lo: &mut Lowering, node: TsNode) -> NodeId {
    let mut kids = Vec::new();
    for child in (0..node.child_count()).filter_map(|index| child_at(node, index)) {
        if child.kind() == "_" {
            let tag = lo.sym(rust_pattern_tag("wildcard_pattern"));
            let span = lo.span(child);
            kids.push(lo.add(NodeKind::Seq, Payload::Name(tag), span, &[]));
        } else if child.is_named() && !is_trivia(child.kind()) {
            kids.push(lower_expr(lo, child));
        }
    }
    let tag = lo.sym("array_expression");
    lo.add(NodeKind::Seq, Payload::Name(tag), lo.span(node), &kids)
}

pub(super) fn lower_pattern_surface(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let constructor_path = matches!(node.kind(), "tuple_struct_pattern" | "struct_pattern")
        .then(|| constructor_path_node(node))
        .flatten();
    let constructor_id = constructor_path.map(|path| path.id());
    let mut kids = Vec::new();
    if let Some(path) = constructor_path {
        kids.push(lower_expr(lo, path));
    }
    kids.extend(
        Lowering::named_children(node)
            .into_iter()
            .filter(|child| Some(child.id()) != constructor_id)
            .filter(|child| !is_type_level(child.kind()))
            .filter(|child| child.kind() != "mutable_specifier")
            .map(|child| lower_expr(lo, child)),
    );
    lo.add(
        NodeKind::Seq,
        Payload::Name(lo.sym(rust_pattern_tag(node.kind()))),
        span,
        &kids,
    )
}

fn rust_pattern_tag(kind: &str) -> &'static str {
    match kind {
        "tuple_struct_pattern" => "rust_tuple_struct_pattern",
        "struct_pattern" => "rust_struct_pattern",
        "field_pattern" => "rust_field_pattern",
        "remaining_field_pattern" => "rust_remaining_field_pattern",
        "captured_pattern" => "rust_captured_pattern",
        "or_pattern" => "rust_or_pattern",
        "wildcard_pattern" => "rust_wildcard_pattern",
        "shorthand_field_identifier_pattern" => "rust_shorthand_field_identifier_pattern",
        _ => "rust_pattern",
    }
}
