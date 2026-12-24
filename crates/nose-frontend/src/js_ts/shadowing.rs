//! Whether a binding in the file shadows a static global name at a source position.
//!
//! Lowering asks this for every spelling of a known global (`Object`, `Promise`, …). One pass per
//! file and name answers all the positions, so a file that binds the name near its end, or has
//! thousands of statements, is not rescanned per use.

use crate::lower::Lowering;
use nose_il::{contains_js_identifier, is_js_identifier_continue, Symbol};
use rustc_hash::FxHashMap;
use std::cell::{OnceCell, RefCell};
use tree_sitter::Node as TsNode;

const KEYWORDS: [&str; 5] = ["const", "let", "var", "function", "class"];

/// Per-file answers for [`js_binding_shadows_at`].
#[derive(Default)]
pub(crate) struct JsShadowing {
    is_utf8: OnceCell<bool>,
    /// Where the text first binds a name, as the end of the shortest prefix that shows it.
    binding_ends: RefCell<FxHashMap<Symbol, Option<usize>>>,
    functions: OnceCell<Vec<FunctionHeader>>,
    /// Where a function's header first mentions a name, by function index.
    header_ends: RefCell<FxHashMap<(usize, Symbol), Option<usize>>>,
}

/// The text of a function up to its first `{`.
struct FunctionHeader {
    start: usize,
    header_end: usize,
    end: usize,
    parent: Option<usize>,
}

pub(super) fn js_binding_shadows_at(lo: &Lowering, node: TsNode, ident: &str) -> bool {
    let position = node.start_byte();
    let is_utf8 = || std::str::from_utf8(lo.src).is_ok();
    if !lo.js_shadowing.is_utf8.get_or_init(is_utf8) {
        return shadows_in_undecodable_file(lo.src, node, ident);
    }
    let text = |start: usize, end: usize| std::str::from_utf8(&lo.src[start..end]).unwrap_or("");
    let symbol = lo.sym(ident);
    let binding_end = *lo
        .js_shadowing
        .binding_ends
        .borrow_mut()
        .entry(symbol)
        .or_insert_with(|| first_binding_end(text(0, lo.src.len()), ident));
    if binding_end.is_some_and(|end| end <= position) {
        return true;
    }

    let functions = lo
        .js_shadowing
        .functions
        .get_or_init(|| function_headers(lo.src, node));
    let mut current = functions
        .partition_point(|function| function.start <= position)
        .checked_sub(1);
    while let Some(index) = current {
        let function = &functions[index];
        if position < function.end {
            let mention = *lo
                .js_shadowing
                .header_ends
                .borrow_mut()
                .entry((index, symbol))
                .or_insert_with(|| {
                    let header = text(function.start, function.header_end);
                    first_identifier_end(header, ident).map(|end| function.start + end)
                });
            if mention.is_some_and(|end| end <= position) {
                return true;
            }
        }
        current = function.parent;
    }
    false
}

/// The same question for a file that is not UTF-8: the prefix before `node`, or that of an
/// enclosing function, may still decode.
fn shadows_in_undecodable_file(src: &[u8], node: TsNode, ident: &str) -> bool {
    let Some(file_prefix) = src.get(..node.start_byte()) else {
        return false;
    };
    let decoded = std::str::from_utf8(file_prefix);
    if decoded.is_ok_and(|prefix| first_binding_end(prefix, ident).is_some()) {
        return true;
    }
    let mut current = node;
    while let Some(parent) = current.parent() {
        if is_function(parent.kind()) {
            let prefix = std::str::from_utf8(&file_prefix[parent.start_byte()..]).unwrap_or("");
            let header = prefix.split_once('{').map_or(prefix, |(header, _)| header);
            if contains_js_identifier(header, ident)
                || (decoded.is_err() && first_binding_end(prefix, ident).is_some())
            {
                return true;
            }
        }
        current = parent;
    }
    false
}

