//! Text that lowering drops because the code around it seems to say enough.
use super::*;

impl Walk<'_> {
    pub(super) fn record(&mut self, node: TsNode, kind: UnreadKind) {
        let text = &self.src[node.start_byte()..node.end_byte()];
        let hash = stable_symbol_hash(std::str::from_utf8(text).unwrap_or(""));
        self.push(node.start_byte() as u32, kind, hash);
    }

    /// Whether nothing in the IL repeats the word, so that only its place vouches for it.
    pub(super) fn is_assumed(&self, token: &Token, text: &str) -> bool {
        match token.role {
            Role::Type => true,
            Role::Code if !token.named => !is_structure_word(text),
            Role::Code | Role::Binding => {
                if self.read.get(&token.span).is_some_and(|read| read.node) {
                    return false;
                }
                let name = self.interner.get(text);
                let near = self.open.iter().rev().take(NAME_REACH);
                let near = near.filter_map(|open| self.read.get(&open.span));
                let (mut plain, mut hiding) = (near.clone(), near);
                !plain.any(|read| read.names(name))
                    && !hiding.any(|read| read.names_hiding(text, self.interner))
            }
            Role::Modifier => {
                let before = self.src[..token.span.0 as usize].trim_ascii_end();
                text == "mut" && before.ends_with(b"&")
            }
            Role::Ignored => false,
        }
    }

    /// Whether JavaScript closures in a loop see the last value of a variable declared here with
    /// `var`; with `let` each iteration has its own.
    pub(super) fn is_shared_by_closures(&self) -> bool {
        if self.typed() && self.lang != Lang::TypeScript {
            return false;
        }
        let mut around = self.open.iter().rev();
        let around = around
            .by_ref()
            .take_while(|open| !open.kind.is(Kind::DEFINITION));
        let mut loops = around.filter(|open| open.kind.is(Kind::LOOP));
        loops.any(|open| {
            *open.has_closure.get_or_init(|| {
                let text = &self.src[open.span.0 as usize..open.span.1 as usize];
                let has = |word: &[u8]| memchr::memmem::find(text, word).is_some();
                has(b"=>") || has(b"function")
            })
        })
    }

    /// Whether the token makes another value of its operand although lowering keeps only that.
    pub(super) fn is_changed_operand(&self, token: &Token, text: &str) -> bool {
        token.role == Role::Code
            && !token.named
            && match self.lang {
                // The operator of `a & b` has an operand before it.
                Lang::C | Lang::Go if token.position == 0 => {
                    let expression = self.open.last().and_then(|open| self.read.get(&open.span));
                    // `*p` is a place in the IL, except in `(*p).x`.
                    text == "&" || text == "*" && !expression.is_some_and(|read| read.node)
                }
                Lang::Rust if matches!(text, "&" | "*") => {
                    token.position == 0 && self.is_operand_of_call()
                        || self.is_element_of_vec(token)
                }
                // The closure changes copies of the numbers around it.
                Lang::Rust if text == "move" => true,
                // `new A(x)` makes an object, `A(x)` calls a function.
                Lang::JavaScript | Lang::TypeScript | Lang::Vue | Lang::Svelte => {
                    text == "new" && !self.makes_builtin(token)
                }
                // The IL appends the `else` of a `try` to the body, whose handlers skip it.
                Lang::Python if text == "else" => {
                    let outer = self.open.iter().rev().nth(1);
                    outer.is_some_and(|outer| outer.kind.is(Kind::TRY))
                }
                _ => false,
            }
    }

    /// Whether the innermost expression, Rust's `&a` or `*a`, is an argument or the object of a
    /// method. The type of these selects what runs: `(*a).clone()` copies what `a.clone()` may only
    /// refer to.
    fn is_operand_of_call(&self) -> bool {
        let around = self.open.iter().rev().skip(1);
        let mut around = around.skip_while(|open| open.kind.is(Kind::WRAPPER));
        let (Some(operand), Some(call)) = (around.next(), around.next()) else {
            return false;
        };
        let is_operand = operand.kind.is(Kind::ARGUMENTS)
            || operand.kind.is(Kind::MEMBER) && call.kind.is(Kind::CALL);
        is_operand && !self.known_calls.contains(&call.span)
    }

    /// Whether the `&` in `vec![&a]`, which has no syntax tree of its own.
    fn is_element_of_vec(&self, reference: &Token) -> bool {
        let before = self.src[..reference.span.0 as usize].trim_ascii_end();
        let mut around = self.open.iter().rev();
        let start = around.nth(1).map_or(0, |open| open.span.0 as usize);
        self.src[start..].starts_with(b"vec!") && matches!(before.last(), Some(b'[' | b'(' | b','))
    }

    fn makes_builtin(&self, new: &Token) -> bool {
        let after = &self.src[new.span.1 as usize..];
        let gap = after.len() - after.trim_ascii_start().len();
        self.builtin_classes.contains(&(new.span.1 + gap as u32))
    }
}

/// Uses of JavaScript's own `Map`, `Set` and `Promise`, which must be called with `new`.
pub(super) fn builtin_classes(il: &Il) -> FxHashSet<u32> {
    let known = ["Map", "Set", "Promise"].map(stable_symbol_hash);
    let records = il.evidence.iter().filter(|record| {
        let EvidenceKind::Symbol(SymbolEvidenceKind::UnshadowedGlobal { name_hash }) = record.kind
        else {
            return false;
        };
        known.contains(&name_hash) && record.status == EvidenceStatus::Asserted
    });
    records
        .map(|record| record.anchor.span().start_byte)
        .collect()
}

pub(super) fn known_rust_calls(il: &Il) -> FxHashSet<(u32, u32)> {
    if il.meta.lang != Lang::Rust {
        return FxHashSet::default();
    }
    let known = il.evidence.iter().filter(|record| {
        matches!(record.kind, EvidenceKind::LibraryApi(_))
            && record.status == EvidenceStatus::Asserted
    });
    let spans = known.map(|record| record.anchor.span());
    spans.map(|span| (span.start_byte, span.end_byte)).collect()
}
