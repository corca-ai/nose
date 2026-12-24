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
    /// Text that lowering understood or took for irrelevant without keeping it, such as the type
    /// in `new Box<T>(x)` or the container of a sequence parameter. Something unknown can still
    /// tell the difference, so it counts for a unit that calls something unknown.
    Assumed,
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
    pub assumed: u64,
}

impl UnreadDigest {
    /// Digest the pieces that start in `start..end`; `pieces` is in source order. What the type
    /// of an unused parameter says is left out, and so is the `name` of the unit.
    pub fn of(
        pieces: &[UnreadSource],
        (start, end): (u32, u32),
        unused: &[Span],
        mut name: Option<u64>,
    ) -> Self {
        let first = pieces.partition_point(|piece| piece.start_byte < start);
        let mut digest = Self::default();
        for piece in pieces[first..].iter().take_while(|p| p.start_byte < end) {
            let inside = |s: &Span| (s.start_byte..s.end_byte).contains(&piece.start_byte);
            if piece.kind != UnreadKind::Binding && unused.iter().any(inside) {
                continue;
            }
            if piece.kind == UnreadKind::Assumed && name == Some(piece.text) {
                name = None;
                continue;
            }
            let hash = match piece.kind {
                UnreadKind::Binding => &mut digest.binding,
                UnreadKind::Meaning => &mut digest.meaning,
                UnreadKind::Assumed => &mut digest.assumed,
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
