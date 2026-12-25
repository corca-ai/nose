//! Inner variables that hide an outer one of the same name. The IL has one variable per name and
//! function, so the last `v` of `let v = a; { let v = b; } v` would read `b`. An inner variable
//! gets a name of its own if the outer one is still needed. Alpha-renaming turns that name into a
//! variable that keeps the shape of the outer one.

use super::outer_names::{names_assigned_in, visit_named, with_names, KindMemo, NameAt, NameUse};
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

/// [`with_outer_names`] for a language with block scopes. In `lower`, [`Lowering::scoped_name`] also
/// tells an inner variable from the outer one that it hides. `scope_of` gets the nodes around a
/// declared name, from the outside inwards, and the name; `None` stands for the whole function.
/// `may_pass_on` tells for the kind of a node whether `name_use` has to see its children that are
/// not names, as they are patterns with names inside.
pub(crate) fn with_scoped_names<'t, T>(
    lo: &mut Lowering,
    function: TsNode<'t>,
    may_pass_on: impl Fn(&str) -> bool,
    name_use: impl Fn(TsNode, TsNode, Option<&str>) -> NameUse,
    scope_of: impl Fn(&[TsNode<'t>], TsNode<'t>) -> Option<Scope>,
    lower: impl FnOnce(&mut Lowering) -> T,
) -> T {
    // One scan serves the nested functions too, however deep they are.
    let outermost = lo.global_decls.is_empty();
    if outermost {
        scan_names(lo, function, may_pass_on, name_use, scope_of);
    }
    let outer = names_assigned_in(&lo.name_uses, function);
    let lowered = with_names(lo, outer, lower);
    if outermost {
        lo.hiding_scopes.clear();
    }
    lowered
}

fn scan_names<'t>(
    lo: &mut Lowering,
    function: TsNode<'t>,
    may_pass_on: impl Fn(&str) -> bool,
    name_use: impl Fn(TsNode, TsNode, Option<&str>) -> NameUse,
    scope_of: impl Fn(&[TsNode<'t>], TsNode<'t>) -> Option<Scope>,
) {
    let mut uses = Vec::new();
    let mut seen = Vec::new();
    let (mut names, mut parents) = (KindMemo::default(), KindMemo::default());
    visit_named(function, |around, node, cursor| {
        let parent = around.last().copied().unwrap_or(function);
        let is_name = names.of(node, |kind| kind.contains("identifier"));
        if !is_name && !parents.of(parent, &may_pass_on) {
            return;
        }
        let field = cursor.field_name();
        let found = name_use(parent, node, field);
        let role = match found {
            NameUse::Assigned => NameRole::Assigned,
            NameUse::Declared | NameUse::DeclaredIn { .. } => {
                let names_function = field == Some("name")
                    && (parent.kind().ends_with("function_declaration")
                        || parent.kind().ends_with("class_declaration"));
                let scope = (!names_function).then(|| scope_of(around, node)).flatten();
                match Declaration::new(around, names_function, scope) {
                    Some(declaration) => NameRole::Declared(declaration),
                    None => return,
                }
            }
            NameUse::Other if reads_variable(around, node, field) => NameRole::Read,
            NameUse::Other => return,
        };
        if !matches!(found, NameUse::Other) {
            uses.push((node, !matches!(found, NameUse::Assigned)));
        }
        let (name, at) = (lo.text(node), node.start_byte());
        seen.push(NameSeen { name, at, role });
    });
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

/// Whether `node` stands for the value of a variable.
fn reads_variable(around: &[TsNode], node: TsNode, field: Option<&str>) -> bool {
    let is_name = matches!(
        node.kind(),
        "identifier"
            | "simple_identifier"
            | "shorthand_field_identifier"
            | "shorthand_property_identifier"
    );
    let [.., parent] = around else {
        return false;
    };
    is_name
        && field != Some("external_name")
        && match parent.kind() {
            "navigation_suffix" | "value_argument_label" => false,
            "scoped_identifier" | "macro_invocation" | "label" => false,
            // What a Swift pattern does not declare is the name of a case or a label.
            "pattern" => false,
            // The Swift `.v` is a member of a type.
            "prefix_expression" => parent
                .child_by_field_name("operation")
                .is_none_or(|operation| operation.kind() != "."),
            "function_item" | "function_declaration" => false,
            // The `v` of a Go `S{v: 1}` can name a field.
            "literal_element" => around.get(around.len().wrapping_sub(2)).is_none_or(|pair| {
                pair.kind() != "keyed_element" || pair.start_byte() != node.start_byte()
            }),
            _ => true,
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
