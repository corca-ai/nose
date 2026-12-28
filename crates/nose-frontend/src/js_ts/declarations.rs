use super::expressions::lower_expr;
use super::node_timers::record_commonjs_node_timers_promise_import_bindings;
use super::outer_names::with_outer_names;
use super::syntax::static_string_key;
use super::{lower_block, lower_stmt};
use crate::lower::{first_named_non_comment, is_trivia, last_named_non_comment, Lowering};
use crate::tree_sitter_ext::child_at;
use nose_il::{
    LitClass, NodeId, NodeKind, Payload, RegionKind, SourceBindingKind, SourceFactKind,
    SourceGranularity, SourceProtocolKind, Span, UnitBodyKind, UnitDomain, UnitDomains,
    UnitEvidenceFlag, UnitKind, UnitOrigin, UnitSubkind,
};
use std::borrow::Cow;
use tree_sitter::Node as TsNode;

pub(super) fn lower_func(lo: &mut Lowering, node: TsNode, method: bool) -> NodeId {
    with_outer_names(lo, node, |lo| {
        crate::lower::function_unit(lo, node, method, lower_params, |lo, body| {
            lower_modified_func_body(lo, node, body)
        })
    })
}

/// The body of `function`, with the boundary that its `async` or `*` modifier adds.
fn lower_modified_func_body(lo: &mut Lowering, function: TsNode, body: TsNode) -> NodeId {
    let span = lo.span(function);
    let mut lowered = lower_func_body(lo, body);
    let mut statements = lower_destructured_params(lo, function);
    if !statements.is_empty() {
        statements.push(lowered);
        lowered = lo.add(NodeKind::Block, Payload::None, lo.span(body), &statements);
    }
    if crate::lower::node_has_child_kind(function, "*") {
        // Calling a generator runs nothing, even without a `yield` in its body.
        let generator = lo.raw("generator_function", span, &[]);
        lowered = lo.add(
            NodeKind::Block,
            Payload::None,
            lo.span(body),
            &[generator, lowered],
        );
    }
    if crate::lower::node_has_child_kind(function, "async") {
        lowered = lo.protocol_boundary(
            span,
            SourceProtocolKind::AsyncFunction,
            "async_function",
            &[lowered],
        );
    }
    lowered
}

/// A function body is normally a `statement_block`, but arrow functions may have
/// an expression body.
fn lower_func_body(lo: &mut Lowering, body: TsNode) -> NodeId {
    if body.kind() == "statement_block" {
        lower_block(lo, body)
    } else {
        let span = lo.span(body);
        let e = lower_expr(lo, body);
        let ret = lo.add(NodeKind::Return, Payload::None, span, &[e]);
        lo.add(NodeKind::Block, Payload::None, span, &[ret])
    }
}

pub(super) fn lower_class(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let name = node.child_by_field_name("name").map(|n| lo.sym(lo.text(n)));
    let body = node.child_by_field_name("body");
    let block = match body {
        Some(b) => super::lower_stmt_list(lo, b, NodeKind::Block, true),
        None => lo.empty_block(span),
    };
    let mut class_children = Lowering::named_children(node)
        .into_iter()
        .filter(|child| child.kind() == "class_heritage")
        .flat_map(Lowering::named_children)
        .filter_map(|clause_or_value| match clause_or_value.kind() {
            // tree-sitter-typescript wraps the expression in `extends_clause`.
            "extends_clause" => clause_or_value.child_by_field_name("value"),
            // `implements` is type-only and deliberately absent from runtime IL.
            "implements_clause" => None,
            // tree-sitter-javascript puts the heritage expression directly
            // under `class_heritage`.
            _ => Some(clause_or_value),
        })
        .map(|value| lower_expr(lo, value))
        .collect::<Vec<_>>();
    let class_body = if class_children.is_empty() {
        block
    } else {
        class_children.push(block);
        lo.add(
            NodeKind::Seq,
            Payload::Name(lo.sym("js_class_definition")),
            span,
            &class_children,
        )
    };
    let unit_root = lower_own_decorated_definition(lo, node, class_body);
    lo.push_unit_with_origin(
        unit_root,
        UnitKind::Class,
        name,
        UnitOrigin::new(
            UnitDomains::of(UnitDomain::ImplementationType),
            UnitSubkind::Class,
            UnitBodyKind::Implementation,
            SourceGranularity::WholeUnit,
            RegionKind::Code,
        )
        .with_evidence(UnitEvidenceFlag::HasReusableBody),
    );
    unit_root
}

