use super::*;
use crate::lower::is_trivia;
use crate::tree_sitter_ext::child_at;

/// `name!(args)` → `Call(name, args...)` (best-effort; macro tokens that don't
/// parse as expressions fall back to Raw children).
pub(super) fn lower_macro(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let macro_name = node.child_by_field_name("macro").map(|m| lo.text(m));
    let name = macro_name.map(|name| lo.sym(name));
    let mut args = Vec::new();
    let mut shape = Vec::new();
    for c in Lowering::named_children(node) {
        if c.kind() == "token_tree" {
            let has_labels = macro_name.is_some_and(reads_expressions);
            collect_macro_atoms(lo, c, has_labels, &mut args);
            collect_macro_shape(lo, c, has_labels, &mut shape);
        }
    }
    let is_plain = is_plain_macro_shape(&shape);
    if macro_name != Some("vec") {
        args.extend(captured_names(lo, node));
    }
    if !is_plain {
        // Without this, `assert!(a < b)` would equal `assert!(a > b)`.
        args.push(lo.str_content(&shape.join(" "), span));
        if macro_name == Some("vec") {
            // The atoms are not the elements in `vec![x; n]` or `vec![-x]`.
            let tag = lo.sym("tuple_expression");
            let parts = lo.add(NodeKind::Seq, Payload::Name(tag), span, &args);
            return lo.tagged_operand("rust_vec", span, parts);
        }
    }
    if macro_name.is_some_and(|name| name.trim_end_matches('!') == "panic") {
        return lo.add(NodeKind::Throw, Payload::None, span, &args);
    }
    lo.record_source_fact(span, SourceFactKind::Call(SourceCallKind::MacroInvocation));
    let callee = lo.add(
        NodeKind::Var,
        name.map(Payload::Name).unwrap_or(Payload::None),
        span,
        &[],
    );
    let mut kids = vec![callee];
    kids.extend(args);
    lo.add(NodeKind::Call, Payload::None, span, &kids)
}
/// Whether a macro of the language takes expressions and patterns. In those, `a:` names a field;
/// in `json!({ a: 1 })` it reads `a`.
fn reads_expressions(name: &str) -> bool {
    matches!(
        name,
        "assert"
            | "assert_eq"
            | "assert_ne"
            | "dbg"
            | "debug_assert"
            | "debug_assert_eq"
            | "debug_assert_ne"
            | "eprint"
            | "eprintln"
            | "format"
            | "matches"
            | "panic"
            | "print"
            | "println"
            | "todo"
            | "unimplemented"
            | "unreachable"
            | "vec"
            | "write"
            | "writeln"
    )
}
/// `{x}` in a format reads `x`, which no token says.
fn captured_names(lo: &mut Lowering, call: TsNode) -> Vec<NodeId> {
    let (span, text) = (lo.span(call), lo.text(call));
    let mut names: Vec<&str> = Vec::new();
    // Braces that stand for themselves come in pairs.
    let formats = text.split('"').flat_map(|part| part.split("{{"));
    for format in formats.flat_map(|part| part.split('{').skip(1)) {
        let Some((place, _)) = format.split_once('}') else {
            continue;
        };
        let (name, options) = place.split_once(':').unwrap_or((place, ""));
        let widths = options
            .split_inclusive('$')
            .filter_map(|part| part.strip_suffix('$'));
        let widths = widths.map(|part| {
            let mut words = part.rsplit(|c: char| !c.is_alphanumeric() && c != '_');
            words.next().unwrap_or("")
        });
        names.extend(std::iter::once(name).chain(widths));
    }
    names.retain(|name| {
        name.starts_with(|c: char| c.is_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_alphanumeric() || c == '_')
    });
    names.sort_unstable();
    names.dedup();
    names.into_iter().map(|name| lo.var(name, span)).collect()
}
pub(super) fn lower_macro_definition_shadow(lo: &mut Lowering, node: TsNode) -> NodeId {
    let span = lo.span(node);
    let macro_name = rust_macro_definition_name(lo, node).map(str::to_string);
    let name = macro_name.as_deref().map(|name| lo.sym(name));
    let kids: Vec<NodeId> = Lowering::named_children(node)
        .into_iter()
        .filter(|child| child.kind() == "macro_rule")
        .enumerate()
        .map(|(idx, rule)| {
            lower_macro_rule_body_unit(lo, rule, macro_name.as_deref().unwrap_or("macro"), idx)
        })
        .collect();
    lo.add(
        NodeKind::Block,
        name.map(Payload::Name).unwrap_or(Payload::None),
        span,
        &kids,
    )
}
pub(super) fn lower_macro_rule_body_unit(
    lo: &mut Lowering,
    rule: TsNode,
    macro_name: &str,
    arm_index: usize,
) -> NodeId {
    let right = rule.child_by_field_name("right").unwrap_or(rule);
    let span = lo.span(right);
    let mut atoms = Vec::new();
    collect_macro_atoms(lo, right, false, &mut atoms);
    // A macro_rules! RHS is still token-tree syntax, not normal Rust statements.
    // Keep a Raw boundary so strict semantic reporting cannot treat the atom
    // sequence as an exact runtime proof, while still giving syntax/near channels
    // a matchable unit instead of an invisible macro arm.
    let body = lo.raw("macro_rule_body", span, &atoms);
    let block = lo.add(NodeKind::Block, Payload::None, span, &[body]);
    let unit_name = lo.sym(&format!("{macro_name}:arm{arm_index}"));
    lo.push_unit_with_origin(
        block,
        UnitKind::Block,
        Some(unit_name),
        UnitOrigin::new(
            UnitDomains::of(UnitDomain::Preprocessor),
            UnitSubkind::Macro,
            UnitBodyKind::Preprocessor,
            SourceGranularity::Block,
            RegionKind::Preprocessor,
        )
        .with_evidence(UnitEvidenceFlag::MacroFunctionLike),
    );
    block
}
pub(super) fn rust_macro_definition_name<'a>(
    lo: &Lowering<'a>,
    node: TsNode<'a>,
) -> Option<&'a str> {
    if let Some(name) = node.child_by_field_name("name") {
        return Some(lo.text(name).trim());
    }
    let text = lo.text(node).trim_start();
    let rest = text.strip_prefix("macro_rules!")?.trim_start();
    let name = rest
        .split(|c: char| c == '{' || c == '(' || c == '[' || c.is_whitespace())
        .next()?
        .trim();
    (!name.is_empty()).then_some(name)
}
/// Macro arguments are an unparsed token stream: nested `()`/`[]`/`{}` are sub-
/// `token_tree`s, not expressions. Recurse through them collecting only real atoms
/// (names, literals) as call args — skipping delimiters/punctuation — so a macro
/// never leaves `Raw` token_tree nodes that would corrupt the value graph.
/// With `has_labels`, the `a` of `P { a: 1 }` is no atom but part of the shape.
pub(super) fn collect_macro_atoms(
    lo: &mut Lowering,
    tt: TsNode,
    has_labels: bool,
    kids: &mut Vec<NodeId>,
) {
    let tokens = (0..tt.child_count()).filter_map(|index| child_at(tt, index));
    let tokens: Vec<TsNode> = tokens.filter(|token| !is_trivia(token.kind())).collect();
    let kind = |at: usize| tokens.get(at).map_or("", |token| token.kind());
    let mut at = 0;
    while let Some(&token) = tokens.get(at) {
        if is_macro_token_container(token.kind()) {
            collect_macro_atoms(lo, token, has_labels, kids);
        } else if has_labels && token.kind() == "identifier" && kind(at + 1) == ":" {
        } else if is_macro_atom(token.kind()) {
            let is_member = at > 0 && kind(at - 1) == "." && token.kind() == "identifier";
            // `a::b` arrives as three tokens, and is one name.
            let start = at;
            while is_path_segment(kind(at)) && kind(at + 1) == "::" && is_path_segment(kind(at + 2))
            {
                at += 2;
            }
            let atom = match kids.last() {
                // A member is no name of its own. The shape says where its receiver ends.
                Some(&receiver) if is_member => {
                    kids.pop();
                    let member = lo.sym(lo.text(token));
                    let span = from_to(lo.b.node(receiver).span, lo.span(token));
                    lo.add(NodeKind::Field, Payload::Name(member), span, &[receiver])
                }
                _ if at > start => {
                    let parts = tokens[start..=at].iter().map(|&part| lo.text(part));
                    let path: String = parts.collect();
                    lo.var(&path, from_to(lo.span(token), lo.span(tokens[at])))
                }
                _ => lower_expr(lo, token),
            };
            kids.push(atom);
        }
        // else: an unparsed token with no behavioral signal — drop it.
        at += 1;
    }
}
/// The source from the start of `first` to the end of `last`.
fn from_to(first: Span, last: Span) -> Span {
    Span {
        start_byte: first.start_byte,
        start_line: first.start_line,
        ..last
    }
}
fn is_path_segment(kind: &str) -> bool {
    matches!(kind, "identifier" | "self" | "crate" | "super")
}
/// The token stream with `_` for each atom, which is what [`collect_macro_atoms`] skips.
fn collect_macro_shape<'a>(
    lo: &Lowering<'a>,
    tt: TsNode<'a>,
    has_labels: bool,
    shape: &mut Vec<&'a str>,
) {
    let tokens = (0..tt.child_count()).filter_map(|index| child_at(tt, index));
    let mut tokens = tokens.filter(|token| !is_trivia(token.kind())).peekable();
    while let Some(token) = tokens.next() {
        let is_label = has_labels && tokens.peek().is_some_and(|next| next.kind() == ":");
        if is_macro_token_container(token.kind()) {
            collect_macro_shape(lo, token, has_labels, shape);
        } else if is_label && token.kind() == "identifier" {
            shape.push(lo.text(token));
        } else if is_macro_atom(token.kind()) {
            shape.push("_");
        } else if token.kind() != "&" || !matches!(shape.last(), Some(&("(" | "[" | "{" | ","))) {
            // The skipped case is `&x`, which peels to `x` as it does in an ordinary call.
            shape.push(lo.text(token));
        }
    }
}
/// Whether the atoms are exactly the comma-separated arguments.
fn is_plain_macro_shape(shape: &[&str]) -> bool {
    let arguments = shape.get(1..shape.len().saturating_sub(1)).unwrap_or(&[]);
    arguments
        .iter()
        .enumerate()
        .all(|(index, token)| *token == if index % 2 == 0 { "_" } else { "," })
}
pub(super) fn is_macro_token_container(k: &str) -> bool {
    matches!(
        k,
        "token_tree" | "token_repetition" | "token_tree_pattern" | "token_repetition_pattern"
    )
}
pub(super) fn is_macro_atom(k: &str) -> bool {
    const ATOMS: &[&str] = &[
        "identifier",
        "scoped_identifier",
        "field_identifier",
        "self",
        "crate",
        "super",
        "integer_literal",
        "float_literal",
        "string_literal",
        "raw_string_literal",
        "char_literal",
        "boolean_literal",
    ];
    ATOMS.contains(&k)
}
