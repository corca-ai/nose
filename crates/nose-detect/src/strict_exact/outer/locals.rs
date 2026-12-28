//! Where in the source of a function a name stands for one of its variables. Outside of the
//! closure or block that has `a`, an `a` in code that nose does not read is another one.
use super::*;
use nose_il::Variable;
use rustc_hash::FxHashMap;

type Range = (u32, u32);

#[derive(Default)]
pub(super) struct Locals<'a> {
    /// The places of each name that are those of a variable, and whether that is stored to and has
    /// no other name.
    of_names: FxHashMap<&'a str, Vec<(Range, bool)>>,
    /// The names that the function has from outside.
    around: FxHashSet<&'a str>,
}

/// A variable, by each name that the source has for it.
type Named<'a> = (Variable, Option<&'a str>);

impl<'a> Locals<'a> {
    pub(super) fn of(il: &'a Il, interner: &'a Interner, root: NodeId) -> Self {
        let mut variables: FxHashMap<Named<'_>, (Range, bool)> = FxHashMap::default();
        let mut names: FxHashMap<Variable, u32> = FxHashMap::default();
        let mut found = Self::default();
        let mut scopes = Vec::new();
        let mut stored = FxHashSet::default();
        for (node, variable) in il.mentions(root) {
            let kind = il.kind(node);
            let span = il.node(node).span;
            let range = (span.start_byte, span.end_byte);
            if limits_names(il.meta.lang, kind) {
                scopes.push(range);
            }
            if let NodeKind::Assign | NodeKind::Loop = kind {
                note_targets(il, il.children(node).first(), &mut stored);
            }
            match (kind, il.node(node).payload, variable) {
                (NodeKind::Var | NodeKind::Param, Payload::Cid(_), Some(variable)) => {
                    let name = variable_name(il, node);
                    let is_stored = kind == NodeKind::Param || stored.contains(&node);
                    let known = variables.entry((variable, name)).or_insert_with(|| {
                        *names.entry(variable).or_default() += 1;
                        (range, is_stored)
                    });
                    known.0 .0 = known.0 .0.min(range.0);
                    known.0 .1 = known.0 .1.max(range.1);
                    known.1 |= is_stored;
                }
                (NodeKind::Var, Payload::Name(name), None) => {
                    found.around.insert(interner.resolve(name));
                }
                _ => {}
            }
        }
        let scopes = Scopes::of(scopes);
        for ((variable, name), (range, is_stored)) in variables {
            let Some(name) = name else { continue };
            let (mut start, end) = scopes.around(range);
            // Before `let a = 1` or, in Ruby, `a = 1`, the name is another one.
            if il.meta.lang != Lang::Python {
                start = range.0;
            }
            let is_plain = is_stored && names[&variable] == 1;
            let places = found.of_names.entry(name).or_default();
            places.push(((start, end), is_plain));
        }
        found
    }

    /// Whether `name` stands for a variable of the function at the byte `at` of the file.
    pub(super) fn has(&self, name: &str, at: u32) -> bool {
        let places = self.of_names.get(name);
        places.is_some_and(|it| {
            it.iter()
                .any(|((start, end), _)| (*start..*end).contains(&at))
        })
    }

    /// The names that stand for nothing but variables of the function in its `text`, which starts
    /// at the byte `start` of the file.
    pub(super) fn only(&self, lang: Lang, text: &str, start: u32) -> FxHashSet<&'a str> {
        let whole = |places: &[(Range, bool)]| {
            let end = start + text.len() as u32;
            places.iter().any(|(range, _)| range.1 >= end)
        };
        let own = self.of_names.iter().filter(|(name, places)| {
            !self.around.contains(*name) && places.iter().all(|(_, is_plain)| *is_plain)
        });
        let mut names: FxHashSet<&str> = own.clone().map(|(name, _)| *name).collect();
        if own.clone().any(|(_, places)| !whole(places)) {
            let is_code = every_name::code(lang, text);
            for (at, word) in same_source::words(text) {
                if is_code[at] && names.contains(word) && !self.has(word, start + at as u32) {
                    names.remove(word);
                }
            }
        }
        names
    }
}

fn limits_names(lang: Lang, kind: NodeKind) -> bool {
    match kind {
        NodeKind::Func | NodeKind::Lambda => true,
        NodeKind::Block | NodeKind::Loop | NodeKind::If | NodeKind::Try => {
            !matches!(lang, Lang::Python | Lang::Ruby)
        }
        _ => false,
    }
}

fn note_targets(il: &Il, target: Option<&NodeId>, stored: &mut FxHashSet<NodeId>) {
    let mut targets: Vec<NodeId> = target.copied().into_iter().collect();
    while let Some(target) = targets.pop() {
        match il.kind(target) {
            NodeKind::Var => _ = stored.insert(target),
            NodeKind::Seq => targets.extend(il.children(target)),
            _ => {}
        }
    }
}

/// The name of a local variable where `node` uses it or, for a parameter, declares it.
/// `cid_names` does not tell: the variables of each function are numbered from 0.
fn variable_name(il: &Il, node: NodeId) -> Option<&str> {
    let span = il.node(node).span;
    let source = il.source.as_deref()?.bytes();
    let text = source.get(span.start_byte as usize..span.end_byte as usize)?;
    let text = std::str::from_utf8(text).ok()?;
    if il.kind(node) != NodeKind::Param {
        let is_word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$');
        return (!text.is_empty() && text.chars().all(is_word)).then_some(text);
    }
    let text = text.split(['=', '[']).next()?;
    let mut words = same_source::words(text).map(|(_, word)| word);
    match il.meta.lang {
        Lang::C | Lang::Java => words.last(),
        _ => words.find(|word| !matches!(*word, "mut" | "ref" | "var" | "let" | "inout")),
    }
}

/// Ranges that hold one another, in the order of the source, each with the one around it.
struct Scopes(Vec<(Range, Option<usize>)>);

impl Scopes {
    fn of(mut ranges: Vec<Range>) -> Self {
        ranges.sort_unstable_by_key(|&(start, end)| (start, std::cmp::Reverse(end)));
        let mut scopes: Vec<(Range, Option<usize>)> = Vec::with_capacity(ranges.len());
        for range in ranges {
            let mut around = scopes.len().checked_sub(1);
            while let Some(outer) = around.filter(|&outer| scopes[outer].0 .1 < range.1) {
                around = scopes[outer].1;
            }
            scopes.push((range, around));
        }
        Self(scopes)
    }

    /// The smallest scope around `range`.
    fn around(&self, range: Range) -> Range {
        let before = self.0.partition_point(|(scope, _)| scope.0 <= range.0);
        let mut at = before.checked_sub(1);
        while let Some(scope) = at {
            let (scope, around) = self.0[scope];
            if scope.1 >= range.1 {
                return scope;
            }
            at = around;
        }
        range
    }
}
