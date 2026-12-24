//! Pairs of functions that return different results or raise different errors for some input,
//! next to pairs that must keep converging. Each source holds the two functions of one pair.

use super::*;
use nose_il::NodeKind;

#[path = "runtime_divergence/call_results.rs"]
mod call_results;
#[path = "runtime_divergence/declared_names.rs"]
mod declared_names;
#[path = "runtime_divergence/error_paths.rs"]
mod error_paths;
#[path = "runtime_divergence/field_stores.rs"]
mod field_stores;
#[path = "runtime_divergence/guarded_operands.rs"]
mod guarded_operands;
#[path = "runtime_divergence/index_ranges.rs"]
mod index_ranges;
#[path = "runtime_divergence/iteration_exits.rs"]
mod iteration_exits;
#[path = "runtime_divergence/loop_updates.rs"]
mod loop_updates;
#[path = "runtime_divergence/nested_sources.rs"]
mod nested_sources;
#[path = "runtime_divergence/same_behavior.rs"]
mod same_behavior;
#[path = "runtime_divergence/same_calls.rs"]
mod same_calls;
#[path = "runtime_divergence/state_reads.rs"]
mod state_reads;

type Pair = (&'static str, Lang, &'static str);

fn normalized(i: &Interner, src: &str, lang: Lang) -> nose_il::Il {
    let il = nose_frontend::lower_source(FileId(0), "t", src.as_bytes(), lang, i).unwrap();
    normalize(&il, i, &NormalizeOptions::default())
}

/// Whether the first two functions of `src` have equal fingerprints.
fn functions_merge(src: &str, lang: Lang) -> bool {
    let i = Interner::new();
    let n = normalized(&i, src, lang);
    let mut fps = n
        .units
        .iter()
        .filter(|u| matches!(u.kind, UnitKind::Function | UnitKind::Method))
        .map(|u| nose_normalize::value_fingerprint(&n, u.root, &i));
    let (a, b) = (fps.next().unwrap(), fps.next().unwrap());
    assert!(!a.is_empty(), "an empty fingerprint proves nothing: {src}");
    a == b
}

fn assert_all(pairs: &[Pair], merge: bool) {
    let wrong: Vec<&str> = pairs
        .iter()
        .filter(|&&(_, lang, src)| functions_merge(src, lang) != merge)
        .map(|&(id, _, _)| id)
        .collect();
    assert!(wrong.is_empty(), "expected merge={merge} for {wrong:?}");
}

#[test]
fn loop_updates_stay_apart() {
    assert_all(loop_updates::LOOP_UPDATES, false);
}

#[test]
fn call_results_stay_apart() {
    assert_all(call_results::CALL_RESULTS, false);
}

#[test]
fn reads_across_effects_stay_apart() {
    assert_all(state_reads::STATE_READS, false);
}

#[test]
fn names_without_a_value_stay_apart() {
    assert_all(declared_names::DECLARED_NAMES, false);
}

#[test]
fn temporaries_around_calls_and_reads_converge() {
    assert_all(same_calls::SAME_CALLS, true);
}

#[test]
fn guarded_operands_stay_apart() {
    assert_all(guarded_operands::GUARDED_OPERANDS, false);
}

#[test]
fn index_ranges_stay_apart() {
    assert_all(index_ranges::INDEX_RANGES, false);
}

#[test]
fn nested_sources_stay_apart() {
    assert_all(nested_sources::NESTED_SOURCES, false);
}

#[test]
fn error_paths_stay_apart() {
    assert_all(error_paths::ERROR_PATHS, false);
}

#[test]
fn iteration_exits_stay_apart() {
    assert_all(iteration_exits::ITERATION_EXITS, false);
}

#[test]
fn field_stores_stay_apart() {
    assert_all(field_stores::FIELD_STORES, false);
}

#[test]
fn same_behavior_still_converges() {
    assert_all(same_behavior::SAME_BEHAVIOR, true);
}