pub(super) fn lower_decorator(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let kids: Vec<NodeId> = Lowering::named_children(node)
        .into_iter()
        .map(|child| lower_expr(lo, child))
        .collect();
    lo.add(
        NodeKind::Seq,
        Payload::Name(lo.sym("js_decorator")),
        span,
        &kids,
    )
}

pub(super) fn lower_class_static_block(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let kids: Vec<NodeId> = Lowering::named_children(node)
        .into_iter()
        .filter_map(|child| lower_stmt(lo, child, false))
        .collect();
    lo.add(
        NodeKind::Seq,
        Payload::Name(lo.sym("js_class_static_block")),
        span,
        &kids,
    )
}

pub(super) fn lower_decorated_definition(
    lo: &mut Lowering,
    decorators: Vec<NodeId>,
    definition_span: Span,
    decorated_span: Span,
    lowered: NodeId,
) -> NodeId {
    lo.record_source_fact(
        definition_span,
        SourceFactKind::Binding(SourceBindingKind::DecoratedDefinition),
    );
    if decorated_span != definition_span {
        lo.record_source_fact(
            decorated_span,
            SourceFactKind::Binding(SourceBindingKind::DecoratedDefinition),
        );
    }
    let mut kids = decorators;
    kids.push(lowered);
    let wrapper = lo.add(
        NodeKind::Seq,
        Payload::Name(lo.sym("js_decorated_definition")),
        decorated_span,
        &kids,
    );
    retarget_last_unit_root(lo, lowered, wrapper);
    wrapper
}

pub(super) fn lower_own_decorated_definition(
    lo: &mut Lowering,
    node: TsNode,
    lowered: NodeId,
) -> NodeId {
    let decorators: Vec<TsNode> = Lowering::named_children(node)
        .into_iter()
        .filter(|child| child.kind() == "decorator")
        .collect();
    if decorators.is_empty() {
        return lowered;
    }
    let kids: Vec<NodeId> = decorators
        .into_iter()
        .map(|decorator| lower_decorator(lo, decorator))
        .collect();
    lower_decorated_definition(lo, kids, lo.span(node), lo.span(node), lowered)
}

fn retarget_last_unit_root(lo: &mut Lowering, from: NodeId, to: NodeId) {
    if let Some(unit) = lo.units.last_mut().filter(|unit| unit.root == from) {
        unit.root = to;
    }
}

pub(super) fn lower_field(lo: &mut Lowering, node: TsNode) -> Option<NodeId> {
    // `name = value;` field initializer → Assign; bare declarations are dropped.
    let span = lo.span(node);
    let name = node.child_by_field_name("name")?;
    let value = node.child_by_field_name("value")?;
    let lhs = {
        let s = lo.span(name);
        lo.var(lo.text(name), s)
    };
    let rhs = lower_expr(lo, value);
    Some(lo.add(NodeKind::Assign, Payload::None, span, &[lhs, rhs]))
}

fn lower_params(lo: &mut Lowering, params: TsNode, out: &mut Vec<NodeId>) {
    // A single arrow parameter can arrive as the parameter node itself rather than a
    // `formal_parameters` container. Preserve it as one coordinate even for patterns.
    if matches!(
        params.kind(),
        "identifier"
            | "undefined"
            | "required_parameter"
            | "optional_parameter"
            | "assignment_pattern"
            | "rest_pattern"
            | "object_pattern"
            | "array_pattern"
    ) {
        lower_param(lo, params, out);
        return;
    }
    for p in Lowering::named_children(params) {
        lower_param(lo, p, out);
    }
}

