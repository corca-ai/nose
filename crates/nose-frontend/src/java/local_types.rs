//! The declared types of a Java file's fields, parameters and locals.

use super::*;
use nose_il::Symbol;
use rustc_hash::FxHashMap;
use std::ops::Range;

/// Each name of a file with its declarations, ordered by the start of their scopes.
#[derive(Default)]
pub(crate) struct JavaDeclaredTypes {
    names: FxHashMap<Symbol, Vec<DeclaredType>>,
    /// The fields among `names`, which is what `this.name` can mean.
    fields: FxHashMap<Symbol, Vec<DeclaredType>>,
}

#[derive(Clone)]
struct DeclaredType {
    scope: Range<usize>,
    /// Absent where the type is inferred.
    ty: Option<TypeText>,
    is_field: bool,
    /// The closest earlier declaration of the name whose scope holds this one.
    outer: Option<usize>,
}

/// Where a type is written. Few declarations need the spelling, so it is read on demand.
#[derive(Clone)]
struct TypeText {
    bytes: Range<usize>,
    /// `T... names`
    is_variadic: bool,
    /// `String names[]` keeps its brackets at the name.
    brackets: Option<Range<usize>>,
}

impl JavaDeclaredTypes {
    /// Whether `name` at byte `at` is a parameter or a local variable.
    pub(super) fn is_local(&self, name: Symbol, at: usize) -> bool {
        let known = self.names.get(&name);
        let nearest = known.and_then(|known| nearest(known, at));
        nearest.is_some_and(|declared| !declared.is_field)
    }

    /// Whether a parameter or a local variable with the `name` starts in `method`.
    pub(super) fn has_local_in(&self, name: Symbol, method: &Range<usize>) -> bool {
        let known = self.names.get(&name).map_or(&[][..], Vec::as_slice);
        let first = known.partition_point(|it| it.scope.start < method.start);
        let inside = known[first..].iter();
        let mut inside = inside.take_while(|it| it.scope.start < method.end);
        inside.any(|it| !it.is_field)
    }

    /// Call it once, after the last [`Self::add`].
    pub(super) fn finish(&mut self) {
        let maps = [&mut self.names, &mut self.fields];
        for known in maps.into_iter().flat_map(FxHashMap::values_mut) {
            nest(known);
        }
    }

    /// Adds what `node` declares, if it is one of [`declares_names`]. `block` ends the scope.
    pub(super) fn add(&mut self, lo: &Lowering, node: TsNode, block: TsNode) {
        let is_field = match node.kind() {
            "field_declaration" | "constant_declaration" => true,
            // A record component is a field of the record.
            "formal_parameter" => block.kind() == "record_declaration",
            _ => false,
        };
        let children = Lowering::named_children(node);
        let ty = node
            .child_by_field_name("type")
            .or_else(|| node.child_by_field_name("right"))
            .or_else(|| {
                let mut children = children.iter().copied();
                children.find(|child| {
                    !matches!(child.kind(), "modifiers" | "line_comment" | "block_comment")
                })
            });
        // `var x` and `x -> …` leave the type to be inferred.
        let is_inferred = matches!(node.kind(), "inferred_parameters" | "lambda_expression");
        let ty = ty.filter(|ty| !is_inferred && lo.text(*ty) != "var");
        let ty = ty.map(|ty| TypeText {
            bytes: ty.byte_range(),
            is_variadic: node.kind() == "spread_parameter",
            brackets: None,
        });
        let scope = match node.kind() {
            _ if is_field => block.byte_range(),
            "enhanced_for_statement" | "lambda_expression" => node.byte_range(),
            _ => node.start_byte()..block.end_byte(),
        };
        let names: Vec<(TsNode, Option<TsNode>)> = children
            .iter()
            .filter_map(|&child| match (child.kind(), node.kind()) {
                ("variable_declarator", _) => Some((child, child.child_by_field_name("name"))),
                ("identifier", "inferred_parameters") => Some((child, Some(child))),
                _ => None,
            })
            .collect();
        let single = match node.kind() {
            "type_pattern" | "record_pattern_component" => children.last().copied(),
            "lambda_expression" => node
                .child_by_field_name("parameters")
                .filter(|parameter| parameter.kind() == "identifier"),
            _ => node.child_by_field_name("name"),
        };
        for (declarator, name) in names.into_iter().chain([(node, single)]) {
            let Some(name) = name else { continue };
            let mut ty = ty.clone();
            if let Some(ty) = &mut ty {
                let brackets = declarator.child_by_field_name("dimensions");
                ty.brackets = brackets.map(|brackets| brackets.byte_range());
            }
            let one = DeclaredType {
                scope: scope.clone(),
                ty,
                is_field,
                outer: None,
            };
            let name = lo.sym(lo.text(name));
            if is_field {
                self.fields.entry(name).or_default().push(one.clone());
            }
            self.names.entry(name).or_default().push(one);
        }
    }
}

