//! Inner variables that hide an outer one of the same name. The IL has one variable per name and
//! function, so the last `v` of `let v = a; { let v = b; } v` would read `b`. An inner variable
//! gets a name of its own if the outer one is still needed. Alpha-renaming turns that name into a
//! variable that keeps the shape of the outer one.

use super::flat_tree::FlatTree;
use super::outer_names::{names_assigned_in, with_names, NameAt, NameUse};
use super::*;
use rustc_hash::FxHashMap;
use std::borrow::Cow;

/// The bytes where a name is visible.
pub(crate) type Scope = std::ops::Range<usize>;

/// More scopes than this inside each other share one name.
const MAX_HIDING_SCOPES: usize = 200;

/// A name in a function, in the order of the source.
struct NameSeen<'s> {
    name: &'s str,
    at: usize,
    role: NameRole,
}

enum NameRole {
    Read,
    Assigned,
    Declared(Declaration),
}

struct Declaration {
    scope: Scope,
    /// The innermost function or closure around the declaration.
    function: Scope,
    /// A parameter is a binding of its own in the IL. Any other name in a closure is not: the IL
    /// has one scope for a function and its closures.
    parameter: bool,
    /// Where the loops start that run the declaration again.
    loops: Vec<usize>,
    /// The name of a function or class, which stays as it is.
    fixed: bool,
}

impl Declaration {
    /// The declaration in `path`, the nodes around a name from the outside inwards. Without a
    /// `scope` the name is visible in the whole function.
    fn new(path: &[TsNode], names_function: bool, scope: Option<Scope>) -> Option<Self> {
        let path = match names_function {
            true => path.split_last()?.1,
            false => path,
        };
        let inside = path.iter().rposition(|node| is_function(node.kind()))?;
        let function = path[inside].byte_range();
        let is_parameter = |node: &TsNode| node.kind().contains("parameter");
        let parameter = inside + 1 == path.len() || path[inside..].iter().any(is_parameter);
        let around = match parameter {
            true => &path[inside..],
            false => path,
        };
        Some(Declaration {
            scope: scope.unwrap_or_else(|| function.clone()),
            function,
            parameter,
            loops: around
                .iter()
                .filter(|node| is_loop(node.kind()))
                .map(|node| node.start_byte())
                .collect(),
            fixed: names_function,
        })
    }
}

/// How a language finds the names of [`with_scoped_names`].
pub(crate) struct NameRules<U, S> {
    /// Tells for the kind of a node whether `name_use` can find a use for its children, names and
    /// patterns alike. Without it, `name_use` is asked for every name and nothing else.
    pub may_bind: Option<fn(&str) -> bool>,
    pub name_use: U,
    /// Gets the nodes around a declared name, from the outside inwards, and the name; `None`
    /// stands for the whole function.
    pub scope_of: S,
}

/// Lower `function` with [`name_place`] aware of the names that it assigns but does not declare. A
/// nested function decides for itself: it is a unit of its own, and a variable of the enclosing
/// function outlives it. In `lower`, [`Lowering::scoped_name`] also tells an inner variable from the outer one that it hides.
pub(crate) fn with_scoped_names<U, S, T>(
    lo: &mut Lowering,
    function: TsNode,
    rules: &NameRules<U, S>,
    lower: impl FnOnce(&mut Lowering) -> T,
) -> T
where
    U: Fn(TsNode, TsNode, Option<&str>) -> NameUse,
    S: Fn(&[TsNode], TsNode) -> Option<Scope>,
{
    // One scan serves the nested functions too, however deep they are.
    let outermost = lo.global_decls.is_empty();
    if outermost {
        let whole = lo
            .tree
            .and_then(|tree| Some((tree, tree.position(function)?)));
        match whole {
            Some((tree, root)) => scan_names(lo, tree, root, rules),
            None => scan_names(lo, &FlatTree::new(function), 0, rules),
        }
    }
    let outer = names_assigned_in(&lo.name_uses, function);
    let lowered = with_names(lo, outer, lower);
    if outermost {
        lo.hiding_scopes.clear();
    }
    lowered
}