/// `{ a, b: c }` as a parameter, if the function has no parameter that is harder to bind.
fn destructured_params<'t>(
    lo: &Lowering<'t>,
    function: TsNode<'t>,
) -> Vec<(TsNode<'t>, TsNode<'t>)> {
    // Calling a generator takes the parameters apart, but does not run its body.
    if crate::lower::node_has_child_kind(function, "*") {
        return Vec::new();
    }
    let params = match function.child_by_field_name("parameters") {
        Some(params) => Lowering::named_children(params),
        None => return Vec::new(),
    };
    let mut found = Vec::new();
    for param in params.into_iter().filter(|param| !is_trivia(param.kind())) {
        if plain_parameter_identifier(param) {
            continue;
        }
        let pattern = match param.kind() {
            "object_pattern" => Some(param),
            "required_parameter" if param.child_by_field_name("value").is_none() => {
                param.child_by_field_name("pattern")
            }
            _ => None,
        };
        let pattern = pattern.filter(|&it| object_pattern_projections(lo, it).is_some());
        let Some(pattern) = pattern else {
            return Vec::new();
        };
        found.push((param, pattern));
    }
    found
}

/// `const { a } = parameter` for each parameter that is a pattern.
fn lower_destructured_params(lo: &mut Lowering, function: TsNode) -> Vec<NodeId> {
    let mut statements = Vec::new();
    for (_, pattern) in destructured_params(lo, function) {
        let span = lo.span(pattern);
        let base = lo.matched_var(pattern, span);
        statements
            .extend(lower_static_projection_pattern(lo, pattern, base, span).unwrap_or_default());
    }
    statements
}

fn lower_param(lo: &mut Lowering, param: TsNode, out: &mut Vec<NodeId>) {
    let span = lo.span(param);
    let function = std::iter::successors(param.parent(), |node| node.parent())
        .take(2)
        .find(|node| node.child_by_field_name("parameters").is_some());
    let taken_apart = function
        .filter(|_| !plain_parameter_identifier(param))
        .map_or_else(Vec::new, |function| destructured_params(lo, function));
    if let Some(&(_, pattern)) = taken_apart.iter().find(|(it, _)| it.id() == param.id()) {
        let name = lo.matched_name(pattern);
        out.push(lo.add(NodeKind::Param, Payload::Name(name), span, &[]));
        return;
    }
    let payload = param_name(lo, param)
        .map(|name| Payload::Name(lo.sym(&name)))
        .unwrap_or(Payload::None);
    if let Some(domain) = lo.type_domain_from_text_with_dependencies(lo.text(param)) {
        lo.record_param_domain_resolution(span, domain);
    }
    if plain_parameter_identifier(param) {
        super::array_parameters::record(lo, param);
        super::keyed_parameters::record(lo, param);
    }
    let shape = non_plain_parameter_shape(lo, param);
    out.push(lo.add(NodeKind::Param, payload, span, &shape));
}

fn non_plain_parameter_shape(lo: &mut Lowering, param: TsNode) -> Vec<NodeId> {
    if plain_parameter_identifier(param) {
        return Vec::new();
    }

    let assignment = first_named_descendant_of_kind(param, &["assignment_pattern"]);
    let rest = first_named_descendant_of_kind(param, &["rest_pattern"]);
    let destructured = first_named_descendant_of_kind(param, &["object_pattern", "array_pattern"]);
    let has_default = assignment.is_some() || param.child_by_field_name("value").is_some();
    let surface = if has_default {
        "js_default_parameter"
    } else if rest.is_some() {
        "js_rest_parameter"
    } else if destructured.is_some() {
        "js_destructured_parameter"
    } else {
        "js_non_plain_parameter"
    };
    let default_value = assignment
        .and_then(|assignment| {
            assignment
                .child_by_field_name("right")
                .or_else(|| last_named_non_comment(assignment))
        })
        .or_else(|| {
            (surface == "js_default_parameter")
                .then(|| param.child_by_field_name("value"))
                .flatten()
        })
        .map(|value| lower_expr(lo, value));
    let marker_children = default_value.into_iter().collect::<Vec<_>>();
    let marker = lo.raw(surface, lo.span(param), &marker_children);
    vec![marker]
}