/// Every function in the tree around `node`, in source order.
fn function_headers(src: &[u8], node: TsNode) -> Vec<FunctionHeader> {
    let mut root = node;
    while let Some(parent) = root.parent() {
        root = parent;
    }
    let braces: Vec<usize> = memchr::memchr_iter(b'{', src).collect();
    let mut functions: Vec<FunctionHeader> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut cursor = root.walk();
    loop {
        let node = cursor.node();
        if is_function(node.kind()) {
            let (start, end) = (node.start_byte(), node.end_byte());
            while open
                .last()
                .is_some_and(|&outer| functions[outer].end <= start)
            {
                open.pop();
            }
            let brace = braces.get(braces.partition_point(|&at| at < start));
            functions.push(FunctionHeader {
                start,
                header_end: brace.map_or(end, |&at| at.min(end)),
                end,
                parent: open.last().copied(),
            });
            open.push(functions.len() - 1);
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return functions;
            }
        }
    }
}

fn is_function(kind: &str) -> bool {
    matches!(
        kind,
        "function_declaration" | "function" | "function_expression" | "arrow_function"
    )
}

/// The end of the shortest prefix of `text` that binds `ident`. Growing a prefix from one token
/// boundary to the next never takes a binding away, so this end answers for every position.
fn first_binding_end(text: &str, ident: &str) -> Option<usize> {
    KEYWORDS
        .iter()
        .filter_map(|keyword| first_keyword_binding_end(text, keyword, ident))
        .chain(first_import_binding_end(text, ident))
        .min()
}

fn first_keyword_binding_end(text: &str, keyword: &str, ident: &str) -> Option<usize> {
    let mut first: Option<usize> = None;
    for (idx, _) in text.match_indices(keyword) {
        let after = idx + keyword.len();
        if first.is_some_and(|end| end <= after) {
            break; // Later occurrences end later.
        }
        let before = text[..idx].chars().next_back();
        let rest = &text[after..];
        if before.is_some_and(is_js_identifier_continue) || !rest.starts_with(char::is_whitespace) {
            continue;
        }
        let target = rest.trim_start();
        let start = text.len() - target.len();
        let end = if starts_with_js_ident(target, ident) {
            Some(ident.len())
        } else if target.starts_with(['{', '[']) {
            // A destructuring pattern reaches to its `=`.
            let pattern = target
                .split_once('=')
                .map_or(target, |(pattern, _)| pattern);
            first_identifier_end(pattern, ident)
        } else {
            None
        };
        first = first.into_iter().chain(end.map(|end| start + end)).min();
    }
    first
}

fn first_import_binding_end(text: &str, ident: &str) -> Option<usize> {
    let mut earliest_rest = None;
    let mut first = None;
    for (idx, _) in text.match_indices("import") {
        let before = text[..idx].chars().next_back();
        if before.is_some_and(is_js_identifier_continue) {
            continue;
        }
        let rest = text[idx + "import".len()..].trim_start();
        earliest_rest.get_or_insert(rest);
        if starts_with_js_ident(rest, ident) {
            first = Some(text.len() - rest.len() + ident.len());
            break;
        }
    }

    // The legacy prefix check deliberately treats these spellings anywhere
    // after an import keyword as a binding. Search the largest such suffix
    // once instead of allocating four needles and rescanning a shrinking file
    // suffix for every import declaration.
    let listed = earliest_rest.and_then(|rest| {
        rest.match_indices(ident)
            .find(|(idx, _)| {
                let before = &rest[..*idx];
                before.ends_with("{ ")
                    || before.ends_with('{')
                    || before.ends_with(", ")
                    || before.ends_with(" as ")
            })
            .map(|(idx, _)| text.len() - rest.len() + idx + ident.len())
    });
    first.into_iter().chain(listed).min()
}

fn first_identifier_end(text: &str, ident: &str) -> Option<usize> {
    text.match_indices(ident)
        .map(|(idx, _)| (idx, idx + ident.len()))
        .find(|&(start, end)| {
            let before = text[..start].chars().next_back();
            let after = text[end..].chars().next();
            !before.is_some_and(is_js_identifier_continue)
                && !after.is_some_and(is_js_identifier_continue)
        })
        .map(|(_, end)| end)
}

