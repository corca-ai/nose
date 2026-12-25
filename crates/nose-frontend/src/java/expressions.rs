use super::*;

pub(super) fn lower_expr(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    match node.kind() {
        "identifier" => lower_name(lo, node),
        "type_identifier" | "scoped_identifier" => lo.var(lo.text(node), span),
        "this" => lo.var("this", span),
        "decimal_integer_literal"
        | "hex_integer_literal"
        | "octal_integer_literal"
        | "binary_integer_literal" => lower_integer_literal(lo, node),
        "decimal_floating_point_literal" | "hex_floating_point_literal" => {
            let text = lo.text(node);
            match text.strip_suffix(['f', 'F']) {
                Some(digits) => lo.single_float_lit(digits, span, java_is_converted(node)),
                None => lo.float_lit(text.trim_end_matches(['d', 'D']), span),
            }
        }
        "string_literal" | "text_block" => {
            let t = lo.text(node);
            lo.str_lit(t, span)
        }
        "character_literal" => lo.char_lit(lo.text(node), span),
        "true" => lo.add(NodeKind::Lit, Payload::LitBool(true), span, &[]),
        "false" => lo.add(NodeKind::Lit, Payload::LitBool(false), span, &[]),
        "null_literal" => lo.add(NodeKind::Lit, Payload::Lit(LitClass::Null), span, &[]),
        "binary_expression" => lower_binary(lo, node),
        "unary_expression" => lower_unary(lo, node),
        "assignment_expression" => lower_assignment(lo, node),
        "update_expression" => {
            let update = lower_update(lo, node);
            crate::lower::update_result(lo, node, update)
        }
        "method_invocation" => lower_call(lo, node),
        "switch_expression" => lower_switch_expr(lo, node),
        "object_creation_expression" => lower_object_creation(lo, node),
        "field_access" => {
            let base = node
                .child_by_field_name("object")
                .map(|o| lower_expr(lo, o))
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
            record_java_this_field_receiver_domain(lo, node, field_id);
            field_id
        }
        "array_access" => {
            let kids: Vec<NodeId> = Lowering::named_children(node)
                .into_iter()
                .map(|c| lower_expr(lo, c))
                .collect();
            lo.add(NodeKind::Index, Payload::None, span, &kids)
        }
        "lambda_expression" => lower_lambda(lo, node),
        _ => lower_expr_rest(lo, node),
    }
}

fn lower_object_creation(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let mut kids = crate::lower::call_arguments(lo, node, lower_expr);
    let body = Lowering::named_children(node)
        .into_iter()
        .find(|child| child.kind() == "class_body");
    // Locally-bound anonymous objects are reusable behavior objects (visitors/recorders).
    // Expanding inline callback arguments would instead dominate their enclosing call shape.
    if let Some(body) = body.filter(|&body| {
        anonymous_object_is_locally_bound(node) && anonymous_body_is_substantive(body)
    }) {
        kids.push(lower_anonymous_body_declarations(lo, body));
    }
    if body.is_none() {
        if let Some(list) = lower_empty_java_collection_constructor(lo, node, &kids, span) {
            return list;
        }
        if let Some(future) = lower_java_completable_future_constructor(lo, node, &kids, span) {
            return future;
        }
    }
    let Some(ty) = node.child_by_field_name("type") else {
        lo.record_source_fact(span, SourceFactKind::Call(SourceCallKind::Construct));
        return lo.add(NodeKind::Call, Payload::None, span, &kids);
    };
    let class = java_erased_type_name(lo.text(ty));
    let callee = if body.is_some() {
        // The object has a class of its own. Its body is not all in the tree, so nothing may
        // prove which class this is.
        format!("{class}\\anonymous")
    } else {
        java_constructor_callee(lo, node, Constructed::New(&class))
    };
    lower_java_construct_call(lo, &callee, lo.span(ty), &kids, span)
}

fn lower_constructor_delegation(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let constructor = node.child_by_field_name("constructor");
    let constructed = match constructor.map(|c| c.kind()) {
        Some("this") => Constructed::This,
        _ => Constructed::Super,
    };
    let callee = java_constructor_callee(lo, node, constructed);
    let mut kids = vec![lo.var(&callee, constructor.map_or(span, |c| lo.span(c)))];
    // `outer.super(...)` passes the enclosing instance.
    if let Some(outer) = node.child_by_field_name("object") {
        kids.push(lower_expr(lo, outer));
    }
    kids.extend(crate::lower::call_arguments(lo, node, lower_expr));
    lo.add(NodeKind::Call, Payload::None, span, &kids)
}

