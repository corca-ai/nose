//! C → raw IL lowering.
//!
//! Convergence-friendly lowering: `x op= y` / `x++` desugar to assignments; `for`,
//! `while`, `do` map to the unified `Loop`; `switch` becomes an `if`/`else if`
//! chain; `function_definition` becomes a function unit. struct/union/enum are
//! data definitions (not unit-ified). `*p` and `&x` peel to the operand; a cast is a tag on it.

use crate::lower::{
    common_bin_op, first_named_non_comment, is_comparison, is_hex_or_binary,
    last_named_non_comment, Lowering, NumberUse,
};
use nose_il::{
    contains_c_identifier, stable_symbol_hash, Builtin, CTypeTarget, DomainEvidence,
    EvidenceAnchor, EvidenceId, EvidenceKind, FileId, Il, ImportEvidenceKind, Interner, Lang,
    LitClass, NodeId, NodeKind, Op, Payload, SourceCastKind, SourceFactKind, Span,
    TypeEvidenceKind, UnitKind, UnitSubkind,
};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tree_sitter::Node as TsNode;

const C_INCLUDE_ALIAS_READ_LIMIT: u64 = 256 * 1024;

mod expressions;
mod includes;
mod items;
mod outer_names;
mod statements;

pub(crate) use self::includes::consulted_headers;
use self::{expressions::*, includes::*, items::*, outer_names::*, statements::*};

pub(crate) fn lower(
    file: FileId,
    path: &str,
    src: &[u8],
    interner: &Interner,
) -> anyhow::Result<Il> {
    crate::lower::lower_file_with_setup(
        file,
        path,
        src,
        interner,
        crate::lower::grammar::C,
        || tree_sitter_c::LANGUAGE.into(),
        Lang::C,
        |lo| record_c_direct_include_type_aliases(path, src, lo),
        lower_items,
    )
}

#[cfg(test)]
mod tests;
