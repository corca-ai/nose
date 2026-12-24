//! Text that lowering drops because the code around it seems to say enough.
use super::*;

/// Words that the shape of the IL stands for.
const STRUCTURE_WORDS: &str =
    " if elif elsif unless else then end do begin for foreach while until \
     loop in of return switch case when match default break continue function func fn def fun \
     let var val const and or not try catch except rescue finally ensure throw raise lambda \
     static class struct interface extends implements async null nil None true false this self ";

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
            Role::Code if !token.named => !listed(STRUCTURE_WORDS, text),
            Role::Code | Role::Binding => {
                let name = self.interner.get(text);
                let own = self.read.get(&token.span).is_some_and(|read| read.node);
                let near = self.open.iter().rev().take(NAME_REACH);
                let mut near = near.filter_map(|open| self.read.get(&open.span));
                !own && !near.any(|read| read.names(name))
            }
            Role::Modifier => {
                let before = self.src[..token.span.0 as usize].trim_ascii_end();
                text == "mut" && before.ends_with(b"&")
            }
            Role::Ignored => false,
        }
    }

    /// Whether the token makes another value of its operand although lowering keeps only that.
    pub(super) fn is_changed_operand(&self, token: &Token, text: &str) -> bool {
        token.role == Role::Code
            && !token.named
            && match self.lang {
                // The operator of a product or of `a & b` has an operand before it.
                Lang::C | Lang::Go => token.position == 0 && matches!(text, "&" | "*"),
                // `new A(x)` makes an object, `A(x)` calls a function.
                Lang::JavaScript | Lang::TypeScript | Lang::Vue | Lang::Svelte => {
                    text == "new" && !self.makes_builtin(token)
                }
                _ => false,
            }
    }

    fn makes_builtin(&self, new: &Token) -> bool {
        let after = &self.src[new.span.1 as usize..];
        let gap = after.len() - after.trim_ascii_start().len();
        self.builtin_classes.contains(&(new.span.1 + gap as u32))
    }
}
