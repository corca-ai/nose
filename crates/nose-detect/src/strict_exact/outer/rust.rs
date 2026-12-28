//! Types that a Rust function chooses by, though its values do not show them.
use super::*;

/// Calls that do what the type of their result says.
const CHOOSE_BY_RESULT: [&str; 10] = [
    "into",
    "try_into",
    "parse",
    "collect",
    "default",
    "unwrap_or_default",
    "sum",
    "product",
    "deserialize",
    "from_iter",
];

/// Whether [`chosen_types`] finds any.
pub(crate) fn chooses_by_type(il: &Il, interner: &Interner, root: NodeId) -> bool {
    il.meta.lang == Lang::Rust && !chosen_types(il, interner, root).is_empty()
}

/// The types that the values of the function do not show, though what it does depends on them.
pub(super) fn chosen_types(il: &Il, interner: &Interner, root: NodeId) -> Vec<String> {
    if il.meta.lang != Lang::Rust {
        return Vec::new();
    }
    let mut chosen = Chosen::default();
    chosen.read(il, interner, root, false);
    let source = |node: NodeId| {
        let span = il.node(node).span;
        let source = il.source.as_deref().map(|source| source.bytes())?;
        let source = source.get(span.start_byte as usize..span.end_byte as usize)?;
        std::str::from_utf8(source).ok()
    };
    let mut types = Vec::new();
    for literal in chosen.literals {
        let name = source(literal).and_then(|text| text.split('{').next());
        let name = name.and_then(|name| name.split('<').next()).unwrap_or("");
        types.push(name.trim().to_string());
    }
    if let Some(text) = source(root).filter(|_| chosen.by_result) {
        let is_code = every_name::code(il.meta.lang, text);
        let parameters = parameter_list(text);
        let is_type = |&(at, word): &(usize, &str)| {
            let is_member = text[..at].ends_with("::");
            is_code[at]
                && !is_member
                && !parameters.contains(&at)
                && word.len() > 1
                && word.starts_with(|c: char| c.is_uppercase())
        };
        let words = same_source::words(text).filter(is_type);
        types.extend(words.map(|(_, word)| word.to_string()));
    }
    // A type of the function itself is part of what the values say.
    let mut words = source(root).into_iter().flat_map(same_source::words);
    let mut before = "";
    while !types.is_empty() {
        let Some((_, word)) = words.next() else {
            break;
        };
        if matches!(before, "struct" | "enum" | "type" | "union") {
            types.retain(|name| name != word);
        }
        before = word;
    }
    types
}

/// Where the parameters stand. Their types say what is passed, not what is chosen.
fn parameter_list(text: &str) -> std::ops::Range<usize> {
    let Some(start) = text.find('(') else {
        return 0..0;
    };
    let mut open = 0;
    let end = text[start..].bytes().position(|byte| {
        match byte {
            b'(' => open += 1,
            b')' => open -= 1,
            _ => {}
        }
        open == 0
    });
    start..start + end.unwrap_or(0)
}

#[derive(Default)]
struct Chosen {
    /// A call does what the type of its result says.
    by_result: bool,
    /// `S { a: 1 }` that something in the function uses.
    literals: Vec<NodeId>,
}

impl Chosen {
    /// `returned`: the function does nothing with the value of `node` but give it away.
    fn read(&mut self, il: &Il, interner: &Interner, node: NodeId, returned: bool) {
        let name = match il.node(node).payload {
            Payload::Name(name) => interner.resolve(name),
            _ => "",
        };
        let last = name.rsplit("::").next().unwrap_or(name);
        let kind = il.kind(node);
        self.by_result |=
            matches!(kind, NodeKind::Var | NodeKind::Field) && CHOOSE_BY_RESULT.contains(&last);
        let is_literal = kind == NodeKind::Seq && name == "rust_struct_expression";
        if is_literal && !returned {
            self.literals.push(node);
        }
        let kids = il.children(node);
        let is_wrapped = || {
            let callee = kids.first().map(|&callee| il.node(callee).payload);
            matches!(callee, Some(Payload::Name(name))
                if matches!(interner.resolve(name), "Ok" | "Some" | "Err" | "Box::new"))
        };
        let returned = match kind {
            NodeKind::Return => true,
            NodeKind::Call => returned && is_wrapped(),
            NodeKind::Seq => returned && is_literal,
            NodeKind::If | NodeKind::Block => returned,
            _ => false,
        };
        for &kid in kids {
            self.read(il, interner, kid, returned);
        }
    }
}
