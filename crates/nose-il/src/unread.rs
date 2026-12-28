//! Source text that lowering saw but that no IL node stands for.
use crate::intern::{FNV_OFFSET_BASIS, FNV_PRIME};
use crate::{stable_symbol_hash, Il, Lang, Span};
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
    /// The use of a name that was imported from a place relative to the file. The text is the
    /// [`ImportBase::code`].
    Place,
}

/// The high half of [`builtin_decoration`] and of [`scoped_decoration`].
const BUILTIN_DECORATION: u64 = 0xDEC0_AA7E;
const SCOPED_DECORATION: u64 = 0xDEC0_5C0E;

/// What stands at the start of a function whose decorators, joined in `text`, lowering knows.
pub fn builtin_decoration(text: &[u8]) -> u64 {
    let text = String::from_utf8_lossy(text);
    BUILTIN_DECORATION << 32 | stable_symbol_hash(&text) >> 32
}

/// The same for decorators that mean the same everywhere in their scope, whatever that is.
pub fn scoped_decoration(text: &str) -> u64 {
    SCOPED_DECORATION << 32 | stable_symbol_hash(text) >> 32
}

pub fn is_scoped_decoration(piece: &UnreadSource) -> bool {
    piece.kind == UnreadKind::Binding && piece.text >> 32 == SCOPED_DECORATION
}

pub fn is_builtin_decoration(piece: &UnreadSource) -> bool {
    piece.kind == UnreadKind::Binding && piece.text >> 32 == BUILTIN_DECORATION
}

/// The places that relative imports of a unit start from. Another unit imports the same only if
/// these places are the same. The file itself is not named here: what lowering finds out is kept
/// apart from where a project lies.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub struct ImportBase {
    /// The directory of the file, or one more than this many levels above it.
    directory: Option<u8>,
    /// The root of a Rust crate.
    in_crate: bool,
    /// The file itself.
    file: bool,
}

impl ImportBase {
    pub const CRATE: Self = Self {
        directory: None,
        in_crate: true,
        file: false,
    };
    pub const FILE: Self = Self {
        directory: None,
        in_crate: false,
        file: true,
    };

    /// `levels` above the directory of the file.
    pub fn above(levels: usize) -> Self {
        Self {
            directory: Some(levels.min(0xFF) as u8),
            in_crate: false,
            file: false,
        }
    }

    pub fn code(self) -> u64 {
        let directory = self.directory.map_or(0, |levels| 1 + u64::from(levels));
        directory << 2 | u64::from(self.in_crate) << 1 | u64::from(self.file)
    }

    fn add(&mut self, code: u64) {
        let levels = (code >> 2).checked_sub(1).map(|levels| levels as u8);
        // The same directory has the same directories above it.
        self.directory = match (self.directory, levels) {
            (Some(one), Some(other)) => Some(one.min(other)),
            (one, other) => one.or(other),
        };
        self.in_crate |= code & 2 != 0;
        self.file |= code & 1 != 0;
    }

    /// A hash of the places, seen from the file at `path`; 0 if there are none.
    pub fn places(self, path: &str) -> u64 {
        if self == Self::default() {
            return 0;
        }
        let parts: Vec<&str> = path.split(['/', '\\']).collect();
        let directories = &parts[..parts.len() - 1];
        let mut hash = self.code();
        let mut fold = |parts: &[&str]| {
            hash = unread_hash(hash, parts.len() as u64);
            for part in parts {
                hash = unread_hash(hash, stable_symbol_hash(part));
            }
        };
        if let Some(levels) = self.directory {
            fold(&directories[..directories.len().saturating_sub(levels.into())]);
        }
        if self.in_crate {
            let source = directories.iter().rposition(|&part| part == "src");
            fold(&directories[..source.unwrap_or(directories.len())]);
        }
        if self.file {
            fold(&parts);
        }
        hash
    }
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
    pub imports: ImportBase,
    /// What the values leave out about `await` and the like; whoever computes the values adds it.
    pub protocol: u64,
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
            if piece.kind == UnreadKind::Place {
                digest.imports.add(piece.text);
                continue;
            }
            let hash = match piece.kind {
                UnreadKind::Binding => &mut digest.binding,
                UnreadKind::Meaning => &mut digest.meaning,
                UnreadKind::Assumed | UnreadKind::Place => &mut digest.assumed,
            };
            *hash = unread_hash(*hash, piece.text);
        }
        digest
    }

    /// Add what the source of `definitions` says, from which the unit at `range` takes values.
    /// Its `unused` parameters have no part in them.
    pub fn add_outside(
        &mut self,
        il: &Il,
        range: (u32, u32),
        unused: &[Span],
        definitions: &[(u32, u32)],
    ) {
        let is_unused = |at: u32| {
            unused
                .iter()
                .any(|s| (s.start_byte..s.end_byte).contains(&at))
        };
        let is_number = |text: u64| {
            let others = ["string", "String", "str", "boolean", "Bool"].into_iter();
            // In C a `bool` is a number.
            let mut others = others.chain((il.meta.lang != Lang::C).then_some("bool"));
            !others.any(|other| stable_symbol_hash(other) == text)
        };
        let types = |(start, end): (u32, u32)| {
            let first = il.unread.partition_point(|piece| piece.start_byte < start);
            let inside = il.unread[first..].iter();
            let inside = inside.take_while(move |it| it.start_byte < end);
            let types = inside.filter(|it| it.kind == UnreadKind::Meaning);
            let types = types.filter(|it| !is_unused(it.start_byte));
            types.map(|it| it.text).filter(|&text| is_number(text))
        };
        for &(start, end) in definitions {
            let definition = (statement_start(il, start), end);
            let outside = Self::of(&il.unread, definition, &[], None);
            // With one type in all, nothing converts a number on its way.
            let first = types(range).next();
            let mut all = types(definition).chain(types(range));
            if outside.meaning != 0 && !all.all(|it| Some(it) == first) {
                self.meaning = unread_hash(self.meaning, outside.meaning);
            }
            let others = [
                (&mut self.binding, outside.binding),
                (&mut self.assumed, outside.assumed),
            ];
            for (own, other) in others {
                if other != 0 {
                    *own = unread_hash(*own, other);
                }
            }
        }
    }
}

/// Where the statement around `at` starts: the type in `static final double K = 3;` stands before
/// what the IL has of it.
fn statement_start(il: &Il, at: u32) -> u32 {
    let source = il.source.as_deref();
    let before = source.and_then(|source| source.bytes().get(..at as usize));
    let ends = |byte: &u8| matches!(byte, b';' | b'{' | b'}' | b'\n');
    let start = before.and_then(|before| before.iter().rposition(ends));
    start.map_or(0, |start| start as u32 + 1)
}

/// Fold `next` into the hash of what came before it.
pub fn unread_hash(before: u64, next: u64) -> u64 {
    ((before ^ FNV_OFFSET_BASIS).rotate_left(23) ^ next).wrapping_mul(FNV_PRIME | 1 << 63)
}