fn starts_with_js_ident(text: &str, ident: &str) -> bool {
    text.starts_with(ident)
        && !text[ident.len()..]
            .chars()
            .next()
            .is_some_and(is_js_identifier_continue)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lower::Lowering;
    use nose_il::{FileId, Interner, Lang};

    /// The question asked literally, by scanning the text before `node`.
    fn shadows_by_scanning(src: &str, node: TsNode, ident: &str) -> bool {
        let prefix = &src[..node.start_byte()];
        if first_binding_end(prefix, ident).is_some() {
            return true;
        }
        let mut current = node;
        while let Some(parent) = current.parent() {
            if is_function(parent.kind()) {
                let text = &prefix[parent.start_byte()..];
                let header = text.split_once('{').map_or(text, |(header, _)| header);
                if contains_js_identifier(header, ident) {
                    return true;
                }
            }
            current = parent;
        }
        false
    }

    #[test]
    fn cached_answers_equal_a_scan_of_the_text_before_each_node() {
        let mut shadowed = 0;
        for src in [
            "f(Map); const Map = 1; f(Map);",
            "f(Map); let { a, Map } = g(Map); f(Map);",
            "f(Map); var [a = Map] = b; for (const [k] of Map) { x = Map; }",
            "import { a } from 'a'; f(Map); import { Map } from 'b'; f(Map);",
            "import a from 'a'; f(Map, Map); import Map from 'b'; f(Map);",
            "const reimport = Map; const Mapped = Map, letMap = Map; function Map() {}",
            "const f = (Map) => Map.a, g = Map => { return Map; }, h = () => Map;",
            "function f(a, Map) { return () => Map; } function g(a) { return Map; }",
            "const k = x => y => Map => z => Map; const l = x => y => Map; Map;",
            "class A { m(Map) { return Map; } } const n = function (a) { return Map(a); };",
            "const s = '\u{e9}'; const g = \"\u{c0}\"; f(Map); class Map {} f(Map);",
        ] {
            let interner = Interner::new();
            let tree = crate::lower::parse(
                crate::lower::grammar::JAVASCRIPT,
                || tree_sitter_javascript::LANGUAGE.into(),
                src.as_bytes(),
            )
            .expect("parse");
            let lo = Lowering::new(FileId(0), src.as_bytes(), Lang::JavaScript, &interner);
            let mut stack = vec![tree.root_node()];
            while let Some(node) = stack.pop() {
                stack.extend(Lowering::named_children(node));
                for ident in ["Map", "a", "f"] {
                    let expected = shadows_by_scanning(src, node, ident);
                    let context = format!("{ident} at {} in {src}", node.start_byte());
                    assert_eq!(
                        js_binding_shadows_at(&lo, node, ident),
                        expected,
                        "{context}"
                    );
                    let undecodable = shadows_in_undecodable_file(src.as_bytes(), node, ident);
                    assert_eq!(undecodable, expected, "undecodable: {context}");
                    shadowed += usize::from(expected);
                }
            }
        }
        assert!(shadowed > 20, "the sources must exercise both answers");
    }

    #[test]
    fn import_binding_scan_preserves_supported_spellings() {
        for source in [
            "import Promise from 'pkg'",
            "import { Promise } from 'pkg'",
            "import {Promise} from 'pkg'",
            "import { value, Promise } from 'pkg'",
            "import { value as Promise } from 'pkg'",
        ] {
            let end = source.find("Promise").map(|at| at + "Promise".len());
            assert_eq!(first_import_binding_end(source, "Promise"), end, "{source}");
        }
    }

    #[test]
    fn import_binding_scan_checks_later_default_imports_and_boundaries() {
        let later = "import value from 'a'; import Promise from 'b'";
        assert_eq!(first_import_binding_end(later, "Promise"), Some(37));
        let boundary = "const reimport = true; import PromiseLike from 'b'";
        assert_eq!(first_import_binding_end(boundary, "Promise"), None);
        assert_eq!(
            first_import_binding_end("const Promise = 1", "Promise"),
            None
        );
    }
}
