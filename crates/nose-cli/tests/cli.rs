//! End-to-end CLI tests: run the built `nose` binary against temp projects and
//! check user-visible behavior.

#[path = "cli/support/mod.rs"]
mod support;

pub(crate) use support::*;

#[path = "cli/cache.rs"]
mod cache;
#[path = "cli/call_order.rs"]
mod call_order;
#[path = "cli/commands.rs"]
mod commands;
#[path = "cli/declaration_surfaces.rs"]
mod declaration_surfaces;
#[path = "cli/exact_fragments.rs"]
mod exact_fragments;
#[path = "cli/exact_meanings.rs"]
mod exact_meanings;
#[path = "cli/exact_names.rs"]
mod exact_names;
#[path = "cli/exact_operands.rs"]
mod exact_operands;
#[path = "cli/generated_surfaces.rs"]
mod generated_surfaces;
#[path = "cli/hidden_copies.rs"]
mod hidden_copies;
#[path = "cli/initial_values.rs"]
mod initial_values;
#[path = "cli/left_out_source.rs"]
mod left_out_source;
#[path = "cli/modes.rs"]
mod modes;
#[path = "cli/operand_writes.rs"]
mod operand_writes;
#[path = "cli/outer_names.rs"]
mod outer_names;
#[path = "cli/query_base.rs"]
mod query_base;
#[path = "cli/same_source.rs"]
mod same_source;
#[path = "cli/semantic_boundaries.rs"]
mod semantic_boundaries;
#[path = "cli/semantic_core.rs"]
mod semantic_core;
#[path = "cli/semantic_idioms.rs"]
mod semantic_idioms;
#[path = "cli/state_order.rs"]
mod state_order;
#[path = "cli/unmodeled_constructs.rs"]
mod unmodeled_constructs;
#[path = "cli/verify_coverage.rs"]
mod verify_coverage;
#[path = "cli/watch.rs"]
mod watch;

#[path = "cli/whole_file_copies.rs"]
mod whole_file_copies;

#[path = "cli/review_regressions.rs"]
mod review_regressions;

#[path = "analysis_changes.rs"]
mod analysis_changes;
#[path = "exploration_ux.rs"]
mod exploration_ux;