/// Scan the function at `root` in `tree`.
fn scan_names<U, S>(lo: &mut Lowering, tree: &FlatTree, root: usize, rules: &NameRules<U, S>)
where
    U: Fn(TsNode, TsNode, Option<&str>) -> NameUse,
    S: Fn(&[TsNode], TsNode) -> Option<Scope>,
{
    let grammar = tree.nodes[root].language();
    let mut uses = Vec::new();
    let mut seen = Vec::new();
    let mut kinds = std::mem::take(&mut lo.name_kinds);
    let mut around = Vec::new();
    let mut at = root + 1;
    while at < tree.items[root].end as usize {
        let item = tree.items[at];
        if !item.is_named() {
            at = item.end as usize;
            continue;
        }
        at += 1;
        let (above, node) = (item.parent as usize, tree.nodes[at - 1]);
        let parent = tree.nodes[above];
        let is_name = kinds.of(item.kind, node).is_name;
        let asks = match rules.may_bind {
            Some(may_bind) => kinds.may_bind(tree.items[above].kind, parent, may_bind),
            None => is_name,
        };
        let field = || grammar.field_name_for_id(item.field);
        let found = match asks {
            true => (rules.name_use)(parent, node, field()),
            false => NameUse::Other,
        };
        let role = match found {
            NameUse::Assigned => NameRole::Assigned,
            NameUse::Declared => {
                nodes_around(tree, root, above, &mut around);
                let names_function = field() == Some("name")
                    && (parent.kind().ends_with("function_declaration")
                        || parent.kind().ends_with("class_declaration"));
                let scope = (!names_function)
                    .then(|| (rules.scope_of)(&around, node))
                    .flatten();
                match Declaration::new(&around, names_function, scope) {
                    Some(declaration) => NameRole::Declared(declaration),
                    None => continue,
                }
            }
            NameUse::Other => {
                let reads = is_name && kinds.of(item.kind, node).is_variable && {
                    let outer =
                        (above != root).then(|| tree.nodes[tree.items[above].parent as usize]);
                    match kinds.of(tree.items[above].kind, parent).reads {
                        Reads::Always => true,
                        Reads::Never => false,
                        Reads::Sometimes => reads_variable(outer, parent, node),
                    }
                };
                if !(reads && field() != Some("external_name")) {
                    continue;
                }
                NameRole::Read
            }
        };
        if !matches!(found, NameUse::Other) {
            uses.push((node, !matches!(found, NameUse::Assigned)));
        }
        let (name, at) = (lo.text(node), item.start_byte as usize);
        seen.push(NameSeen { name, at, role });
    }
    lo.name_kinds = kinds;
    lo.hiding_scopes = hiding_scopes(seen);
    lo.name_uses = uses
        .into_iter()
        .map(|(name, declared)| NameAt {
            start: name.start_byte(),
            name: lo.sym(&lo.scoped_name(name)),
            // An inner variable that hides an outer one has a name of its own.
            declared: declared.then_some(0..usize::MAX),
        })
        .collect();
}

/// The nodes from `root` to `last` in the order of the source.
fn nodes_around<'t>(tree: &FlatTree<'t>, root: usize, last: usize, out: &mut Vec<TsNode<'t>>) {
    out.clear();
    let mut at = last;
    out.push(tree.nodes[at]);
    while at != root {
        at = tree.items[at].parent as usize;
        out.push(tree.nodes[at]);
    }
    out.reverse();
}

/// Whether the names in a node stand for the value of a variable.
#[derive(Clone, Copy)]
enum Reads {
    Always,
    Never,
    /// [`reads_variable`] has to look at the nodes.
    Sometimes,
}

/// What the scan asks about the kind of a node. To spell the kind of each node is what the scan
/// would spend its time on, so the number of the kind indexes the answers.
#[derive(Clone, Copy)]
pub(crate) struct KindFacts {
    is_name: bool,
    /// A name that can stand for a variable.
    is_variable: bool,
    /// For the names in a node of this kind.
    reads: Reads,
    may_bind: Option<bool>,
}

#[derive(Default)]
pub(crate) struct Kinds(Vec<Option<KindFacts>>);

