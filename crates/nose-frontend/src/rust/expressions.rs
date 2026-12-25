use super::*;
use crate::lower::last_named_non_comment;
use crate::tree_sitter_ext::child_at;

/// `x as u8` converts the value: it truncates, wraps, rounds or sign-extends.
fn lower_cast(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let value = node
        .child_by_field_name("value")
        .map(|c| lower_expr(lo, c))
        .unwrap_or_else(|| lo.empty_block(span));
    let ty = node
        .child_by_field_name("type")
        .map(|ty| lo.type_spelling(ty))
        .unwrap_or_default();
    lo.tagged_operand(&format!("rust_cast {ty}"), span, value)
}

pub(super) fn lower_expr(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    if let Some(lowered) = lower_expr_atom(lo, node, span) {
        return lowered;
    }
    match node.kind() {
        "binary_expression" => lower_binary(lo, node),
        "unary_expression" => lower_unary(lo, node),
        "assignment_expression" => {
            let assign = crate::lower::assignment(lo, node, lower_store_target, lower_expr);
            crate::lower::mark_outer_store(lo, assign)
        }
        "compound_assignment_expr" => lower_compound_assign(lo, node),
        "try_expression" => {
            let value = first_named_non_comment(node)
                .map(|c| lower_expr(lo, c))
                .unwrap_or_else(|| lo.empty_block(span));
            lo.protocol_boundary(span, SourceProtocolKind::TryPropagation, "try", &[value])
        }
        "await_expression" => {
            let value = first_named_non_comment(node)
                .map(|c| lower_expr(lo, c))
                .unwrap_or_else(|| lo.empty_block(span));
            lo.await_boundary(span, value)
        }
        // Wrappers that peel to their single child: `(x)`, turbofish `foo::<T>` /
        // `Vec::<T>::new` (drop the turbofish), and `unsafe { … }` (just its block).
        "parenthesized_expression" | "generic_function" | "unsafe_block" => {
            first_named_non_comment(node)
                .map(|c| lower_expr(lo, c))
                .unwrap_or_else(|| lo.empty_block(span))
        }
        // `&pat` / `&mut pat` → the inner pattern (skip the mutable_specifier)
        "reference_pattern" => last_named_non_comment(node)
            .map(|c| lower_expr(lo, c))
            .unwrap_or_else(|| lo.empty_block(span)),
        // `&x` / `&mut x` → the referenced value (skip the mutable_specifier)
        "reference_expression" => {
            let place = node
                .child_by_field_name("value")
                .map(|c| lower_expr(lo, c))
                .unwrap_or_else(|| lo.empty_block(span));
            if crate::lower::node_has_child_kind(node, "mutable_specifier") {
                lo.reference(node, place)
            } else {
                place
            }
        }
        "type_cast_expression" => lower_cast(lo, node),
        // `a..b` / `a..=b` / `a..` → a sequence of its endpoints
        "range_expression" => lower_range_expr(lo, node),
        "call_expression" => lower_call(lo, node),
        "macro_invocation" => lower_macro(lo, node),
        "method_call_expression" => lower_method_call(lo, node),
        "field_expression" => lower_field(lo, node),
        "index_expression" => lower_index(lo, node),
        "closure_expression" => lower_closure(lo, node),
        "if_expression" => lower_if(lo, node),
        "match_expression" => lower_match(lo, node),
        "for_expression" => lower_for(lo, node),
        "while_expression" => lower_while(lo, node),
        "loop_expression" => lower_loop(lo, node),
        "return_expression" => {
            let mut kids = Vec::new();
            if let Some(v) = first_named_non_comment(node) {
                kids.push(lower_expr(lo, v));
            }
            lo.add(NodeKind::Return, Payload::None, span, &kids)
        }
        "break_expression" | "continue_expression" => lower_loop_exit(lo, node),
        // Patterns share the tag of the expression form they destructure so
        // `(a, b)` and `[a, b]` shapes converge across binding/value position.
        "tuple_pattern" => lower_seq_tagged(lo, node, "tuple_expression"),
        "slice_pattern" => lower_slice_pattern(lo, node),
        "tuple_struct_pattern"
        | "struct_pattern"
        | "field_pattern"
        | "remaining_field_pattern"
        | "captured_pattern"
        | "or_pattern"
        | "wildcard_pattern"
        | "shorthand_field_identifier_pattern" => lower_pattern_surface(lo, node),
        "array_expression" if node.child_by_field_name("length").is_some() => {
            let parts = lower_seq_tagged(lo, node, "tuple_expression");
            lo.tagged_operand("rust_repeat", span, parts) // `[x; n]`, not `[x, n]`
        }
        "array_expression" | "tuple_expression" => lower_seq_tagged(lo, node, node.kind()),
        "struct_expression" => lower_struct_expr(lo, node),
        "async_block" => {
            let body = first_named_non_comment(node)
                .map(|c| lower_expr(lo, c))
                .unwrap_or_else(|| lo.empty_block(span));
            lo.protocol_boundary(span, SourceProtocolKind::AsyncBlock, "async_block", &[body])
        }
        // Type-level nodes carry no runtime behavior — erase (don't Raw). These reach
        // expression position via turbofish, casts, and closure/fn param subtrees.
        k if is_type_level(k) => lo.empty_block(span),
        "macro_definition" => lower_macro_definition_shadow(lo, node),
        "line_comment" | "block_comment" | "attribute_item" | "mutable_specifier" => {
            lo.empty_block(span)
        }
        _ => {
            let kids: Vec<NodeId> = Lowering::named_children(node)
                .into_iter()
                .map(|c| lower_expr(lo, c))
                .collect();
            lo.raw(node.kind(), span, &kids)
        }
    }
}