/// Fingerprint of the first loop, taken on its own as the detector does for a fragment.
fn loop_fragment(src: &str) -> Vec<u64> {
    outer_fragment(src, NodeKind::Loop)
}

/// Children come before their parent, so the last fragment is the outermost one.
fn outer_fragment(src: &str, kind: NodeKind) -> Vec<u64> {
    let i = Interner::new();
    let n = normalized(&i, src, Lang::Go);
    let root = (0..n.nodes.len() as u32)
        .map(NodeId)
        .rfind(|&id| n.kind(id) == kind)
        .unwrap();
    nose_normalize::value_fingerprint(&n, root, &i)
}

fn collecting_loop(field: &str, tail: &str) -> String {
    format!(
        "package p\nfunc f(first *E, now int) []K {{\n\tout := []K{{}}\n\tfor e := first; e != nil; e = e.next {{\n\t\tif e.expires < now {{\n\t\t\tcontinue\n\t\t}}\n\t\tout = append(out, e.{field})\n\t}}\n{tail}\treturn out\n}}\n"
    )
}

#[test]
fn loop_fragment_observes_the_values_it_leaves_behind() {
    let keys = loop_fragment(&collecting_loop("key", ""));
    assert_ne!(keys, loop_fragment(&collecting_loop("value", "")));
    // The code after a fragment is not part of it.
    assert_eq!(
        keys,
        loop_fragment(&collecting_loop("key", "\tsave(out, now)\n"))
    );
}

/// An `if` that runs `body`; what follows it reads `q`.
fn branch_around(body: &str) -> Vec<u64> {
    let src = format!(
        "package p\nfunc f(q []rune, a R, b R) []rune {{\n\tif a.ready(b) {{\n{body}\n\t}}\n\treturn q\n}}\n"
    );
    outer_fragment(&src, NodeKind::If)
}

#[test]
fn fragment_shows_when_it_assigns_an_outer_variable() {
    let reset_if = |test: &str| branch_around(&format!("if {test} {{\nq = nil\n}}\nuse(b)"));
    let reset = reset_if("a != b");
    assert!(!reset.is_empty());
    assert_ne!(reset, reset_if("a == b"));
    assert_ne!(reset, branch_around("q = nil\nuse(b)"));
    assert_eq!(reset, reset_if("b != a"));
    // A temporary that the branch uses itself is not one of its results.
    assert_eq!(
        branch_around("if a != b {\nt := load(a)\nuse(t)\n}\nuse(b)"),
        branch_around("if a != b {\nuse(load(a))\n}\nuse(b)"),
    );
}

/// How many values of the function `a` are missing in the function `b`.
fn values_only_in(a: &str, b: &str) -> usize {
    let i = Interner::new();
    let values = |src: &str| {
        let n = normalized(&i, src, Lang::Python);
        nose_normalize::value_fingerprint(&n, n.units[0].root, &i)
    };
    let (mut own, mut other) = (values(a), values(b));
    own.retain(|value| match other.iter().position(|v| v == value) {
        Some(at) => {
            other.swap_remove(at);
            false
        }
        None => true,
    });
    own.len()
}

/// Two tests of different events are still similar, although each holds a different call.
#[test]
fn position_of_a_call_costs_no_shared_values() {
    let test = |event: &str| {
        format!("def f(bus, seen):\n    s = bus.{event}(seen)\n    post(bus)\n    check(seen)\n    s.stop()\n")
    };
    // The method, its call, `stop`, the call of that, and the statement around it.
    assert_eq!(values_only_in(&test("opened"), &test("closed")), 5);
    // `assert` is not lowered, so nothing exact is claimed here and no position is recorded.
    let asserted = |call: &str| format!("def f(a):\n    x = {call}(a)\n    assert x == 1\n");
    assert_eq!(values_only_in(&asserted("load"), &asserted("read")), 0);
}