/// Orders the declarations of one name and links each to the one around it.
fn nest(known: &mut [DeclaredType]) {
    known.sort_by_key(|declared| {
        let scope = &declared.scope;
        (scope.start, std::cmp::Reverse(scope.end))
    });
    for index in 1..known.len() {
        known[index].outer = enclosing(known, Some(index - 1), known[index].scope.start);
    }
}

/// `from`, or the first declaration outward from it whose scope holds `at`.
fn enclosing(known: &[DeclaredType], from: Option<usize>, at: usize) -> Option<usize> {
    let mut index = from;
    while let Some(declared) = index.map(|index| &known[index]) {
        if declared.scope.contains(&at) {
            break;
        }
        index = declared.outer;
    }
    index
}

/// The declaration in `known` that a name at byte `at` means.
fn nearest(known: &[DeclaredType], at: usize) -> Option<&DeclaredType> {
    let started = known.partition_point(|declared| declared.scope.start <= at);
    enclosing(known, started.checked_sub(1), at).map(|index| &known[index])
}

/// The declared types of the arguments of a constructor call that are plain names, as a suffix
/// that tells overloads apart: `(String,_)`. Empty when no argument has one.
pub(super) fn java_argument_types(lo: &Lowering, call: TsNode) -> String {
    let Some(arguments) = call.child_by_field_name("arguments") else {
        return String::new();
    };
    let declared = &JavaFileNames::of(lo, call).declared;
    let types: Vec<Option<String>> = Lowering::named_children(arguments)
        .into_iter()
        .filter(|argument| !matches!(argument.kind(), "line_comment" | "block_comment"))
        .map(|argument| java_declared_type(lo, declared, argument))
        .collect();
    if types.iter().all(Option::is_none) {
        return String::new();
    }
    let types: Vec<&str> = types
        .iter()
        .map(|ty| ty.as_deref().unwrap_or("_"))
        .collect();
    format!("({})", types.join(","))
}

/// The declared type of `name` or `this.name`.
fn java_declared_type(lo: &Lowering, declared: &JavaDeclaredTypes, node: TsNode) -> Option<String> {
    let (names, name) = match node.kind() {
        "identifier" => (&declared.names, node),
        "field_access" if node.child_by_field_name("object")?.kind() == "this" => {
            (&declared.fields, node.child_by_field_name("field")?)
        }
        _ => return None,
    };
    let nearest = nearest(names.get(&lo.sym(lo.text(name)))?, node.start_byte())?;
    let ty = nearest.ty.as_ref()?;
    let spelling = |bytes: &Range<usize>| {
        let written = node
            .tree()
            .root_node()
            .descendant_for_byte_range(bytes.start, bytes.end);
        match written.byte_range() == *bytes {
            true => lo.type_spelling(written),
            false => String::new(),
        }
    };
    let mut spelled = spelling(&ty.bytes);
    if ty.is_variadic {
        spelled.push_str(" [ ]");
    }
    if let Some(brackets) = &ty.brackets {
        spelled = format!("{spelled} {}", spelling(brackets));
    }
    Some(spelled)
}

pub(super) fn declares_names(kind: &str) -> bool {
    matches!(
        kind,
        "field_declaration"
            | "constant_declaration"
            | "formal_parameter"
            | "local_variable_declaration"
            | "enhanced_for_statement"
            | "resource"
            | "instanceof_expression"
            | "spread_parameter"
            | "catch_formal_parameter"
            | "type_pattern"
            | "record_pattern_component"
            | "inferred_parameters"
            | "lambda_expression"
    )
}

pub(super) fn ends_a_scope(kind: &str) -> bool {
    matches!(
        kind,
        "class_body"
            | "interface_body"
            | "enum_body"
            | "annotation_type_body"
            | "method_declaration"
            | "constructor_declaration"
            | "compact_constructor_declaration"
            | "record_declaration"
            | "lambda_expression"
            | "block"
            | "constructor_body"
            | "switch_block"
            | "switch_rule"
            | "for_statement"
            | "enhanced_for_statement"
            | "catch_clause"
            | "try_with_resources_statement"
    )
}