fn lower_expr_atom(lo: &mut Lowering, node: TsNode, span: Span) -> Option<NodeId> {
    let lowered = match node.kind() {
        "identifier" => crate::lower::read_name(lo, &lo.scoped_name(node), span),
        "type_identifier"
        | "field_identifier"
        | "scoped_identifier"
        | "crate"
        | "super"
        | "shorthand_field_identifier" => lo.var(lo.text(node), span),
        "self" => lo.var("self", span),
        "integer_literal" => {
            let t = lo.text(node);
            lo.int_lit(strip_rust_decimal_int_suffix(t), span)
        }
        "float_literal" => lo.float_lit(lo.text(node), span),
        "negative_literal" => lower_negative_literal(lo, node),
        "string_literal" | "raw_string_literal" => {
            let t = lo.text(node);
            lo.str_lit(t, span)
        }
        "char_literal" => lo.char_lit(lo.text(node), span),
        "boolean_literal" => {
            let b = lo.text(node) == "true";
            lo.add(NodeKind::Lit, Payload::LitBool(b), span, &[])
        }
        "unit_expression" => lo.add(NodeKind::Lit, Payload::Lit(LitClass::Null), span, &[]),
        "block" => lower_block(lo, node),
        "let_condition" | "let_chain" => lower_detached_cond(lo, node),
        _ => return None,
    };
    Some(lowered)
}