fn anonymous_object_is_locally_bound(node: TsNode) -> bool {
    node.parent().is_some_and(|parent| {
        matches!(
            parent.kind(),
            "variable_declarator" | "assignment_expression"
        )
    })
}

/// Keep multi-step behavior objects visible to connected-witness matching while leaving
/// small defensive overrides (for example throw-only equality guards) constructor-shaped.
/// Four executable statements is enough to admit visitor/recorder implementations without
/// perturbing existing method similarities for incidental anonymous classes.
fn anonymous_body_is_substantive(body: TsNode) -> bool {
    const MIN_EXECUTABLE_STATEMENTS: usize = 4;

    let mut executable_statements = 0;
    let mut stack = vec![body];
    while let Some(node) = stack.pop() {
        if matches!(
            node.kind(),
            "expression_statement"
                | "local_variable_declaration"
                | "return_statement"
                | "throw_statement"
        ) {
            executable_statements += 1;
            if executable_statements >= MIN_EXECUTABLE_STATEMENTS {
                return true;
            }
        }
        stack.extend(Lowering::named_children(node));
    }
    false
}
/// Tail of [`lower_expr`]'s dispatch: grouping/cast wrappers, aggregate
/// initializers, constructor delegation, label/constant kinds, and type-level
/// nodes that reach expression position.
pub(super) fn lower_expr_rest(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    match node.kind() {
        "cast_expression" => lower_cast(lo, node),
        "parenthesized_expression" => last_named_non_comment(node)
            .map(|c| lower_expr(lo, c))
            .unwrap_or_else(|| lo.empty_block(span)),
        "ternary_expression" => crate::lower::conditional_expression(lo, node, lower_expr),
        "array_initializer" | "array_creation_expression" | "argument_list" => {
            let kids: Vec<NodeId> = Lowering::named_children(node)
                .into_iter()
                .map(|c| lower_expr(lo, c))
                .collect();
            lo.add(NodeKind::Seq, Payload::None, span, &kids)
        }
        // `Foo.class` → a field access named `class` over the (erased) type.
        "class_literal" => {
            let base = first_named_non_comment(node)
                .map(|c| lower_expr(lo, c))
                .unwrap_or_else(|| lo.empty_block(span));
            let f = lo.sym("class");
            lo.add(NodeKind::Field, Payload::Name(f), span, &[base])
        }
        "super" => lo.var("super", span),
        "instanceof_expression" => lower_instanceof(lo, node),
        // `this(...)` / `super(...)` constructor delegation.
        "explicit_constructor_invocation" => lower_constructor_delegation(lo, node),
        "method_reference" => lo.var(lo.text(node), span),
        // `case V:` label in an expression-position group → the matched value.
        "switch_label" => first_named_non_comment(node)
            .map(|c| lower_expr(lo, c))
            .unwrap_or_else(|| lo.empty_block(span)),
        // `new int[n]` size carries behavior — keep the inner expression.
        "dimensions_expr" => first_named_non_comment(node)
            .map(|c| lower_expr(lo, c))
            .unwrap_or_else(|| lo.empty_block(span)),
        "enum_constant" => lower_enum_constant(lo, node),
        "module_body" => lower_module_body(lo, node),
        "requires_module_directive"
        | "exports_module_directive"
        | "opens_module_directive"
        | "uses_module_directive"
        | "provides_module_directive" => lower_module_directive(lo, node),
        // Statement nodes reaching expression position (switch-rule bodies, etc.).
        "block" => lower_block(lo, node),
        "expression_statement" => first_named_non_comment(node)
            .map(|c| lower_expr(lo, c))
            .unwrap_or_else(|| lo.empty_block(span)),
        // Type-level nodes carry no behavior — erase rather than Raw.
        "integral_type"
        | "floating_point_type"
        | "boolean_type"
        | "void_type"
        | "generic_type"
        | "array_type"
        | "scoped_type_identifier"
        | "dimensions"
        | "type_arguments"
        | "wildcard"
        | "type_parameters"
        | "type_parameter"
        | "type_bound"
        | "annotation"
        | "marker_annotation"
        | "annotation_argument_list"
        | "annotation_type_element_declaration"
        | "annotation_type_body"
        | "super_interfaces"
        | "extends_interfaces"
        | "type_list"
        | "throws"
        | "modifiers"
        | "requires_modifier" => lo.empty_block(span),
        kind => {
            let lower_children = |lo: &mut Lowering| -> Vec<NodeId> {
                Lowering::named_children(node)
                    .into_iter()
                    .map(|c| lower_expr(lo, c))
                    .collect()
            };
            // A type declaration only gets here under a parser `ERROR`.
            let kids = match java_is_nested_type_decl(kind) {
                true => with_type_fields(lo, node, lower_children),
                false => lower_children(lo),
            };
            lo.raw(kind, span, &kids)
        }
    }
}
/// `(T) x` → `x` under a tag that names `T`: a cast can truncate, round or throw.
fn lower_cast(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let Some(operand) = node
        .child_by_field_name("value")
        .or_else(|| last_named_non_comment(node))
    else {
        return lo.empty_block(span);
    };
    let value = lower_expr(lo, operand);
    let mut cursor = node.walk();
    let types: Vec<String> = node
        .children_by_field_name("type", &mut cursor)
        .filter(|ty| ty.is_named())
        .map(|ty| lo.type_spelling(ty))
        .collect();
    if is_stream_count(lo, operand)
        && matches!(types.as_slice(), [ty] if ty == "int" || ty == "long")
    {
        return value; // `(int) xs.stream().filter(p).count()` is a counting loop.
    }
    lo.tagged_operand(&format!("java_cast {}", types.join(" & ")), span, value)
}
fn is_stream_count(lo: &Lowering, node: TsNode) -> bool {
    let zero_args = node
        .child_by_field_name("arguments")
        .is_some_and(|args| Lowering::named_children(args).is_empty());
    zero_args
        && node
            .child_by_field_name("name")
            .is_some_and(|name| lo.text(name) == "count")
        && node
            .child_by_field_name("object")
            .is_some_and(|object| object.kind() == "method_invocation")
}
/// `x instanceof T` → `x` under a tag that names `T`. A pattern's binding stays free in the IL.
fn lower_instanceof(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let value = node
        .child_by_field_name("left")
        .map(|c| lower_expr(lo, c))
        .unwrap_or_else(|| lo.empty_block(span));
    if node.child_by_field_name("pattern").is_some() {
        return lo.raw("record_pattern", span, &[value]);
    }
    let ty = node
        .child_by_field_name("right")
        .map(|ty| lo.type_spelling(ty))
        .unwrap_or_default();
    lo.tagged_operand(&format!("java_instanceof {ty}"), span, value)
}
pub(super) fn lower_enum_constant(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let mut kids = Vec::new();
    if let Some(name) = node.child_by_field_name("name") {
        kids.push(lo.str_content(lo.text(name), lo.span(name)));
    }
    kids.extend(crate::lower::call_arguments(lo, node, lower_expr));
    if let Some(body) = node.child_by_field_name("body") {
        kids.push(lower_body_declarations(lo, body));
    }
    lo.add(
        NodeKind::Seq,
        Payload::Name(lo.sym("java_enum_constant")),
        span,
        &kids,
    )
}
pub(super) fn lower_unary(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let operand = node
        .child_by_field_name("operand")
        .map(|o| lower_expr(lo, o))
        .unwrap_or_else(|| lo.empty_block(span));
    // Map by the operator token, not the leading byte: `+`→Pos, `-`→Neg,
    // `~`→BitNot, `!`→Not. Reading only the first byte collapsed `+x` and `~x`
    // onto `Neg` (same class of bug as the C/Ruby frontends).
    let op = match node.child_by_field_name("operator").map(|o| lo.text(o)) {
        Some("+") => Op::Pos,
        Some("~") => Op::BitNot,
        Some("!") => Op::Not,
        _ => Op::Neg,
    };
    lo.add(NodeKind::UnOp, Payload::Op(op), span, &[operand])
}
fn lower_integer_literal(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let text = lo.text(node);
    match text.strip_suffix(['L', 'l']) {
        // Hex and binary literals have no exact value in the IL.
        Some(digits) if !is_hex_or_binary(digits) && !java_is_converted(node) => {
            lo.typed_int_lit(digits, "l", span)
        }
        Some(digits) => lo.int_lit(digits, span),
        None => lo.int_lit(text, span),
    }
}
/// Whether the value of a number literal gets its type from the code around it. An argument does
/// not: `list.remove(1L)` and `list.remove(1)` call different methods.
fn java_is_converted(literal: TsNode) -> bool {
    let Some(number) = NumberUse::of(literal) else {
        return false;
    };
    let is_primitive = |declaration: TsNode| {
        let ty = declaration.child_by_field_name("type");
        ty.is_some_and(|ty| matches!(ty.kind(), "integral_type" | "floating_point_type"))
    };
    match number.user.kind() {
        "binary_expression" => match number.operator() {
            "<<" | ">>" | ">>>" => number.is_field("right"),
            operator => is_comparison(operator),
        },
        // `n += 1L` casts the sum to the type of `n`.
        "assignment_expression" => number.operator() != "=",
        "variable_declarator" => number.user.parent().is_some_and(is_primitive),
        "return_statement" => {
            let around = std::iter::successors(number.user.parent(), TsNode::parent);
            let mut callable =
                around.filter(|it| matches!(it.kind(), "method_declaration" | "lambda_expression"));
            callable.next().is_some_and(is_primitive)
        }
        _ => false,
    }
}
fn lower_assignment(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let left = node.child_by_field_name("left");
    // compound `x += y` → `x = x op y`
    let opt = node
        .child_by_field_name("operator")
        .map(|o| lo.text(o))
        .unwrap_or("=");
    if opt.len() > 1 {
        if let Some(raw) = crate::lower::operand_copy_boundary(lo, node, lower_expr) {
            return raw;
        }
    }
    let l = left
        .map(|x| match opt.len() > 1 {
            true => crate::lower::copied_operand(lo, 2, |lo| lower_expr(lo, x)),
            false => lower_expr(lo, x),
        })
        .unwrap_or_else(|| lo.empty_block(span));
    let r = node
        .child_by_field_name("right")
        .map(|x| lower_expr(lo, x))
        .unwrap_or_else(|| lo.empty_block(span));
    if opt.len() > 1 {
        let l2 = left
            .map(|x| crate::lower::copied_operand(lo, 2, |lo| lower_expr(lo, x)))
            .unwrap_or_else(|| lo.empty_block(span));
        // An unmapped compound operator (e.g. `>>>=`) keeps its own raw
        // shape — dropping the operator would merge it with `x = y`.
        let value = match common_bin_op(opt.trim_end_matches('=')) {
            Some(op) => lo.add(NodeKind::BinOp, Payload::Op(op), span, &[l2, r]),
            None if opt.trim_end_matches('=') == ">>>" => {
                lower_unsigned_shift_right(lo, span, l2, r)
            }
            None => lo.raw(&format!("compound_assignment {opt}"), span, &[l2, r]),
        };
        return lo.add(NodeKind::Assign, Payload::None, span, &[l, value]);
    }
    lo.add(NodeKind::Assign, Payload::None, span, &[l, r])
}
pub(super) fn lower_update(lo: &mut Lowering, node: TsNode) -> NodeId {
    if let Some(raw) = crate::lower::operand_copy_boundary(lo, node, lower_expr) {
        return raw;
    }
    // x++ / ++x → x = x + 1
    let span = lo.span(node);
    let operand = first_named_non_comment(node)
        .map(|o| crate::lower::copied_operand(lo, 2, |lo| lower_expr(lo, o)))
        .unwrap_or_else(|| lo.empty_block(span));
    let operand2 = first_named_non_comment(node)
        .map(|o| crate::lower::copied_operand(lo, 2, |lo| lower_expr(lo, o)))
        .unwrap_or_else(|| lo.empty_block(span));
    let one = lo.int_lit("1", span);
    // Decide by the operator TOKEN among this node's direct children: a substring
    // check on the whole text misreads a nested `--`/`++` in the operand (e.g.
    // `a[i--]++`, whose outer op is `++`).
    let op = if crate::lower::has_direct_token(node, "--") {
        Op::Sub
    } else {
        Op::Add
    };
    let bin = lo.add(NodeKind::BinOp, Payload::Op(op), span, &[operand2, one]);
    lo.add(NodeKind::Assign, Payload::None, span, &[operand, bin])
}
pub(super) fn lower_lambda(lo: &mut Lowering, node: TsNode) -> NodeId {
    // Inside a method, a lambda shares the names of that method.
    if lo.global_decls.is_empty() {
        return with_outer_names(lo, node, |lo| lower_lambda(lo, node));
    }
    let span = lo.span(node);
    let mut kids = Vec::new();
    let body_node = node.child_by_field_name("body");
    if let Some(params) = node.child_by_field_name("parameters") {
        for p in Lowering::named_children(params) {
            let psym = if p.kind() == "identifier" {
                Some(lo.sym(lo.text(p)))
            } else {
                p.child_by_field_name("name").map(|n| lo.sym(lo.text(n)))
            };
            let pspan = lo.span(p);
            kids.push(lo.add(
                NodeKind::Param,
                psym.map(Payload::Name).unwrap_or(Payload::None),
                pspan,
                &[],
            ));
        }
    } else if let Some(p) = node.child_by_field_name("parameter") {
        let psym = if p.kind() == "identifier" {
            Some(lo.sym(lo.text(p)))
        } else {
            p.child_by_field_name("name").map(|n| lo.sym(lo.text(n)))
        };
        kids.push(lo.add(
            NodeKind::Param,
            psym.map(Payload::Name).unwrap_or(Payload::None),
            lo.span(p),
            &[],
        ));
    } else if let Some(p) = first_named_non_comment(node) {
        let body_start = body_node.map(|b| b.start_byte());
        if p.kind() == "identifier" && Some(p.start_byte()) != body_start {
            kids.push(lo.add(
                NodeKind::Param,
                Payload::Name(lo.sym(lo.text(p))),
                lo.span(p),
                &[],
            ));
        }
    }
    if kids.is_empty() {
        if let Some(name) = lambda_single_param_from_text(lo.text(node)) {
            kids.push(lo.add(NodeKind::Param, Payload::Name(lo.sym(name)), span, &[]));
        }
    }
    let body = body_node
        .map(|b| {
            if b.kind() == "block" {
                lower_block(lo, b)
            } else {
                lower_expr(lo, b)
            }
        })
        .unwrap_or_else(|| lo.empty_block(span));
    kids.push(body);
    lo.add(NodeKind::Lambda, Payload::None, span, &kids)
}
pub(super) fn lambda_single_param_from_text(text: &str) -> Option<&str> {
    let (head, _) = text.split_once("->")?;
    let head = head
        .trim()
        .trim_start_matches('(')
        .trim_end_matches(')')
        .trim();
    if head.is_empty() || head.contains(',') {
        return None;
    }
    let name = head.split_whitespace().last()?;
    if is_java_identifier(name) {
        Some(name)
    } else {
        None
    }
}
pub(super) fn is_java_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first == '_' || first == '$' || first.is_ascii_alphabetic())
        && chars.all(|c| c == '_' || c == '$' || c.is_ascii_alphanumeric())
}

