use super::*;

pub(super) fn lower_expr(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    if let Some(lowered) = lower_expr_core(lo, node, span) {
        return lowered;
    }
    match node.kind() {
        "subscript_expression" => {
            let kids: Vec<NodeId> = Lowering::named_children(node)
                .into_iter()
                .map(|c| lower_expr(lo, c))
                .collect();
            lo.add(NodeKind::Index, Payload::None, span, &kids)
        }
        "conditional_expression" => crate::lower::conditional_expression(lo, node, lower_expr),
        "initializer_list" => {
            let kids: Vec<NodeId> = Lowering::named_children(node)
                .into_iter()
                .map(|c| lower_expr(lo, c))
                .collect();
            lo.add(NodeKind::Seq, Payload::None, span, &kids)
        }
        "compound_literal_expression" => {
            let kids: Vec<NodeId> = Lowering::named_children(node)
                .into_iter()
                .filter(|child| !is_c_type_surface(child.kind()))
                .map(|c| lower_expr(lo, c))
                .collect();
            match kids.as_slice() {
                [only] => *only,
                _ => lo.add(
                    NodeKind::Seq,
                    Payload::Name(lo.sym("c_compound_literal")),
                    span,
                    &kids,
                ),
            }
        }
        "initializer_pair" => lower_designated_initializer(lo, node),
        "field_designator" | "subscript_designator" => lo.var(lo.text(node), span),
        // `offsetof(T, m)` is a compile-time integer constant (like sizeof).
        "offsetof_expression" => lower_layout_constant(lo, node),
        // These can appear under parser `ERROR` or macro-adjacent wrappers in large
        // real-world headers. Reuse statement/item lowering for the child structure while
        // leaving the enclosing `ERROR` Raw in place as the honest parse-boundary marker.
        "function_definition" => lower_func(lo, node),
        "declaration" => lower_decl(lo, node),
        "expression_statement"
        | "if_statement"
        | "for_statement"
        | "while_statement"
        | "do_statement"
        | "return_statement"
        | "break_statement"
        | "continue_statement"
        | "goto_statement"
        | "labeled_statement" => lower_stmt(lo, node).unwrap_or_else(|| lo.empty_block(span)),
        "preproc_if" | "preproc_ifdef" | "preproc_else" | "preproc_elif" | "preproc_elifdef" => {
            lower_preproc(lo, node)
        }
        "preproc_include" => crate::lower::import_tokens(lo, node),
        _ => lower_expr_tail(lo, node, span),
    }
}

fn lower_expr_tail(lo: &mut Lowering, node: TsNode, span: Span) -> NodeId {
    match node.kind() {
        "preproc_def"
        | "preproc_function_def"
        | "preproc_call"
        | "preproc_directive"
        | "comment"
        | "statement_identifier" => lo.empty_block(span),
        "case_statement"
        | "else_clause"
        | "init_declarator"
        | "declaration_list"
        | "gnu_asm_expression"
        | "gnu_asm_output_operand"
        | "gnu_asm_output_operand_list"
        | "gnu_asm_input_operand"
        | "gnu_asm_input_operand_list"
        | "gnu_asm_clobber_list"
        | "gnu_asm_qualifier"
        | "ms_declspec_modifier" => lower_c_opaque_seq(lo, node),
        "character" => lo.str_lit(lo.text(node), span),
        // `a, b` comma expression → a sequence of its operands.
        "comma_expression" => {
            let kids: Vec<NodeId> = Lowering::named_children(node)
                .into_iter()
                .map(|c| lower_expr(lo, c))
                .collect();
            lo.add(NodeKind::Seq, Payload::None, span, &kids)
        }
        // `NAME = value` enum constant → its value (or the name).
        "enumerator" => node
            .child_by_field_name("value")
            .map(|v| lower_expr(lo, v))
            .or_else(|| first_named_non_comment(node).map(|n| lo.var(lo.text(n), span)))
            .unwrap_or_else(|| lo.empty_block(span)),
        // Type-level / declarator nodes reaching expression position (sizeof/casts/
        // compound literals, K&R decls, macro bodies) carry no behavior — erase.
        k if is_c_type_surface(k) => lo.empty_block(span),
        _ => {
            let kids: Vec<NodeId> = Lowering::named_children(node)
                .into_iter()
                .map(|c| lower_expr(lo, c))
                .collect();
            lo.raw(node.kind(), span, &kids)
        }
    }
}

