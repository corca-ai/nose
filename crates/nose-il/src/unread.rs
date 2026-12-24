//! Source text that lowering saw but that no IL node stands for.
use crate::intern::{FNV_OFFSET_BASIS, FNV_PRIME};
use crate::Span;
use serde::{Deserialize, Serialize};

/// What unread source text says, as far as an equality claim depends on it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum UnreadKind {
    /// How arguments reach the parameters: a default, `*rest`, a keyword-only marker.
    Binding,
    /// Anything else the language gives a meaning, above all a type.
    Meaning,
}

/// One piece of unread source, in source order.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct UnreadSource {
    pub start_byte: u32,
    pub kind: UnreadKind,
    /// Content hash of the text.
    pub text: u64,
}

/// The unread source of one unit. Equal values prove equal behaviour only together with this.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub struct UnreadDigest {
    pub binding: u64,
    pub meaning: u64,
}

impl UnreadDigest {
    /// Digest the pieces that start in `start..end`; `pieces` is in source order. What the type
    /// of an unused parameter says is left out.
    pub fn of(pieces: &[UnreadSource], start: u32, end: u32, unused: &[Span]) -> Self {
        let first = pieces.partition_point(|piece| piece.start_byte < start);
        let mut digest = Self::default();
        for piece in pieces[first..].iter().take_while(|p| p.start_byte < end) {
            let inside = |s: &Span| (s.start_byte..s.end_byte).contains(&piece.start_byte);
            if piece.kind == UnreadKind::Meaning && unused.iter().any(inside) {
                continue;
            }
            let hash = match piece.kind {
                UnreadKind::Binding => &mut digest.binding,
                UnreadKind::Meaning => &mut digest.meaning,
            };
            *hash = unread_hash(*hash, piece.text);
        }
        digest
    }
}

/// Fold `next` into the hash of what came before it.
pub fn unread_hash(before: u64, next: u64) -> u64 {
    ((before ^ FNV_OFFSET_BASIS).rotate_left(23) ^ next).wrapping_mul(FNV_PRIME | 1 << 63)
}
