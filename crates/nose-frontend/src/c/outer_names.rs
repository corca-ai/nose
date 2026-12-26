//! Which names a C function assigns and which it declares.

use super::*;
use crate::lower::{NameRules, NameUse, PatternUses, Scope};
use nose_il::Symbol;
use std::cell::Cell;

/// Lower `function` with the names that it assigns but does not declare kept as outer places.
pub(super) fn with_outer_names<T>(
    lo: &mut Lowering,
    function: TsNode,
    lower: impl FnOnce(&mut Lowering) -> T,
) -> T {
    let source = lo.src;
    let patterns = PatternUses::default();
    let parameters = Cell::new(None);
    let name_use = |node: TsNode, child: TsNode, field: Option<&str>| {
        if node.kind() == "function_definition" && field == Some("declarator") {
            parameters.set(find_param_list(child).map(|list| list.id()));
        }
        let is_name = child.kind() == "identifier";
        patterns.of(node, child, is_name, || match node.kind() {
            // Not those of a prototype or a function pointer.
            "parameter_list" if parameters.get() == Some(node.id()) => Some(NameUse::Declared),
            "declaration" if field == Some("declarator") => Some(declaration(source, node)),
            kind => binding(kind, field),
        })
    };
    let rules = NameRules {
        may_bind: Some(may_bind),
        name_use,
        scope_of: declared_scope,
    };
    crate::lower::with_scoped_names(lo, function, &rules, lower)
}

/// C declares a name from its declarator to the end of the statement or block around it. `None`
/// stands for a parameter.
fn declared_scope(path: &[TsNode], name: TsNode) -> Option<Scope> {
    let around = path.iter().rev().find(|node| {
        matches!(
            node.kind(),
            "compound_statement" | "for_statement" | "function_definition"
        )
    })?;
    let is_local = around.kind() != "function_definition";
    is_local.then(|| name.end_byte()..around.end_byte())
}

/// Whether [`binding`] gives the names in a node of this kind a use, or leaves it to the node around.
fn may_bind(kind: &str) -> bool {
    kind.contains("declarat")
        || matches!(
            kind,
            "function_definition"
                | "parameter_list"
                | "type_definition"
                | "assignment_expression"
                | "update_expression"
                | "parenthesized_expression"
        )
}

/// An `extern` variable belongs to the file, and a `static` one outlives the call.
fn declaration(source: &[u8], node: TsNode) -> NameUse {
    match has_specifier(source, node, "extern") || has_specifier(source, node, "static") {
        true => NameUse::Other,
        false => NameUse::Declared,
    }
}

/// Whether `static`, `extern` or `const` stands in front of `declaration`.
pub(super) fn has_specifier(source: &[u8], declaration: TsNode, specifier: &str) -> bool {
    let mut cursor = declaration.walk();
    let mut more = cursor.goto_first_child();
    // The variables follow, and there can be many.
    while more && cursor.field_name() != Some("declarator") {
        let child = cursor.node();
        if matches!(child.kind(), "storage_class_specifier" | "type_qualifier")
            && child.utf8_text(source) == Ok(specifier)
        {
            return true;
        }
        more = cursor.goto_next_sibling();
    }
    false
}

/// Whether an `&` stands before `name` somewhere in the file, as where its address is taken.
pub(super) fn is_after_ampersand(lo: &Lowering, name: Symbol) -> bool {
    let names = lo.c_names_after_ampersand.get_or_init(|| {
        let source = String::from_utf8_lossy(lo.src);
        let is_other = |c: char| !c.is_ascii_alphanumeric() && c != '_';
        let after = source.split('&').skip(1);
        after
            .filter_map(|rest| rest.split(is_other).find(|word| !word.is_empty()))
            .map(|name| lo.sym(name))
            .collect()
    });
    names.contains(&name)
}

/// What a node does with the names in `field`; `None` leaves them to the declarator around it.
fn binding(kind: &str, field: Option<&str>) -> Option<NameUse> {
    Some(match (kind, field) {
        ("assignment_expression", Some("left")) | ("update_expression", Some("argument")) => {
            NameUse::Assigned
        }
        (_, Some("declarator"))
        | ("parenthesized_declarator" | "attributed_declarator" | "parenthesized_expression", _) => {
            return None
        }
        _ => NameUse::Other,
    })
}