pub(super) fn is_type_level(k: &str) -> bool {
    matches!(
        k,
        "type_arguments"
            | "type_parameters"
            | "reference_type"
            | "primitive_type"
            | "generic_type"
            | "scoped_type_identifier"
            | "array_type"
            | "tuple_type"
            | "pointer_type"
            | "dynamic_type"
            | "lifetime"
            | "parameters"
            | "parameter"
            | "self_parameter"
            | "function_signature_item"
            | "where_clause"
            | "type_arguments_list"
            | "trait_bounds"
            | "type_binding"
            | "constrained_type_parameter"
    )
}
pub(super) fn lower_range_expr(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    // Preserve start/end POSITIONS and inclusivity: `1..`, `..1`, `1..2`,
    // `1..=2` are all different. tree-sitter omits empty bounds and the
    // `..`/`..=` operator is anonymous, so collecting named children collapsed
    // `1..` and `..1` to `Seq(1)`. Split on the operator; emit a `None`
    // placeholder for each empty slot and a trailing `0`/`1` inclusivity flag.
    let (start, end, inclusive) = lower_range_bounds(lo, node);
    let none = |lo: &mut Lowering| lo.add(NodeKind::Lit, Payload::Lit(LitClass::Null), span, &[]);
    let s = start.unwrap_or_else(|| none(lo));
    let e = end.unwrap_or_else(|| none(lo));
    let flag = lo.int_lit(if inclusive { "1" } else { "0" }, span);
    let range = if inclusive {
        SourceRangeKind::RustInclusiveRangeExpression
    } else {
        SourceRangeKind::RustHalfOpenRangeExpression
    };
    lo.record_source_fact(span, SourceFactKind::Range(range));
    lo.add(NodeKind::Seq, Payload::None, span, &[s, e, flag])
}
pub(super) fn lower_seq_tagged(lo: &mut Lowering, node: TsNode, tag_str: &str) -> NodeId {
    let span = lo.span(node);
    let kids: Vec<NodeId> = Lowering::named_children(node)
        .into_iter()
        .map(|c| lower_expr(lo, c))
        .collect();
    let tag = lo.sym(tag_str);
    lo.add(NodeKind::Seq, Payload::Name(tag), span, &kids)
}
/// `break`, `continue`, `break value` and their labeled forms. The IL has no jump to an outer
/// loop, so a label stays closed. The value of a `loop` is an effect before the exit.
fn lower_loop_exit(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let (kind, keyword) = match node.kind() {
        "break_expression" => (NodeKind::Break, "break"),
        _ => (NodeKind::Continue, "continue"),
    };
    let children = Lowering::named_children(node);
    let value = children
        .iter()
        .find(|child| child.kind() != "label")
        .map(|value| lower_expr(lo, *value));
    if let Some(label) = children.iter().find(|child| child.kind() == "label") {
        let tag = format!("rust_labeled_{keyword} {}", lo.text(*label));
        return lo.raw(&tag, span, value.as_slice());
    }
    let exit = lo.add(kind, Payload::None, span, &[]);
    let Some(value) = value else {
        return exit;
    };
    let value = lo.tagged_operand("rust_break_value", span, value);
    let value = lo.add(NodeKind::ExprStmt, Payload::None, span, &[value]);
    lo.add(NodeKind::Block, Payload::None, span, &[value, exit])
}
pub(super) fn lower_binary(lo: &mut Lowering, node: TsNode) -> NodeId {
    crate::lower::binary(lo, node, rust_bin_op, lower_expr)
}
pub(super) fn lower_unary(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let operand = first_named_non_comment(node)
        .map(|c| lower_expr(lo, c))
        .unwrap_or_else(|| lo.empty_block(span));
    // tree-sitter-rust unary_expression: the operator is an anonymous child
    // (`-`, `!`, or `*`). A dereference `*x` is reference-level — other languages
    // don't have it — so peel it to its operand, like `&x` (reference_expression),
    // so `*x > 0` converges with a plain `x > 0`.
    let txt = lo.text(node);
    if txt.starts_with('*') {
        return operand;
    }
    let op = if txt.starts_with('!') {
        Op::Not
    } else {
        Op::Neg
    };
    lo.add(NodeKind::UnOp, Payload::Op(op), span, &[operand])
}
/// See [`crate::lower::deref_store_target`]: `*x = v` must keep the store place.
pub(super) fn lower_store_target(lo: &mut Lowering, node: TsNode) -> NodeId {
    crate::lower::deref_store_target(
        lo,
        node,
        |lo, n| {
            (n.kind() == "unary_expression" && lo.text(n).starts_with('*'))
                .then(|| last_named_non_comment(n))
                .flatten()
        },
        lower_expr,
    )
}
pub(super) fn lower_compound_assign(lo: &mut Lowering, node: TsNode) -> NodeId {
    let assign =
        crate::lower::compound_assignment(lo, node, rust_bin_op, lower_store_target, lower_expr);
    crate::lower::mark_outer_store(lo, assign)
}
fn is_field_in_parentheses(function: TsNode) -> bool {
    function.kind() == "parenthesized_expression"
        && first_named_non_comment(function).is_some_and(|it| it.kind() == "field_expression")
}
pub(super) fn lower_call(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let mut kids = Vec::new();
    match node.child_by_field_name("function") {
        // `(a.k)(x)` calls the function in the field `k`, `a.k(x)` the method `k`.
        Some(f) if is_field_in_parentheses(f) => {
            let field = lower_expr(lo, f);
            kids.push(lo.tagged_operand("rust_function_in_field", span, field));
        }
        Some(f) => kids.push(lower_expr(lo, f)),
        None => kids.push(lo.empty_block(span)),
    }
    kids.extend(crate::lower::call_arguments(lo, node, lower_expr));
    let call = lo.add(NodeKind::Call, Payload::None, span, &kids);
    match explicit_method_types(lo, node) {
        Some(types) => lo.tagged_operand(&format!("rust_types {types}"), span, call),
        None => call,
    }
}
/// The types in `text.parse::<i8>()`, which select what the method does. `sum`, `product` and
/// `collect::<Vec<_>>` give what the loop they stand for gives, whatever the element type is.
fn explicit_method_types(lo: &Lowering, call: TsNode) -> Option<String> {
    let function = call.child_by_field_name("function")?;
    let types = lo.type_spelling(function.child_by_field_name("type_arguments")?);
    let callee = function.child_by_field_name("function")?;
    let usual = match lo.text(callee.child_by_field_name("field")?) {
        "sum" | "product" => true,
        "collect" => types.trim_start_matches(['<', ' ']).starts_with("Vec"),
        _ => false,
    };
    (!usual).then_some(types)
}
/// `recv.method(args)` → `Call(Field(method, recv), args...)`, matching how the
/// JS/Python frontends model method calls (so `.map`/`.filter` etc. canonicalize).
pub(super) fn lower_method_call(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let recv = node
        .child_by_field_name("receiver")
        .map(|r| lower_expr(lo, r))
        .unwrap_or_else(|| lo.empty_block(span));
    let method = node
        .child_by_field_name("method")
        .map(|m| lo.sym(lo.text(m)));
    let callee = lo.add(
        NodeKind::Field,
        method.map(Payload::Name).unwrap_or(Payload::None),
        span,
        &[recv],
    );
    let mut kids = vec![callee];
    kids.extend(crate::lower::call_arguments(lo, node, lower_expr));
    lo.add(NodeKind::Call, Payload::None, span, &kids)
}
pub(super) fn lower_field(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let base = node
        .child_by_field_name("value")
        .map(|v| lower_expr(lo, v))
        .unwrap_or_else(|| lo.empty_block(span));
    let field = node
        .child_by_field_name("field")
        .map(|f| lo.sym(lo.text(f)));
    let field_id = lo.add(
        NodeKind::Field,
        field.map(Payload::Name).unwrap_or(Payload::None),
        span,
        &[base],
    );
    record_rust_self_field_runtime_domain(lo, node, field_id);
    field_id
}
fn record_rust_self_field_runtime_domain(lo: &mut Lowering, node: TsNode, field_id: NodeId) {
    if !item_index::mentions_tokio(lo)
        || lo.b.kind(field_id) != NodeKind::Field
        || !rust_field_expression_base_is_self(node)
    {
        return;
    }
    if !rust_enclosing_function_has_self_parameter(lo, node) {
        return;
    }
    let Some(field_name) = node
        .child_by_field_name("field")
        .map(|field| lo.text(field))
    else {
        return;
    };
    let Some(impl_item) = lo.enclosing(node, "impl_item") else {
        return;
    };
    let Some(impl_type) = rust_enclosing_impl_type_name(lo, impl_item) else {
        return;
    };
    let Some(type_node) = impl_item
        .parent()
        .and_then(|scope| item_index::struct_field_type(lo, scope, &impl_type, field_name))
    else {
        return;
    };
    let Some((domain, dependencies)) =
        rust_tokio_runtime_nominal_type_domain(lo, type_node, lo.text(type_node))
    else {
        return;
    };
    lo.record_node_domain_with_dependencies(
        lo.b.node(field_id).span,
        NodeKind::Field,
        domain,
        dependencies,
    );
}
fn rust_field_expression_base_is_self(node: TsNode) -> bool {
    node.child_by_field_name("value")
        .is_some_and(|base| base.kind() == "self")
}
fn rust_enclosing_function_has_self_parameter(lo: &Lowering, node: TsNode) -> bool {
    let function = lo.enclosing(node, "function_item");
    let parameters = function.and_then(|it| it.child_by_field_name("parameters"));
    parameters.is_some_and(rust_params_include_self)
}
fn rust_params_include_self(params: TsNode) -> bool {
    Lowering::named_children(params)
        .into_iter()
        .any(|child| child.kind() == "self_parameter")
}
fn rust_enclosing_impl_type_name(lo: &Lowering, impl_item: TsNode) -> Option<String> {
    let type_node = impl_item.child_by_field_name("type")?;
    let head = rust_type_head_preserving_case(lo.text(type_node))?;
    (!head.contains("::")).then_some(head)
}
pub(super) fn lower_index(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let kids: Vec<NodeId> = Lowering::named_children(node)
        .into_iter()
        .map(|c| lower_expr(lo, c))
        .collect();
    lo.add(NodeKind::Index, Payload::None, span, &kids)
}
pub(super) fn lower_closure(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let is_async = rust_closure_has_async_modifier(node);
    let mut kids = Vec::new();
    if let Some(params) = node.child_by_field_name("parameters") {
        lower_params(lo, params, &mut kids, None);
    }
    let body = node
        .child_by_field_name("body")
        .map(|b| lower_expr(lo, b))
        .unwrap_or_else(|| lo.empty_block(span));
    kids.push(body);
    let lambda = lo.add(NodeKind::Lambda, Payload::None, span, &kids);
    if is_async {
        lo.protocol_boundary(
            span,
            SourceProtocolKind::AsyncFunction,
            "async_function",
            &[lambda],
        )
    } else {
        lambda
    }
}
fn rust_closure_has_async_modifier(node: TsNode) -> bool {
    (0..node.child_count())
        .any(|index| child_at(node, index).is_some_and(|child| child.kind() == "async"))
}
pub(super) fn lower_negative_literal(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let Some(child) = first_named_non_comment(node) else {
        return lo.raw(node.kind(), span, &[]);
    };
    match child.kind() {
        "integer_literal" => {
            let text = lo.text(child);
            let magnitude = strip_rust_decimal_int_suffix(text);
            let signed = format!("-{magnitude}");
            lo.int_lit(&signed, span)
        }
        "float_literal" => {
            let signed = format!("-{}", lo.text(child));
            lo.float_lit(&signed, span)
        }
        _ => lo.raw(node.kind(), span, &[]),
    }
}
pub(super) fn strip_rust_decimal_int_suffix(text: &str) -> &str {
    let trimmed = text.trim();
    if matches!(
        trimmed.get(..2),
        Some("0x" | "0X" | "0b" | "0B" | "0o" | "0O")
    ) {
        return trimmed;
    }
    let end = trimmed
        .char_indices()
        .find(|&(_, ch)| ch.is_ascii_alphabetic())
        .map(|(idx, _)| idx)
        .unwrap_or(trimmed.len());
    trimmed[..end].trim_end_matches('_')
}
/// `Foo { a: x, ..base }` → its values after a literal `Foo{a,..}`, which keeps the type and the
/// field that each value initializes.
pub(super) fn lower_struct_expr(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let mut shape = node
        .child_by_field_name("name")
        .map(|name| lo.type_spelling(name))
        .unwrap_or_default();
    shape.push('{');
    let mut values = Vec::new();
    let fields = node
        .child_by_field_name("body")
        .map(Lowering::named_children)
        .unwrap_or_default();
    for field in fields {
        let value = match field.child_by_field_name("value") {
            Some(value) => Some(value),
            None => last_named_non_comment(field), // `Foo { a }` or `..base`
        };
        match field.child_by_field_name("field") {
            Some(name) => shape.push_str(lo.text(name)),
            None if field.kind() == "base_field_initializer" => shape.push_str(".."),
            None => shape.push_str(value.map(|name| lo.text(name)).unwrap_or_default()),
        }
        shape.push(',');
        values.extend(value.map(|value| lower_expr(lo, value)));
    }
    shape.push('}');
    let mut kids = vec![lo.str_content(&shape, span)];
    kids.extend(values);
    lo.add(
        NodeKind::Seq,
        Payload::Name(lo.sym("rust_struct_expression")),
        span,
        &kids,
    )
}
pub(super) fn rust_bin_op(text: &str) -> Option<Op> {
    // Rust's binary operators are exactly the shared C-family set.
    crate::lower::common_bin_op(text)
}