impl Kinds {
    fn of(&mut self, id: u16, node: TsNode) -> &mut KindFacts {
        let id = usize::from(id);
        if self.0.len() <= id {
            self.0.resize(id + 1, None);
        }
        self.0[id].get_or_insert_with(|| KindFacts {
            is_name: node.kind().contains("identifier"),
            is_variable: matches!(
                node.kind(),
                "identifier"
                    | "simple_identifier"
                    | "shorthand_field_identifier"
                    | "shorthand_property_identifier"
            ),
            reads: match node.kind() {
                "navigation_suffix" | "value_argument_label" => Reads::Never,
                "scoped_identifier" | "macro_invocation" | "label" => Reads::Never,
                // What a Swift pattern does not declare is the name of a case or a label.
                "pattern" => Reads::Never,
                "function_item" | "function_declaration" => Reads::Never,
                "prefix_expression" | "literal_element" => Reads::Sometimes,
                _ => Reads::Always,
            },
            may_bind: None,
        })
    }

    fn may_bind(&mut self, id: u16, node: TsNode, may_bind: fn(&str) -> bool) -> bool {
        let facts = self.of(id, node);
        *facts.may_bind.get_or_insert_with(|| may_bind(node.kind()))
    }
}

/// Whether the name `node` stands for the value of a variable in `parent`, which is in `outer`.
fn reads_variable(outer: Option<TsNode>, parent: TsNode, node: TsNode) -> bool {
    match parent.kind() {
        // The Swift `.v` is a member of a type.
        "prefix_expression" => parent
            .child_by_field_name("operation")
            .is_none_or(|operation| operation.kind() != "."),
        // The `v` of a Go `S{v: 1}` can name a field.
        _ => outer.is_none_or(|pair| {
            pair.kind() != "keyed_element" || pair.start_byte() != node.start_byte()
        }),
    }
}

/// One variable: the declarations of a name in one scope.
struct Variable {
    at: usize,
    declaration: Declaration,
    /// The variable it hides, or `None` for a name from outside the function.
    outer: Option<usize>,
    uses: Uses,
}

/// Where a variable is used, in the order of the source.
#[derive(Default)]
struct Uses {
    all: Vec<usize>,
    assigned: Vec<usize>,
}

fn any_in(positions: &[usize], range: Scope) -> bool {
    let first = positions.partition_point(|&at| at < range.start);
    positions.get(first).is_some_and(|&at| at < range.end)
}

/// The number of hiding scopes around each name that needs a name of its own, by position.
fn hiding_scopes(seen: Vec<NameSeen>) -> FxHashMap<usize, usize> {
    let mut by_name: FxHashMap<&str, Vec<NameSeen>> = FxHashMap::default();
    for name in &seen {
        if matches!(name.role, NameRole::Declared(_)) {
            by_name.entry(name.name).or_default();
        }
    }
    for name in seen {
        if let Some(all) = by_name.get_mut(name.name) {
            all.push(name);
        }
    }
    let mut hiding = FxHashMap::default();
    for seen in by_name.into_values() {
        collect_hiding_scopes(seen, &mut hiding);
    }
    hiding
}

