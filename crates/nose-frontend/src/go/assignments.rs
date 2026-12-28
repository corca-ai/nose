use super::*;

/// `a, b := f()` / `a = b` / `a += b`. Multiple targets become a Block of Assigns;
/// compound operators desugar to `a = a OP b`.
pub(super) fn lower_assign_like(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let left = node.child_by_field_name("left");
    let right = node.child_by_field_name("right");
    let op_text = node
        .child_by_field_name("operator")
        .map(|o| lo.text(o))
        .unwrap_or("=");
    let compound =
        op_text.len() > 1 && op_text.ends_with('=') && op_text != ":=" && op_text != "==";

    let lefts: Vec<TsNode> = left.map(expr_list_items).unwrap_or_default();
    let rights: Vec<TsNode> = right.map(expr_list_items).unwrap_or_default();

    if !compound && lefts.len() == 2 && rights.len() == 1 {
        if let Some(id) = lower_two_value_map_ok(lo, span, &lefts, &rights) {
            return id;
        }
        if let Some(id) = lower_two_value_channel_receive(lo, span, &lefts, &rights) {
            return id;
        }
        if let Some(id) = lower_two_value_type_assertion(lo, span, &lefts, &rights) {
            return id;
        }
    }
    if !compound && parallel_assignment_overlaps(lo, &lefts, &rights) {
        return lower_overlapping_assignment(lo, span, &lefts, &rights);
    }
    if !compound && lefts.len() > 1 && rights.len() == 1 {
        return lower_multi_value_assignment(lo, span, &lefts, rights[0]);
    }

    let mut assigns = Vec::new();
    for (i, l) in lefts.iter().enumerate() {
        let lspan = lo.span(*l);
        let lhs = lower_store_target(lo, *l);
        let rhs = if compound {
            let lhs2 = lower_expr(lo, *l);
            let r = rights
                .get(i)
                .map(|n| lower_expr(lo, *n))
                .unwrap_or_else(|| lo.empty_block(lspan));
            // `a &^= b` → `a = a & ^b`, same bit-clear desugar as the binary form.
            if op_text.trim_end_matches('=') == "&^" {
                go_bitclear(lo, lspan, lhs2, r)
            } else if let Some(op) = js_like_compound_op(op_text) {
                lo.add(NodeKind::BinOp, Payload::Op(op), lspan, &[lhs2, r])
            } else {
                // Unmapped compound operator: keep its own raw shape rather than
                // defaulting to `Add` (which would merge it with `a += b`).
                lo.raw(&format!("compound_assignment {op_text}"), lspan, &[lhs2, r])
            }
        } else {
            let value = rights
                .get(i)
                .map(|n| lower_expr(lo, *n))
                .unwrap_or_else(|| lo.empty_block(lspan));
            match rights.get(i) {
                Some(right) if may_copy_array(lo, *l, *right) => {
                    lo.raw("array_copy", lspan, &[value])
                }
                _ => value,
            }
        };
        assigns.push(lo.add(NodeKind::Assign, Payload::None, lspan, &[lhs, rhs]));
    }
    if assigns.len() == 1 {
        assigns.pop().unwrap()
    } else {
        lo.add(NodeKind::Block, Payload::None, span, &assigns)
    }
}
/// Whether `q := a` may make a second array that `q[0] = b` changes later. For a slice both would
/// be the same elements, but the type of `a` is often in another file.
fn may_copy_array(lo: &Lowering, left: TsNode, right: TsNode) -> bool {
    let reads_place = matches!(
        right.kind(),
        "identifier" | "selector_expression" | "index_expression"
    );
    reads_place
        && left.kind() == "identifier"
        && !is_slice_parameter(lo, right)
        && is_stored_into_below(lo, left)
}

/// The function around `node`, and those around that.
fn functions_around(node: TsNode) -> impl Iterator<Item = TsNode> {
    std::iter::successors(node.parent(), |node| node.parent()).filter(|node| {
        matches!(
            node.kind(),
            "function_declaration" | "method_declaration" | "func_literal"
        )
    })
}

fn is_slice_parameter(lo: &Lowering, variable: TsNode) -> bool {
    let name = lo.text(variable);
    let lists = functions_around(variable).filter_map(|it| it.child_by_field_name("parameters"));
    let mut parameters = lists.flat_map(Lowering::named_children);
    let declares = |parameter: &TsNode| {
        let mut cursor = parameter.walk();
        let mut names = parameter.children_by_field_name("name", &mut cursor);
        names.any(|it| lo.text(it) == name)
    };
    let kind = parameters
        .find(declares)
        .and_then(|parameter| parameter.child_by_field_name("type"))
        .map(|of| of.kind());
    matches!(kind, Some("slice_type" | "map_type"))
}