fn plain_parameter_identifier(param: TsNode) -> bool {
    if matches!(param.kind(), "identifier" | "undefined") {
        return true;
    }
    // `x?` is `undefined` if it is left out, like any other parameter.
    matches!(param.kind(), "required_parameter" | "optional_parameter")
        && param.child_by_field_name("value").is_none()
        && param
            .child_by_field_name("pattern")
            .or_else(|| first_named_non_comment(param))
            .is_some_and(|pattern| matches!(pattern.kind(), "identifier" | "undefined"))
}

fn first_named_descendant_of_kind<'a>(root: TsNode<'a>, expected: &[&str]) -> Option<TsNode<'a>> {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if expected.contains(&node.kind()) {
            return Some(node);
        }
        stack.extend(Lowering::named_children(node));
    }
    None
}

fn param_name<'a>(lo: &Lowering<'a>, p: TsNode<'a>) -> Option<Cow<'a, str>> {
    let name = match p.kind() {
        "identifier" | "shorthand_property_identifier_pattern" | "undefined" => Some(p),
        "required_parameter" | "optional_parameter" => p
            .child_by_field_name("pattern")
            .or_else(|| first_named_non_comment(p)),
        _ => first_named_non_comment(p),
    };
    // The marker of the parameter says that `...rest` takes the rest.
    let name = match name {
        Some(rest) if rest.kind() == "rest_pattern" => first_named_non_comment(rest),
        name => name,
    };
    name.map(|name| lo.scoped_name(name))
}

pub(super) fn lower_var_decl(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    // One or more `variable_declarator`s → a Block of Assigns (or a single Assign).
    let mut assigns = Vec::new();
    for d in Lowering::named_children(node) {
        if d.kind() != "variable_declarator" {
            continue;
        }
        let dspan = lo.span(d);
        let name_node = d.child_by_field_name("name");
        let value_node = d.child_by_field_name("value");
        let rhs = match value_node {
            // `const f = (…) => {…}` / `const f = function(){…}` is a *named function*,
            // not an inline lambda — lower it to a `Func` unit so it is extracted and
            // matched like any function. (Modern JS/TS defines most functions this way;
            // without this, arrow-const-heavy files yield zero detection units.)
            Some(v) if is_func_value(v.kind()) => {
                let nsym = name_node
                    .filter(|n| n.kind() == "identifier")
                    .map(|n| lo.sym(lo.text(n)));
                lower_func_value(lo, v, nsym)
            }
            Some(v) => lower_expr(lo, v),
            None => lo.add(NodeKind::Lit, Payload::Lit(LitClass::Null), dspan, &[]),
        };
        if let (Some(name), Some(value)) = (name_node, value_node) {
            record_commonjs_node_timers_promise_import_bindings(lo, node, name, value, dspan);
            if let Some(mut projected) = lower_static_projection_pattern(lo, name, rhs, dspan) {
                assigns.append(&mut projected);
                continue;
            }
        }
        let lhs = match name_node {
            Some(n) => lower_expr(lo, n),
            None => lo.empty_block(dspan),
        };
        assigns.push(lo.add(NodeKind::Assign, Payload::None, dspan, &[lhs, rhs]));
    }
    if assigns.len() == 1 {
        assigns[0]
    } else {
        lo.add(NodeKind::Block, Payload::None, span, &assigns)
    }
}

fn lower_static_projection_pattern(
    lo: &mut Lowering,
    pattern: TsNode,
    base: NodeId,
    span: Span,
) -> Option<Vec<NodeId>> {
    let projections = object_pattern_projections(lo, pattern)?;
    let mut assigns = Vec::new();
    for (child, field, local) in projections {
        let lhs = lo.var(&local, lo.span(child));
        let key = lo.sym(&field);
        let rhs = lo.add(NodeKind::Field, Payload::Name(key), lo.span(child), &[base]);
        assigns.push(lo.add(NodeKind::Assign, Payload::None, span, &[lhs, rhs]));
    }
    Some(assigns)
}

