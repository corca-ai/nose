//! String interning. Identifiers, field names, and canonical-builtin names are
//! interned to a single [`Symbol`] (a 4-byte `Copy` key) so that name equality
//! across files is a cheap integer compare — important for detection at scale.

use lasso::{Key, Spur, ThreadedRodeo};
use rustc_hash::FxBuildHasher;
use std::sync::{Arc, OnceLock};

/// What a frontend puts before the name of a variable that hides an outer one of the same name
/// while the outer one is still needed, once for each such scope. No source name contains `\`.
pub const HIDING_VARIABLE: &str = "\\inner ";

/// Interned string key. Cheap to copy and compare.
pub type Symbol = Spur;

/// A stable integer index for a [`Symbol`] within one interner. NOTE: ids are
/// assigned in interning order, which is nondeterministic under parallel
/// lowering — do NOT use this in any hash that must be reproducible across runs.
/// Use [`Interner::symbol_hash`] for that.
pub fn symbol_index(s: Symbol) -> u32 {
    s.into_usize() as u32
}

/// A shared, thread-safe string interner.
///
/// Cloning is cheap (`Arc` bump) and clones share the same backing store, so a
/// `Symbol` produced on one worker thread is valid and comparable everywhere.
#[derive(Clone)]
pub struct Interner {
    inner: Arc<ThreadedRodeo<Spur, FxBuildHasher>>,
    names: Arc<Names>,
}

/// The text and the hash of each symbol by its number, filled when first asked for. Passes ask
/// for both at almost every node, and `inner` would look the symbol up in a hash table.
#[derive(Default)]
struct Names {
    /// Each chunk is twice as long as the one before, so that no entry ever moves.
    chunks: [OnceLock<Box<[OnceLock<Name>]>>; 23],
}

struct Name {
    text: Box<str>,
    hash: u64,
}

impl Names {
    const FIRST_CHUNK: usize = 1024;

    fn slot(&self, symbol: Symbol) -> &OnceLock<Name> {
        let at = symbol.into_usize() + Self::FIRST_CHUNK;
        let chunk = (at / Self::FIRST_CHUNK).ilog2() as usize;
        let size = Self::FIRST_CHUNK << chunk;
        let slots = self.chunks[chunk]
            .get_or_init(|| std::iter::repeat_with(OnceLock::new).take(size).collect());
        &slots[at - size]
    }
}

impl Default for Interner {
    fn default() -> Self {
        Self::new()
    }
}

impl Interner {
    pub fn new() -> Self {
        Interner {
            inner: Arc::new(ThreadedRodeo::with_hasher(FxBuildHasher)),
            names: Arc::default(),
        }
    }

    /// Intern `s`, returning its stable [`Symbol`].
    pub fn intern(&self, s: &str) -> Symbol {
        self.inner.get_or_intern(s)
    }

    /// The [`Symbol`] of `s` if it was interned before; never interns.
    pub fn get(&self, s: &str) -> Option<Symbol> {
        self.inner.get(s)
    }

    /// Resolve a [`Symbol`] back to its string. Panics if the symbol came from a
    /// different interner (a programming error).
    pub fn resolve(&self, sym: Symbol) -> &str {
        &self.name(sym).text
    }

    /// A content hash of a symbol's string (FNV-1a). Stable across runs — unlike
    /// the interner-assigned id — so it is safe to use in reproducible
    /// fingerprints even though lowering interns in parallel.
    pub fn symbol_hash(&self, sym: Symbol) -> u64 {
        self.name(sym).hash
    }

    fn name(&self, symbol: Symbol) -> &Name {
        self.names.slot(symbol).get_or_init(|| {
            let text = self.inner.resolve(&symbol);
            Name {
                text: text.into(),
                hash: stable_symbol_hash(text),
            }
        })
    }
}

/// FNV-1a 64-bit offset basis — the hash accumulator seed.
pub const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;

/// FNV-1a 64-bit prime — the per-step multiplier.
pub const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// FNV-1a 64-bit content hash of a string — the canonical "stable symbol hash" used
/// wherever a string's identity must survive across runs and across crates: the lowering's
/// string-literal hash ([`Il`](crate::Il) `LitStr`/`Seq` tags) and every detector that
/// compares a literal hash against a known name (`"asList"`, `"go_literal_zero_map"`, …).
/// All those comparisons rely on this being one definition, so it lives here in `nose-il`
/// rather than being re-derived per crate.
pub const fn stable_symbol_hash(name: &str) -> u64 {
    let mut h = FNV_OFFSET_BASIS;
    let bytes = name.as_bytes();
    let mut idx = 0;
    while idx < bytes.len() {
        h = (h ^ bytes[idx] as u64).wrapping_mul(FNV_PRIME);
        idx += 1;
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_in_every_chunk_keep_their_text_and_hash() {
        let interner = Interner::new();
        let names = (0..10_000).map(|i| format!("n{i}")).collect::<Vec<_>>();
        let symbols = names.iter().map(|name| interner.intern(name));
        let symbols = symbols.collect::<Vec<_>>();
        let other = interner.clone();
        for (name, &symbol) in names.iter().zip(&symbols).rev() {
            assert_eq!(other.resolve(symbol), name);
            assert_eq!(interner.symbol_hash(symbol), stable_symbol_hash(name));
        }
    }
}