/// Whether the function has a `q[i] = v` or `q[i]++` after `variable`, which is `q`.
fn is_stored_into_below(lo: &Lowering, variable: TsNode) -> bool {
    let Some(function) = functions_around(variable).next() else {
        return false;
    };
    let element = format!("{}[", lo.text(variable));
    let start = variable.end_byte();
    let below = &lo.src[start..function.end_byte()];
    memchr::memmem::find_iter(below, element.as_bytes()).any(|at| {
        let (from, to) = (start + at, start + at + element.len());
        let element = function.descendant_for_byte_range(from, to);
        let Some(element) = element.filter(|it| it.kind() == "index_expression") else {
            return false;
        };
        if element.start_byte() != from {
            return false;
        }
        let mut outer = element.parent();
        while let Some(of) = outer.filter(|it| it.kind() == "index_expression") {
            outer = of.parent();
        }
        outer.is_some_and(|outer| match outer.kind() {
            "inc_statement" | "dec_statement" => true,
            "expression_list" => outer.parent().is_some_and(|statement| {
                statement.kind() == "assignment_statement"
                    && statement.child_by_field_name("left") == Some(outer)
            }),
            _ => false,
        })
    })
}

/// Whether `a, b = x, y` differs from `a = x; b = y`: Go reads every operand before it stores
/// anything, so a later pair must not see an earlier store.
fn parallel_assignment_overlaps(lo: &Lowering, lefts: &[TsNode], rights: &[TsNode]) -> bool {
    if lefts.len() < 2 || lefts.len() != rights.len() {
        return false;
    }
    // The last pair that reads each name, and the last one that reads memory.
    let mut name_read = rustc_hash::FxHashMap::default();
    let mut memory_read = None;
    for (pair, (left, right)) in lefts.iter().zip(rights).enumerate() {
        let mut pending = vec![*right];
        pending.extend((left.kind() != "identifier").then_some(*left));
        while let Some(node) = pending.pop() {
            if node.kind() == "identifier" {
                name_read.insert(lo.text(node), pair);
            } else if reads_memory(lo, node) {
                memory_read = Some(pair);
            }
            pending.extend(Lowering::named_children(node));
        }
    }
    lefts.iter().enumerate().any(|(pair, target)| {
        let last_read = match (target.kind(), lo.text(*target)) {
            ("identifier", "_") => None,
            ("identifier", name) => name_read.get(name).copied(),
            // A store through a field, an index or a pointer can alias any later read of one.
            _ => memory_read,
        };
        last_read.is_some_and(|read| read > pair)
    })
}
fn reads_memory(lo: &Lowering, node: TsNode) -> bool {
    match node.kind() {
        "index_expression" | "slice_expression" | "selector_expression" | "call_expression" => true,
        "unary_expression" => node
            .child_by_field_name("operator")
            .is_some_and(|op| matches!(lo.text(op), "*" | "<-")),
        _ => false,
    }
}
/// `a, b = b, a+b` → `t0 = b; t1 = a+b; a = t0; b = t1`, the shape of a swap written with a
/// temporary. Stores through places go first: their operands are read before any store.
fn lower_overlapping_assignment(
    lo: &mut Lowering,
    span: Span,
    lefts: &[TsNode],
    rights: &[TsNode],
) -> NodeId {
    let temporary = |index: usize| format!("\\parallel{index}");
    let mut assigns = Vec::new();
    for (index, right) in rights.iter().enumerate() {
        let rspan = lo.span(*right);
        let place = lo.var(&temporary(index), rspan);
        let value = lower_expr(lo, *right);
        assigns.push(lo.add(NodeKind::Assign, Payload::None, rspan, &[place, value]));
    }
    let (names, places): (Vec<_>, Vec<_>) = lefts
        .iter()
        .enumerate()
        .partition(|(_, left)| left.kind() == "identifier");
    for (index, left) in places.into_iter().chain(names) {
        let lspan = lo.span(*left);
        let place = lower_store_target(lo, *left);
        let value = lo.var(&temporary(index), lspan);
        assigns.push(lo.add(NodeKind::Assign, Payload::None, lspan, &[place, value]));
    }
    lo.add(NodeKind::Block, Payload::None, span, &assigns)
}
/// `v, err := f(x)` → `v = f(x); err = result 1 of v`. The later results read the first target
/// rather than a second copy of the call.
fn lower_multi_value_assignment(
    lo: &mut Lowering,
    span: Span,
    lefts: &[TsNode],
    right: TsNode,
) -> NodeId {
    let call = lower_expr(lo, right);
    let mut assigns = Vec::new();
    for (index, left) in lefts.iter().enumerate() {
        let lspan = lo.span(*left);
        let place = lower_store_target(lo, *left);
        let value = match index {
            0 => call,
            _ if lo.text(*left) == "_" => lo.empty_block(lspan),
            _ => {
                let results = match lefts[0].kind() {
                    "identifier" => crate::lower::name_place(lo, &lo.scoped_name(lefts[0]), lspan),
                    _ => call, // A field or an element need not read back as the call.
                };
                nth_result(lo, lspan, results, index)
            }
        };
        assigns.push(lo.add(NodeKind::Assign, Payload::None, lspan, &[place, value]));
    }
    lo.add(NodeKind::Block, Payload::None, span, &assigns)
}
/// The `index`-th value of a multi-value call.
pub(super) fn nth_result(lo: &mut Lowering, span: Span, call: NodeId, index: usize) -> NodeId {
    match index {
        0 => call,
        _ => lo.tagged_operand(&format!("go_result {index}"), span, call),
    }
}
/// `v, ok := x.(T)` — unlike the one-value form, a failed assertion yields the zero value.
fn lower_two_value_type_assertion(
    lo: &mut Lowering,
    span: Span,
    lefts: &[TsNode],
    rights: &[TsNode],
) -> Option<NodeId> {
    let assertion = rights[0];
    if assertion.kind() != "type_assertion_expression" {
        return None;
    }
    let ty = type_assertion_spelling(lo, assertion);
    let operand = assertion.child_by_field_name("operand")?;
    let operand = lower_expr(lo, operand);
    let mut assigns = Vec::new();
    for (left, tag) in lefts.iter().zip(["go_type_assert_or_zero", "go_type_is"]) {
        if lo.text(*left) == "_" {
            continue;
        }
        let lspan = lo.span(*left);
        let place = lower_store_target(lo, *left);
        let value = lo.tagged_operand(&format!("{tag} {ty}"), lspan, operand);
        assigns.push(lo.add(NodeKind::Assign, Payload::None, lspan, &[place, value]));
    }
    Some(match assigns.as_slice() {
        [only] => *only,
        _ => lo.add(NodeKind::Block, Payload::None, span, &assigns),
    })
}
/// `v, ok := m[k]` — the comma-ok map lookup. The ok target becomes a
/// `Contains(key, map)` proof; a `_` ok target falls back to the generic path.
pub(super) fn lower_two_value_map_ok(
    lo: &mut Lowering,
    span: Span,
    lefts: &[TsNode],
    rights: &[TsNode],
) -> Option<NodeId> {
    let ok_rhs = lower_map_lookup_ok(lo, rights[0])?;
    if lo.text(lefts[1]) == "_" {
        return None;
    }
    let mut assigns = Vec::new();
    if lo.text(lefts[0]) != "_" {
        let lhs = lower_expr(lo, lefts[0]);
        let rhs = lower_expr(lo, rights[0]);
        assigns.push(lo.add(
            NodeKind::Assign,
            Payload::None,
            lo.span(lefts[0]),
            &[lhs, rhs],
        ));
    }
    let ok_lhs = lower_expr(lo, lefts[1]);
    assigns.push(lo.add(
        NodeKind::Assign,
        Payload::None,
        lo.span(lefts[1]),
        &[ok_lhs, ok_rhs],
    ));
    Some(if assigns.len() == 1 {
        assigns[0]
    } else {
        lo.add(NodeKind::Block, Payload::None, span, &assigns)
    })
}
/// `v, ok := <-ch` — the comma-ok channel receive; both targets stay
/// source-backed protocol boundaries over the same channel operand.
pub(super) fn lower_two_value_channel_receive(
    lo: &mut Lowering,
    span: Span,
    lefts: &[TsNode],
    rights: &[TsNode],
) -> Option<NodeId> {
    if !is_channel_receive_expr(lo, rights[0]) {
        return None;
    }
    let mut assigns = Vec::new();
    let receive_span = lo.span(rights[0]);
    let channel = rights[0]
        .child_by_field_name("operand")
        .map(|operand| lower_expr(lo, operand))
        .unwrap_or_else(|| lo.empty_block(receive_span));
    if lo.text(lefts[0]) != "_" {
        let lhs = lower_expr(lo, lefts[0]);
        let value = lo.protocol_boundary(
            receive_span,
            SourceProtocolKind::ChannelReceive,
            "channel_receive",
            &[channel],
        );
        assigns.push(lo.add(
            NodeKind::Assign,
            Payload::None,
            lo.span(lefts[0]),
            &[lhs, value],
        ));
    }
    if lo.text(lefts[1]) != "_" {
        let ok_lhs = lower_expr(lo, lefts[1]);
        let ok = lo.protocol_boundary(
            receive_span,
            SourceProtocolKind::ChannelReceive,
            "channel_receive_status",
            &[channel],
        );
        assigns.push(lo.add(
            NodeKind::Assign,
            Payload::None,
            lo.span(lefts[1]),
            &[ok_lhs, ok],
        ));
    }
    Some(if assigns.len() == 1 {
        assigns[0]
    } else {
        lo.add(NodeKind::Block, Payload::None, span, &assigns)
    })
}
pub(super) fn lower_map_lookup_ok(lo: &mut Lowering, node: TsNode) -> Option<NodeId> {
    if node.kind() != "index_expression" {
        return None;
    }
    let map = node
        .child_by_field_name("operand")
        .map(|o| lower_expr(lo, o))?;
    let key = node
        .child_by_field_name("index")
        .map(|i| lower_expr(lo, i))?;
    Some(lo.add(
        NodeKind::Call,
        Payload::Builtin(Builtin::Contains),
        lo.span(node),
        &[key, map],
    ))
}
pub(super) fn is_channel_receive_expr(lo: &Lowering, node: TsNode) -> bool {
    node.kind() == "unary_expression"
        && node
            .child_by_field_name("operator")
            .is_some_and(|op| lo.text(op) == "<-")
}
pub(super) fn lower_channel_receive_expr(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let arg = node
        .child_by_field_name("operand")
        .map(|a| lower_expr(lo, a))
        .unwrap_or_else(|| lo.empty_block(span));
    lo.protocol_boundary(
        span,
        SourceProtocolKind::ChannelReceive,
        "channel_receive",
        &[arg],
    )
}
pub(super) fn expr_list_items(node: TsNode) -> Vec<TsNode> {
    if node.kind() == "expression_list" {
        Lowering::named_children(node)
    } else {
        vec![node]
    }
}
/// The `p` of `*p`.
fn deref_operand<'a>(lo: &Lowering, node: TsNode<'a>) -> Option<TsNode<'a>> {
    let operator = node.child_by_field_name("operator");
    let is_deref = node.kind() == "unary_expression" && operator.is_some_and(|o| lo.text(o) == "*");
    is_deref
        .then(|| node.child_by_field_name("operand"))
        .flatten()
}
/// See [`crate::lower::deref_store_target`]: `*ls = …` must keep the store place, and `n := *ls`
/// reads it.
pub(super) fn lower_store_target(lo: &mut Lowering, node: TsNode) -> NodeId {
    crate::lower::deref_store_target(lo, node, deref_operand, lower_expr)
}
pub(super) fn lower_without_deref(lo: &mut Lowering, node: TsNode) -> NodeId {
    let node = crate::lower::without_deref(lo, node, deref_operand);
    lower_expr(lo, node)
}
pub(super) fn lower_inc_dec(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let op = if node.kind() == "dec_statement" {
        Op::Sub
    } else {
        Op::Add
    };
    let target = first_named_non_comment(node);
    let t1 = target
        .map(|t| lower_store_target(lo, t))
        .unwrap_or_else(|| lo.empty_block(span));
    let t2 = target
        .map(|t| lower_expr(lo, t))
        .unwrap_or_else(|| lo.empty_block(span));
    // `++`/`--` step by exactly 1 — emit a *concrete* `LitInt(1)` (like C does), not an
    // abstracted `Lit(Int)`, so `x++` converges with `x = x + 1` and the +1 step is
    // legible to induction-stride analysis in the value graph.
    let one = lo.int_lit("1", span);
    let binop = lo.add(NodeKind::BinOp, Payload::Op(op), span, &[t2, one]);
    lo.add(NodeKind::Assign, Payload::None, span, &[t1, binop])
}