pub(super) fn object_pattern_projections<'a>(
    lo: &Lowering<'a>,
    pattern: TsNode<'a>,
) -> Option<Vec<(TsNode<'a>, String, String)>> {
    if pattern.kind() != "object_pattern" {
        return None;
    }
    let projections: Option<Vec<_>> = Lowering::named_children(pattern)
        .into_iter()
        .map(|child| {
            object_pattern_projection(lo, child).map(|(field, local)| (child, field, local))
        })
        .collect();
    let projections = projections?;
    (!projections.is_empty()).then_some(projections)
}

fn object_pattern_projection(lo: &Lowering, node: TsNode) -> Option<(String, String)> {
    match node.kind() {
        "shorthand_property_identifier_pattern" => {
            Some((lo.text(node).to_string(), lo.scoped_name(node).into_owned()))
        }
        "pair_pattern" => {
            let kids = Lowering::named_children(node);
            let key = kids.first().and_then(|&k| static_property_key(lo, k))?;
            let local = kids
                .iter()
                .skip(1)
                .find_map(|&k| binding_pattern_name(lo, k))?;
            Some((key, local))
        }
        _ => None,
    }
}

fn binding_pattern_name(lo: &Lowering, node: TsNode) -> Option<String> {
    match node.kind() {
        "identifier" | "shorthand_property_identifier_pattern" | "property_identifier" => {
            Some(lo.scoped_name(node).into_owned())
        }
        _ => None,
    }
}

fn static_property_key(lo: &Lowering, node: TsNode) -> Option<String> {
    match node.kind() {
        "property_identifier" | "shorthand_property_identifier_pattern" | "identifier" => {
            Some(lo.text(node).to_string())
        }
        "string" => static_string_key(lo, node),
        _ => None,
    }
}

pub(super) fn is_const_lexical_declaration(node: TsNode) -> bool {
    node.kind() == "lexical_declaration"
        && (0..node.child_count())
            .any(|index| child_at(node, index).is_some_and(|child| child.kind() == "const"))
}

fn is_func_value(kind: &str) -> bool {
    matches!(
        kind,
        "arrow_function"
            | "function_expression"
            | "function"
            | "generator_function"
            | "generator_function_declaration"
    )
}

/// Lower a function-valued expression as a named `Func` unit (params + body),
/// registering it for detection. Mirrors `lower_func`/`lower_arrow` but takes the
/// binding name explicitly (arrow/function expressions have no own name).
pub(super) fn lower_func_value(
    lo: &mut Lowering,
    node: TsNode,
    name: Option<nose_il::Symbol>,
) -> NodeId {
    let span = lo.span(node);
    let kids = with_outer_names(lo, node, |lo| lower_params_and_body(lo, node));
    let func = lo.add(NodeKind::Func, Payload::None, span, &kids);
    lo.push_unit(func, UnitKind::Function, name);
    func
}

pub(super) fn lower_arrow(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    // Inside a function, a closure shares the names of that function.
    let kids = match lo.global_decls.is_empty() {
        true => with_outer_names(lo, node, |lo| lower_params_and_body(lo, node)),
        false => lower_params_and_body(lo, node),
    };
    lo.add(NodeKind::Lambda, Payload::None, span, &kids)
}

fn lower_params_and_body(lo: &mut Lowering, function: TsNode) -> Vec<NodeId> {
    let mut kids = Vec::new();
    if let Some(params) = function
        .child_by_field_name("parameters")
        .or_else(|| function.child_by_field_name("parameter"))
    {
        lower_params(lo, params, &mut kids);
    }
    kids.push(match function.child_by_field_name("body") {
        // The grammar reads `(x) => { a: 1 }` as an object, but it is a body with a label.
        Some(body) if function.kind() == "arrow_function" && body.kind() == "object" => {
            let parts = Lowering::named_children(body);
            let parts: Vec<_> = parts.into_iter().map(|it| lower_expr(lo, it)).collect();
            let span = lo.span(body);
            let labels = lo.raw("labeled_statement", span, &parts);
            lo.add(NodeKind::Block, Payload::None, span, &[labels])
        }
        Some(body) => lower_modified_func_body(lo, function, body),
        None => lo.empty_block(lo.span(function)),
    });
    kids
}
