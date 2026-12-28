//! Statement, block, loop, and local-reduction processing for value-graph construction.
//!
//! proof-obligation: normalize.control_flow.guard_returns
//! proof-obligation: normalize.value_graph.bool_reduce
// proof-claim: nose.claim.normalize.value_graph.bool_reduce

mod block_return;
mod containers;
mod entry;
mod guards;
pub(in crate::value_graph) use guards::branch_returns;
mod iteration_exits;
mod live_out;
mod loop_idioms;
mod loop_order;
mod loop_results;
mod loop_updates;
mod loops;
mod rebinding;
mod reductions;
pub(in crate::value_graph) mod returns;
mod statements;
mod static_errors;
mod try_stmt;

pub(in crate::value_graph) use iteration_exits::IterationExit;
