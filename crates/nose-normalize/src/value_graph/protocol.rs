//! What the value of a unit leaves out about `async`, `await`, `yield` and `throws`.
//!
//! An async function and its sync twin have equal values on purpose: they are near copies. They do
//! not do the same, so exact claims compare this hash as well.
use super::*;

/// Where a file uses such a word, in the order of the source.
#[derive(Default)]
pub struct ProtocolWords(Vec<Word>);

struct Word {
    start_byte: u32,
    hash: u64,
    /// Where it stands among the values matters, not only that it is there.
    waits: bool,
}

impl ProtocolWords {
    pub fn of(il: &Il, interner: &Interner) -> Self {
        let raw = il.nodes.iter().filter(|node| node.kind == NodeKind::Raw);
        let mut words: Vec<Word> = raw
            .filter_map(|node| {
                let Payload::Name(name) = node.payload else {
                    return None;
                };
                let waits = match interner.resolve(name) {
                    "await" | "async_block" => true,
                    "async_function" | "throwing_function" | "generator_function" | "yield"
                    | "yield_from" => false,
                    _ => return None,
                };
                Some(Word {
                    start_byte: node.span.start_byte,
                    hash: interner.symbol_hash(name),
                    waits,
                })
            })
            .collect();
        words.sort_unstable_by_key(|word| (word.start_byte, word.hash));
        Self(words)
    }

    /// 0 for a unit without such words.
    pub fn digest(
        &self,
        il: &Il,
        root: NodeId,
        interner: &Interner,
        context: Option<&ValueFingerprintContext>,
    ) -> u64 {
        let span = il.node(root).span;
        let from = |byte| self.0.partition_point(|word| word.start_byte < byte);
        let words = &self.0[from(span.start_byte)..from(span.end_byte)];
        if words.is_empty() {
            return 0;
        }
        let mut hashes: Vec<u64> = words.iter().map(|word| word.hash).collect();
        hashes.sort_unstable();
        if words.iter().any(|word| word.waits) {
            let mut builder = Builder::for_context(il, interner, context);
            builder.await_transparent = false;
            builder.await_is_exact = true;
            builder.build_unit_with_context(root, context);
            hashes.extend(builder.fingerprint_lits().0);
        }
        hashes.into_iter().fold(1, combine)
    }
}
