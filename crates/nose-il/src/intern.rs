//! String interning. Identifiers, field names, and canonical-builtin names are
//! interned to a single [`Symbol`] (a 4-byte `Copy` key) so that name equality
//! across files is a cheap integer compare — important for detection at scale.

use lasso::{Key, Spur, ThreadedRodeo};
use rustc_hash::FxBuildHasher;
use std::sync::Arc;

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
        self.inner.resolve(&sym)
    }

    /// A content hash of a symbol's string (FNV-1a). Stable across runs — unlike
    /// the interner-assigned id — so it is safe to use in reproducible
    /// fingerprints even though lowering interns in parallel.
    pub fn symbol_hash(&self, sym: Symbol) -> u64 {
        stable_symbol_hash(self.resolve(sym))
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
