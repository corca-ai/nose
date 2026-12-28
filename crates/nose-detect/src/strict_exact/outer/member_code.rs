//! Two classes with the same whole name can be versions of one class, with other members.
use super::meaning::Lookup;
use super::*;
use nose_il::{scopes_around, unread_hash, DefinitionKind};

/// With more definitions than this, the whole file counts.
const MANY: usize = 48;

impl Lookup<'_> {
    /// A hash of the code of a member and of all members of the file that it can reach.
    pub(super) fn code_of(&self, member: DefinitionKind) -> Option<u64> {
        let first = self.bytes_of(member)?;
        let codes = &self.functions().codes;
        if let Some(&known) = codes.borrow().get(&first.0) {
            return Some(known);
        }
        let source = self.il.source.as_deref()?.bytes();
        let mut found = vec![first];
        let mut parts = Vec::new();
        while let Some(&(start, end)) = found.get(parts.len()) {
            let text = std::str::from_utf8(source.get(start as usize..end as usize)?).ok()?;
            let mut hash = 0;
            for line in &same_source::lines_of_code(self.il.meta.lang, text) {
                hash = unread_hash(hash, stable_symbol_hash(line.trim()));
                for (_, word) in same_source::words(line) {
                    let word = stable_symbol_hash(word);
                    let around = scopes_around(&self.il.name_scopes, (start, end));
                    let used = around.flat_map(|scope| scope.definitions(word));
                    for bytes in used.filter_map(|it| self.bytes_of(it.kind)) {
                        if !found.contains(&bytes) {
                            found.push(bytes);
                        }
                    }
                }
            }
            parts.push(hash);
            if found.len() > MANY {
                parts = vec![stable_symbol_hash(&String::from_utf8_lossy(source))];
                break;
            }
        }
        parts[1..].sort_unstable();
        let code = parts.into_iter().fold(0, unread_hash);
        codes.borrow_mut().insert(first.0, code);
        Some(code)
    }

    fn bytes_of(&self, member: DefinitionKind) -> Option<(u32, u32)> {
        match member {
            DefinitionKind::Member(start, end) => Some((start, end)),
            DefinitionKind::Function(start) => {
                let (root, _) = self.root(start)?;
                Some((start, self.il.node(root).span.end_byte))
            }
            _ => None,
        }
    }
}