fn lower_expr_core(lo: &mut Lowering, node: TsNode, span: Span) -> Option<NodeId> {
    let lowered = match node.kind() {
        // GCC statement-expression `({ stmt; ...; expr; })` reaches here via
        // `parenthesized_expression`; lower its body as a Block so the inner
        // statements route through `lower_stmt` instead of falling to Raw.
        "compound_statement" => lower_block(lo, node),
        // `sizeof x` / `sizeof(T)` is a compile-time integer constant.
        "sizeof_expression" => lower_layout_constant(lo, node),
        "identifier" | "field_identifier" | "type_identifier" => {
            if lo.text(node) == "NULL" {
                lo.add(NodeKind::Lit, Payload::Lit(LitClass::Null), span, &[])
            } else if node.kind() == "identifier" {
                crate::lower::name_place(lo, &lo.scoped_name(node), span)
            } else {
                lo.var(lo.text(node), span)
            }
        }
        "number_literal" => lower_number_literal(lo, node),
        "string_literal" | "concatenated_string" => {
            let t = lo.text(node);
            lo.str_lit(t, span)
        }
        "char_literal" => lo.char_lit(lo.text(node), span),
        "true" => lo.add(NodeKind::Lit, Payload::LitBool(true), span, &[]),
        "false" => lo.add(NodeKind::Lit, Payload::LitBool(false), span, &[]),
        "null" => lo.add(NodeKind::Lit, Payload::Lit(LitClass::Null), span, &[]),
        "binary_expression" => lower_binary(lo, node),
        "unary_expression" => lower_unary(lo, node),
        "pointer_expression" if crate::lower::has_direct_token(node, "&") => {
            let place = node
                .child_by_field_name("argument")
                .map(|place| lower_expr(lo, place))
                .unwrap_or_else(|| lo.empty_block(span));
            lo.reference(node, place)
        }
        "pointer_expression" => lower_store_target(lo, node),
        // Parentheses peel to the operand. A cast keeps its type:
        // it can truncate, change sign or change the division around it. Explicit unsigned
        // 32-bit casts are proof facts for C byte-pack shifts such as `((u32)a[0]) << 24`.
        "cast_expression" => lower_cast(lo, node),
        "parenthesized_expression" => node
            .child_by_field_name("value")
            .or_else(|| last_named_non_comment(node))
            .map(|c| lower_expr(lo, c))
            .unwrap_or_else(|| lo.empty_block(span)),
        "assignment_expression" => lower_assignment(lo, node),
        "update_expression" => {
            let update = lower_update(lo, node);
            crate::lower::update_result(lo, node, update)
        }
        "call_expression" => lower_call(lo, node),
        "field_expression" => lower_field_expr(lo, node),
        _ => return None,
    };
    Some(lowered)
}

