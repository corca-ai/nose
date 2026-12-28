//! What the names in a file stand for, as far as its declarations tell.
//!
//! Two functions in different files do the same with a name if it stands for the same thing in
//! both. The IL keeps the functions, but not the type of a field, the parents of a class or the
//! package, so the frontend notes them here.
use serde::{Deserialize, Serialize};

/// A place in the source that defines names: the body of a type or a whole file.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct NameScope {
    pub start: u32,
    pub end: u32,
    /// The scope around this one; the file is its own.
    pub parent: u32,
    /// Hash of the name of the type, 0 for a file.
    pub owner: u64,
    /// What the type is called in other files, or 0 if that is unknown.
    pub identity: u64,
    /// The type parameters and their bounds. For a Java file, the static imports of all members.
    pub terms: u64,
    pub beyond: Beyond,
    /// Sorted by name. A name has several definitions if it is overloaded.
    pub names: Vec<Definition>,
}

/// Where a name that a scope does not define can come from besides the scopes around it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Beyond {
    Nowhere,
    /// From the parent types, the package or the imports with this hash.
    From(u64),
    /// From another file in the same directory, in the package with this hash.
    Directory(u64),
    Unknown,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Definition {
    /// Hash of the name.
    pub name: u64,
    pub kind: DefinitionKind,
}

/// What a name stands for. Equal hashes mean the same thing in every file.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum DefinitionKind {
    /// A type, or something else that no variable hides.
    Type(u64),
    /// Something imported.
    Import(u64),
    Constant(u64),
    /// A constant of the type around it, which these bytes declare.
    Member(u32, u32),
    /// A field with this type, which the receiver holds.
    Field(u64),
    /// The function that starts at this byte.
    Function(u32),
    /// Something of this file alone, such as a variable that is no field.
    Unknown,
}

impl NameScope {
    pub fn new((start, end): (u32, u32), parent: u32) -> Self {
        Self {
            start,
            end,
            parent,
            owner: 0,
            identity: 0,
            terms: 0,
            beyond: Beyond::Nowhere,
            names: Vec::new(),
        }
    }

    pub fn define(&mut self, name: u64, kind: DefinitionKind) {
        self.names.push(Definition { name, kind });
    }

    /// All definitions of a name.
    pub fn definitions(&self, name: u64) -> &[Definition] {
        let first = self.names.partition_point(|it| it.name < name);
        let count = self.names[first..].partition_point(|it| it.name == name);
        &self.names[first..first + count]
    }

    pub fn contains(&self, (start, end): (u32, u32)) -> bool {
        self.start <= start && end <= self.end
    }
}

/// The innermost scope around a range and the ones around that; `scopes` is in source order.
pub fn scopes_around(
    scopes: &[NameScope],
    range: (u32, u32),
) -> impl Iterator<Item = &NameScope> + '_ {
    let last = scopes.partition_point(|scope| scope.start <= range.0);
    let mut next = last.checked_sub(1);
    let up = move |scopes: &[NameScope], at: usize| {
        let parent = scopes[at].parent as usize;
        (parent != at).then_some(parent)
    };
    while let Some(at) = next.filter(|&at| !scopes[at].contains(range)) {
        next = up(scopes, at);
    }
    std::iter::from_fn(move || {
        let at = next?;
        next = up(scopes, at);
        Some(&scopes[at])
    })
}
