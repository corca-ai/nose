//! Go → raw IL lowering.
//!
//! Convergence-friendly lowering: `x++`/`x op= y` desugar to assignments; the
//! several `for` forms map to the unified `Loop`; Go concurrency/channel
//! constructs stay as source-backed protocol boundaries; `switch` becomes an
//! `if`/`else if` chain; `true`/`false`/`nil` identifiers become literals.

use crate::lower::{first_named_non_comment, last_named_non_comment, Lowering, SwitchArm};
use nose_il::{
    Builtin, FileId, Il, Interner, Lang, LitClass, LoopKind, NodeId, NodeKind, Op, Payload,
    SourceProtocolKind, Span,
};
use tree_sitter::Node as TsNode;

mod assignments;
mod control;
mod expressions;
mod functions;
mod outer_names;
mod statements;

use self::{
    assignments::*, control::*, expressions::*, functions::*, outer_names::*, statements::*,
};

pub(super) fn is_type_surface_kind(kind: &str) -> bool {
    matches!(
        kind,
        "nil"
            | "array_type"
            | "channel_type"
            | "function_type"
            | "generic_type"
            | "interface_type"
            | "map_type"
            | "parenthesized_type"
            | "pointer_type"
            | "qualified_type"
            | "slice_type"
            | "struct_type"
            | "type_arguments"
            | "type_elem"
            | "type_identifier"
            | "type_instantiation_expression"
    )
}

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
        crate::lower::grammar::GO,
        || tree_sitter_go::LANGUAGE.into(),
        Lang::Go,
        lower_source,
    )
}

#[cfg(test)]
mod tests;
