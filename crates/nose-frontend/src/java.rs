//! Java → raw IL lowering.
//!
//! Convergence-friendly lowering: `x op= y` / `x++` desugar to assignments; the
//! `for`, enhanced-for, `while`, and `do` forms map to the unified `Loop` (a `do` body runs
//! before its first test);
//! `switch` becomes an `if`/`else if` chain; `class`/`interface`/`enum` become
//! class-like units and `method`/`constructor` become function units. Type
//! annotations and generics are not modeled (Java is statically typed).

use crate::lower::{
    common_bin_op, first_named_non_comment, is_comparison, is_hex_or_binary,
    last_named_non_comment, Lowering, NumberUse,
};
use nose_il::{
    stable_symbol_hash, EvidenceAnchor, EvidenceKind, FileId, Il, ImportEvidenceKind, Interner,
    Lang, LitClass, LoopKind, NodeId, NodeKind, Op, Payload, RegionKind, SourceCallKind,
    SourceFactKind, SourceGranularity, Span, SymbolEvidenceKind, UnitBodyKind, UnitDomain,
    UnitDomains, UnitEvidenceFlag, UnitKind, UnitOrigin, UnitSubkind,
};
use nose_semantics::{
    library_java_collection_constructor_contract, LibraryApiCalleeContract,
    LibraryCollectionFactoryResult,
};
use tree_sitter::Node as TsNode;

mod constructors;
mod control;
mod exceptions;
mod expressions;
mod file_names;
mod items;
mod local_types;
mod outer_names;
mod this_fields;
mod type_names;

use self::{
    constructors::*, control::*, exceptions::*, expressions::*, items::*, local_types::*,
    outer_names::*, this_fields::*, type_names::*,
};
pub(crate) use self::{file_names::JavaFileNames, this_fields::JavaFieldDomains};

pub(crate) fn lower(
    file: FileId,
    path: &str,
    src: &[u8],
    interner: &Interner,
) -> anyhow::Result<Il> {
    crate::lower::lower_file(
        file,
        path,
        src,
        interner,
        crate::lower::grammar::JAVA,
        || tree_sitter_java::LANGUAGE.into(),
        Lang::Java,
        lower_items,
    )
}

#[cfg(test)]
mod tests;