/// `seen` holds the uses and declarations of one name.
fn collect_hiding_scopes(seen: Vec<NameSeen>, hiding: &mut FxHashMap<usize, usize>) {
    let mut declared = Vec::new();
    let mut used = Vec::new();
    for name in seen {
        match name.role {
            NameRole::Declared(declaration) => declared.push((name.at, declaration)),
            role => used.push((name.at, matches!(role, NameRole::Assigned))),
        }
    }
    declared.sort_by_key(|(_, it)| (it.scope.start, std::cmp::Reverse(it.scope.end)));

    // The variables whose scope holds the current position, from the outside inwards.
    let mut open: Vec<usize> = Vec::new();
    let mut variables: Vec<Variable> = Vec::new();
    let mut outside = Uses::default();
    let mut declared = declared.into_iter().peekable();
    let mut places: Vec<(usize, usize)> = Vec::new();
    for (at, assigned) in used
        .into_iter()
        .map(Some)
        .chain([None])
        .map(|it| it.unwrap_or((usize::MAX, false)))
    {
        while let Some((name_at, declaration)) = declared.next_if(|(_, it)| it.scope.start <= at) {
            open.retain(|&it| variables[it].declaration.scope.end > declaration.scope.start);
            let same = open.last().copied().filter(|&it| {
                let last = &variables[it].declaration;
                last.scope.end == declaration.scope.end && last.function == declaration.function
            });
            let variable = same.unwrap_or_else(|| {
                variables.push(Variable {
                    at: name_at,
                    declaration,
                    outer: open.last().copied(),
                    uses: Uses::default(),
                });
                open.push(variables.len() - 1);
                variables.len() - 1
            });
            places.push((name_at, variable));
        }
        if at == usize::MAX {
            break;
        }
        while open
            .last()
            .is_some_and(|&it| variables[it].declaration.scope.end <= at)
        {
            open.pop();
        }
        let uses = match open.last() {
            Some(&variable) => {
                places.push((at, variable));
                &mut variables[variable].uses
            }
            None => &mut outside,
        };
        uses.all.push(at);
        if assigned {
            uses.assigned.push(at);
        }
    }

    // A variable stands after the one it hides.
    let mut counts: Vec<usize> = Vec::with_capacity(variables.len());
    for variable in &variables {
        let outer = variable.outer.map(|it| (&variables[it], counts[it]));
        counts.push(match outer {
            _ if variable.declaration.fixed => 0,
            None if needs_own_name(variable, None, &outside) => 1,
            None => 0,
            Some((outer, count)) if needs_own_name(variable, Some(outer), &outer.uses) => {
                (count + 1).min(MAX_HIDING_SCOPES)
            }
            Some(_) if variable.declaration.parameter => 0,
            Some((_, count)) => count,
        });
    }
    let own = places
        .into_iter()
        .map(|(at, variable)| (at, counts[variable]));
    hiding.extend(own.filter(|&(_, count)| count > 0));
}

/// Whether the IL would confuse `variable` with `outer`, which is used at `uses`.
fn needs_own_name(variable: &Variable, outer: Option<&Variable>, uses: &Uses) -> bool {
    let Declaration {
        scope,
        function,
        parameter,
        loops,
        ..
    } = &variable.declaration;
    let end = match parameter {
        true => function.end,
        false => usize::MAX,
    };
    let Some(outer) = outer else {
        // A name from outside keeps its identity, and a store to it outlives the function.
        let first = if *parameter { function.start } else { 0 };
        return !uses.assigned.is_empty() || any_in(&uses.all, first..end);
    };
    // A loop comes back to what stands before the declaration.
    let first_loop = loops.iter().copied().filter(|&it| it > outer.at).min();
    any_in(&uses.all, scope.end..end)
        || first_loop.is_some_and(|start| any_in(&uses.all, start..variable.at))
        || outer.declaration.function != *function && any_in(&uses.assigned, function.clone())
}

fn is_loop(kind: &str) -> bool {
    matches!(
        kind,
        "loop_expression"
            | "while_expression"
            | "for_expression"
            | "for_statement"
            | "for_in_statement"
            | "while_statement"
            | "do_statement"
            | "repeat_while_statement"
    )
}

fn is_function(kind: &str) -> bool {
    matches!(
        kind,
        "function_item"
            | "function_definition"
            | "closure_expression"
            | "function_declaration"
            | "protocol_function_declaration"
            | "init_declaration"
            | "deinit_declaration"
            | "subscript_declaration"
            | "lambda_literal"
            | "method_declaration"
            | "constructor_declaration"
            | "func_literal"
            | "lambda_expression"
            | "arrow_function"
            | "function_expression"
            | "method_definition"
            | "generator_function"
            | "generator_function_declaration"
    )
}

impl<'a> Lowering<'a> {
    /// The name of the variable that `identifier` declares or uses.
    pub(crate) fn scoped_name(&self, identifier: TsNode) -> Cow<'a, str> {
        let name = self.text(identifier);
        if self.hiding_scopes.is_empty() {
            return name.into();
        }
        match self.hiding_scopes.get(&identifier.start_byte()) {
            Some(&scopes) => format!("{}{name}", nose_il::HIDING_VARIABLE.repeat(scopes)).into(),
            None => name.into(),
        }
    }
}