pub(super) fn lower_c_opaque_seq(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let kids: Vec<NodeId> = Lowering::named_children(node)
        .into_iter()
        .filter(|child| !is_c_type_surface(child.kind()))
        .map(|child| lower_expr(lo, child))
        .collect();
    lo.add(
        NodeKind::Seq,
        Payload::Name(lo.sym(&format!("c_{}", node.kind()))),
        span,
        &kids,
    )
}
pub(super) fn is_c_type_surface(kind: &str) -> bool {
    matches!(
        kind,
        "primitive_type"
            | "sized_type_specifier"
            | "type_descriptor"
            | "parameter_declaration"
            | "parameter_list"
            | "abstract_pointer_declarator"
            | "function_declarator"
            | "storage_class_specifier"
            | "type_qualifier"
            | "ms_call_modifier"
            | "preproc_arg"
            | "preproc_defined"
            | "field_declaration"
            | "field_declaration_list"
            | "pointer_declarator"
            | "array_declarator"
            | "parenthesized_declarator"
            | "type_definition"
            | "struct_specifier"
            | "union_specifier"
            | "enum_specifier"
            | "enumerator_list"
            | "macro_type_specifier"
            | "preproc_params"
            | "system_lib_string"
    )
}
/// `.field = v` or `[i] = v`: the value under a tag that names its place. The index is a constant
/// expression, so its spelling tells it.
fn lower_designated_initializer(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let Some(value) = node
        .child_by_field_name("value")
        .or_else(|| last_named_non_comment(node))
    else {
        return lo.empty_block(span);
    };
    let place: Vec<String> = Lowering::named_children(node)
        .into_iter()
        .take_while(|child| child.id() != value.id())
        .map(|designator| lo.type_spelling(designator))
        .collect();
    let value = lower_expr(lo, value);
    lo.tagged_operand(&format!("c_initializer {}", place.join(" ")), span, value)
}
/// `sizeof x` or `offsetof(T, m)`: an integer that the compiler takes from the types it spells. The
/// operand is not evaluated.
fn lower_layout_constant(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let place = lo.add(NodeKind::Lit, Payload::LitInt(0), span, &[]);
    let spelling = lo.type_spelling(node);
    lo.tagged_operand(&format!("c_layout {spelling}"), span, place)
}
pub(super) fn lower_number_literal(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let t = lo.text(node);
    let lower = t.to_ascii_lowercase();
    // In a hex literal (`0x…`) the digits e/E are hex digits, not a float exponent;
    // a hex float instead uses a `.` or a binary `p`/`P` exponent. A decimal literal
    // is a float if it has a `.` or an `e`/`E` exponent.
    let is_float = if lower.starts_with("0x") {
        lower.contains('.') || lower.contains('p')
    } else {
        lower.contains('.') || lower.contains('e')
    };
    if is_float {
        return match lower.strip_suffix('f') {
            Some(digits) => lo.single_float_lit(digits, span, c_is_converted(node, false)),
            None => lo.float_lit(t, span),
        };
    }
    let digits = lower.trim_end_matches(['u', 'l']);
    let suffix = &lower[digits.len()..];
    let is_unsigned = suffix.contains('u');
    let has_value = has_exact_value(digits);
    // The grammar reads the sign of `-1u` as a part of the literal.
    let wraps = is_unsigned && digits.starts_with('-');
    if suffix.is_empty() || !has_value || (!wraps && c_is_converted(node, is_unsigned)) {
        return lo.int_lit(digits, span);
    }
    let sign = if is_unsigned { "u" } else { "" };
    let ty = format!("{sign}{}", suffix.replace('u', ""));
    lo.typed_int_lit(digits, &ty, span)
}
/// Whether the value of a number literal gets its type from the code around it. An argument does
/// not: the function can take any number of them, as `printf` does.
fn c_is_converted(literal: TsNode, is_unsigned: bool) -> bool {
    let Some(number) = NumberUse::of(literal) else {
        return false;
    };
    if is_unsigned && number.is_negated {
        return false; // `long n = -1u` is 4294967295.
    }
    match number.user.kind() {
        "binary_expression" => match number.operator() {
            "<<" | ">>" => number.is_field("right"),
            "==" | "!=" => true,
            // `n < 1u` reads a negative `n` as a large number.
            operator => !is_unsigned && is_comparison(operator),
        },
        "assignment_expression" => match number.operator() {
            "/=" | "%=" => !is_unsigned,
            _ => true,
        },
        "subscript_expression" => number.is_field("index"),
        "init_declarator" | "return_statement" | "initializer_list" | "initializer_pair" => true,
        _ => false,
    }
}
pub(super) fn lower_unary(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let operand = node
        .child_by_field_name("argument")
        .map(|o| lower_expr(lo, o))
        .unwrap_or_else(|| lo.empty_block(span));
    // Map by the operator token, not the whole node's text: `+` is `Pos`,
    // `-` is `Neg`, `!` is `Not`, `~` is `BitNot`. Reading only the leading
    // byte once collapsed `+x` and `~x` onto `Neg`.
    let op = match node.child_by_field_name("operator").map(|o| lo.text(o)) {
        Some("+") => Op::Pos,
        Some("!") => Op::Not,
        Some("~") => Op::BitNot,
        _ => Op::Neg,
    };
    lo.add(NodeKind::UnOp, Payload::Op(op), span, &[operand])
}
/// The `p` of `*p`.
fn deref_operand<'a>(_: &Lowering, node: TsNode<'a>) -> Option<TsNode<'a>> {
    let is_deref = node.kind() == "pointer_expression" && crate::lower::has_direct_token(node, "*");
    let operand = || {
        node.child_by_field_name("argument")
            .or_else(|| last_named_non_comment(node))
    };
    is_deref.then(operand).flatten()
}
/// See [`crate::lower::deref_store_target`]: `(*nr)++` must keep the store place, and `n = *nr`
/// reads it.
pub(super) fn lower_store_target(lo: &mut Lowering, node: TsNode) -> NodeId {
    crate::lower::deref_store_target(lo, node, deref_operand, lower_expr)
}
fn lower_without_deref(lo: &mut Lowering, node: TsNode) -> NodeId {
    let node = crate::lower::without_deref(lo, node, deref_operand);
    lower_expr(lo, node)
}
pub(super) fn lower_assignment(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let left = node.child_by_field_name("left");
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
            true => crate::lower::copied_operand(lo, 2, |lo| lower_store_target(lo, x)),
            false => lower_store_target(lo, x),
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
        // An unmapped compound operator keeps its own raw shape —
        // dropping the operator would merge it with `x = y`.
        let value = match common_bin_op(opt.trim_end_matches('=')) {
            Some(op) => lo.add(NodeKind::BinOp, Payload::Op(op), span, &[l2, r]),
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
    let span = lo.span(node);
    let arg = node.child_by_field_name("argument");
    let operand = arg
        .map(|o| crate::lower::copied_operand(lo, 2, |lo| lower_store_target(lo, o)))
        .unwrap_or_else(|| lo.empty_block(span));
    let operand2 = arg
        .map(|o| crate::lower::copied_operand(lo, 2, |lo| lower_expr(lo, o)))
        .unwrap_or_else(|| lo.empty_block(span));
    let one = lo.int_lit("1", span);
    // Decide by the operator TOKEN, scanning only this node's direct children:
    // a substring check on the whole text misreads a nested `--`/`++` in the
    // operand (e.g. `a[i--]++`, whose outer op is `++`).
    let op = if crate::lower::has_direct_token(node, "--") {
        Op::Sub
    } else {
        Op::Add
    };
    let bin = lo.add(NodeKind::BinOp, Payload::Op(op), span, &[operand2, one]);
    lo.add(NodeKind::Assign, Payload::None, span, &[operand, bin])
}
pub(super) fn lower_call(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let mut kids = Vec::new();
    if let Some(f) = node.child_by_field_name("function") {
        kids.push(lower_without_deref(lo, f));
    }
    kids.extend(crate::lower::call_arguments(lo, node, lower_expr));
    lo.add(NodeKind::Call, Payload::None, span, &kids)
}
pub(super) fn lower_field_expr(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let base = node
        .child_by_field_name("argument")
        .map(|o| lower_without_deref(lo, o))
        .unwrap_or_else(|| lo.empty_block(span));
    let field = node
        .child_by_field_name("field")
        .map(|f| lo.sym(lo.text(f)));
    lo.add(
        NodeKind::Field,
        field.map(Payload::Name).unwrap_or(Payload::None),
        span,
        &[base],
    )
}
pub(super) fn lower_cast(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let value = node
        .child_by_field_name("argument")
        .or_else(|| node.child_by_field_name("value"))
        .or_else(|| last_named_non_comment(node));
    let lowered = value
        .map(|c| lower_expr(lo, c))
        .unwrap_or_else(|| lo.empty_block(span));
    let cast_ty = node
        .child_by_field_name("type")
        .map(|ty| lo.text(ty))
        .unwrap_or("");
    if let Some(dependencies) = c_unsigned_32_cast_type_dependencies(lo, cast_ty) {
        if value.is_some_and(c_cast_operand_may_be_byte_lane) {
            lo.record_evidence_with_pack_dependencies(
                EvidenceAnchor::source_span(span),
                EvidenceKind::Source(SourceFactKind::Cast(SourceCastKind::CUnsigned32)),
                nose_semantics::C_LANGUAGE_PACK_ID,
                nose_semantics::C_UNSIGNED_32_CAST_SOURCE_PRODUCER_ID,
                dependencies,
            );
            return lo.add(
                NodeKind::Call,
                Payload::Builtin(Builtin::UnsignedCast32),
                span,
                &[lowered],
            );
        }
    }
    let spelling = node
        .child_by_field_name("type")
        .map(|ty| lo.type_spelling(ty))
        .unwrap_or_default();
    // Qualifiers change neither the value nor its type in the surrounding expression.
    let spelling: Vec<&str> = spelling
        .split(' ')
        .filter(|token| !matches!(*token, "const" | "volatile" | "restrict"))
        .collect();
    if spelling == ["void"] {
        return lowered; // `(void)x;` only silences a warning.
    }
    lo.tagged_operand(&format!("c_cast {}", spelling.join(" ")), span, lowered)
}
pub(super) fn c_unsigned_32_cast_type_dependencies(
    lo: &Lowering,
    text: &str,
) -> Option<Vec<EvidenceId>> {
    let tokens: Vec<String> = c_identifier_tokens(text)
        .into_iter()
        .filter(|token| !matches!(token.as_str(), "const" | "volatile" | "restrict"))
        .collect();
    if matches!(
        tokens.as_slice(),
        [token] if token == "unsigned" || token == "uint32_t"
    ) || matches!(tokens.as_slice(), [first, second] if first == "unsigned" && second == "int")
    {
        return Some(Vec::new());
    }
    let [alias] = tokens.as_slice() else {
        return None;
    };
    lo.unsigned_32_aliases
        .iter()
        .find_map(|known| (known.alias == *alias).then(|| known.evidence.into_iter().collect()))
}
pub(super) fn c_cast_operand_may_be_byte_lane(node: TsNode) -> bool {
    match node.kind() {
        "subscript_expression" => true,
        "parenthesized_expression" | "pointer_expression" => node
            .child_by_field_name("argument")
            .or_else(|| node.child_by_field_name("value"))
            .or_else(|| last_named_non_comment(node))
            .is_some_and(c_cast_operand_may_be_byte_lane),
        _ => false,
    }
}
pub(super) fn lower_binary(lo: &mut Lowering, node: TsNode) -> NodeId {
    crate::lower::binary(lo, node, common_bin_op, lower_expr)
}