pub(super) fn lower_binary(lo: &mut Lowering, node: TsNode) -> NodeId {
    if node
        .child_by_field_name("operator")
        .is_some_and(|op| lo.text(op) == ">>>")
    {
        let span = lo.span(node);
        let left = node
            .child_by_field_name("left")
            .map(|child| lower_expr(lo, child))
            .unwrap_or_else(|| lo.empty_block(span));
        let right = node
            .child_by_field_name("right")
            .map(|child| lower_expr(lo, child))
            .unwrap_or_else(|| lo.empty_block(span));
        return lower_unsigned_shift_right(lo, span, left, right);
    }
    crate::lower::binary(lo, node, common_bin_op, lower_expr)
}
pub(super) fn lower_unsigned_shift_right(
    lo: &mut Lowering,
    span: Span,
    left: NodeId,
    right: NodeId,
) -> NodeId {
    let tag = lo.sym("java_unsigned_shift_right");
    lo.add(NodeKind::Seq, Payload::Name(tag), span, &[left, right])
}
/// `recv.method(args)` → `Call(Field(method, recv), args...)`.
pub(super) fn lower_call(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let name_node = node.child_by_field_name("name");
    let name = name_node.map(|n| lo.sym(lo.text(n)));
    let callee = match node.child_by_field_name("object") {
        Some(o) => {
            let recv = lower_expr(lo, o);
            lo.add(
                NodeKind::Field,
                name.map(Payload::Name).unwrap_or(Payload::None),
                span,
                &[recv],
            )
        }
        None => lo.add(
            NodeKind::Var,
            name.map(Payload::Name).unwrap_or(Payload::None),
            span,
            &[],
        ),
    };
    let mut kids = vec![callee];
    kids.extend(crate::lower::call_arguments(lo, node, lower_expr));
    lo.add(NodeKind::Call, Payload::None, span, &kids)
}
