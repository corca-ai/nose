//! Raw syntactic containment travels with token streams, including syntax-only runs.
use crate::EnclosingUnit;
use nose_il::{Il, Interner, UnitKind};

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct Container {
    kind: UnitKind,
    name: Option<String>,
    start: u32,
    end: u32,
}

pub(super) fn collect(il: &Il, interner: &Interner) -> Vec<Container> {
    let mut containers = il
        .units
        .iter()
        .filter(|unit| {
            matches!(
                unit.kind,
                UnitKind::Function | UnitKind::Method | UnitKind::Class
            )
        })
        .map(|unit| {
            let span = il.node(unit.root).span;
            Container {
                kind: unit.kind,
                name: unit.name.map(|name| interner.resolve(name).to_string()),
                start: span.start_line,
                end: span.end_line,
            }
        })
        .collect::<Vec<_>>();
    containers.sort_by_key(|unit| (unit.end.saturating_sub(unit.start), unit.start));
    containers
}

pub(super) fn enclosing(
    containers: &[Container],
    path: &str,
    start: u32,
    end: u32,
) -> Option<EnclosingUnit> {
    let container = containers
        .iter()
        .find(|unit| unit.start <= start && unit.end >= end)?;
    let mut enclosing = EnclosingUnit {
        file: path.into(),
        start_line: container.start,
        end_line: container.end,
        kind: container.kind,
        name: container.name.clone(),
        unit_key: String::new(),
    };
    enclosing.refresh_unit_key();
    Some(enclosing)
}

/// Is a run test code? One that crosses declarations is when every declaration it
/// touches is, which `attach_enclosing_units` also decides for structural units.
pub(super) fn in_tests(
    containers: &[Container],
    test_spans: &[(u32, u32)],
    (start, end): (u32, u32),
) -> bool {
    let tested = |start: u32, end: u32| {
        test_spans
            .iter()
            .any(|&(from, to)| from <= start && end <= to)
    };
    if tested(start, end) {
        return true;
    }
    if test_spans.is_empty() || containers.iter().any(|c| c.start <= start && end <= c.end) {
        return false;
    }
    let mut touched = containers
        .iter()
        .filter(|c| c.start <= end && start <= c.end)
        .peekable();
    touched.peek().is_some() && touched.all(|c| tested(c.start, c.end))
}
