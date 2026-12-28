//! Names such as `isinstance` or `JSON` that mean the same in every file that gives them no meaning
//! of its own. Which files do is decided from the uses: a name counts as defined as soon as it
//! stands anywhere but where an expression only reads it.
use super::flat_tree::FlatTree;
use super::*;
use rustc_hash::{FxHashMap, FxHashSet};

/// Without what depends on where it is called: `super`, `locals`, `globals`, `eval`, `vars`, `dir`.
const PYTHON: &str =
    " abs all any ascii bin bool bytearray bytes callable chr classmethod complex \
    delattr dict divmod enumerate filter float format frozenset getattr hasattr hash hex id input \
    int isinstance issubclass iter len list map max memoryview min next object oct open ord pow \
    print property range repr reversed round set setattr slice sorted staticmethod str sum tuple \
    type zip NotImplemented Ellipsis BaseException Exception ArithmeticError AssertionError \
    AttributeError BlockingIOError BrokenPipeError BufferError BytesWarning ChildProcessError \
    ConnectionAbortedError ConnectionError ConnectionRefusedError ConnectionResetError \
    DeprecationWarning EOFError FileExistsError FileNotFoundError FloatingPointError FutureWarning \
    GeneratorExit IOError ImportError ImportWarning IndentationError IndexError InterruptedError \
    IsADirectoryError KeyError KeyboardInterrupt LookupError MemoryError ModuleNotFoundError \
    NameError NotADirectoryError NotImplementedError OSError OverflowError \
    PendingDeprecationWarning PermissionError ProcessLookupError RecursionError ReferenceError \
    ResourceWarning RuntimeError RuntimeWarning StopAsyncIteration StopIteration SyntaxError \
    SyntaxWarning SystemError SystemExit TabError TimeoutError TypeError UnboundLocalError \
    UnicodeDecodeError UnicodeEncodeError UnicodeError UnicodeTranslateError UnicodeWarning \
    UserWarning ValueError Warning ZeroDivisionError ";

/// Without the names that each module has for itself, such as `require` and `module`.
const JAVASCRIPT: &str = " AbortController AbortSignal Array ArrayBuffer Atomics BigInt \
    BigInt64Array BigUint64Array Blob Boolean Buffer CustomEvent DataView Date Error EvalError \
    Event EventTarget File FileReader Float32Array Float64Array FormData Function Headers \
    Infinity Int16Array Int32Array Int8Array Intl JSON Map Math MessageChannel MutationObserver \
    NaN Number Object Promise Proxy RangeError ReferenceError Reflect RegExp Request \
    ResizeObserver Response Set SharedArrayBuffer String Symbol SyntaxError TextDecoder \
    TextEncoder TypeError URIError URL URLSearchParams Uint16Array Uint32Array Uint8Array \
    Uint8ClampedArray WeakMap WeakRef WeakSet XMLHttpRequest atob btoa cancelAnimationFrame \
    clearImmediate clearInterval clearTimeout console decodeURI decodeURIComponent document \
    encodeURI encodeURIComponent fetch globalThis isFinite isNaN localStorage navigator parseFloat \
    parseInt performance process queueMicrotask requestAnimationFrame sessionStorage setImmediate \
    setInterval setTimeout structuredClone undefined window ";

pub(super) fn record_global_names(il: &mut Il, tree: &FlatTree, src: &[u8]) {
    let (list, reads) = match il.meta.lang {
        Lang::Python => (PYTHON, reads_in_python as fn(&str, &str) -> bool),
        Lang::JavaScript | Lang::TypeScript => (JAVASCRIPT, reads_in_javascript as _),
        _ => return,
    };
    // `from a import *` may define any name.
    if tree.of_kind("wildcard_import").next().is_some() {
        return;
    }
    let known: FxHashSet<&[u8]> = list.split_whitespace().map(str::as_bytes).collect();
    let mut only_read: FxHashMap<&[u8], bool> = FxHashMap::default();
    let (mut of_classes, mut defaults) = (FxHashSet::default(), FxHashSet::default());
    let kinds = [
        "identifier",
        "type_identifier",
        "shorthand_property_identifier_pattern",
        "undefined",
    ];
    for at in tree.of_kinds(kinds) {
        let item = tree.items[at];
        let name = &src[item.start_byte as usize..item.end_byte as usize];
        if !known.contains(name) {
            continue;
        }
        let above = tree.nodes[item.parent as usize].kind();
        let grammar = tree.nodes[at].language();
        let field = grammar.field_name_for_id(item.field).unwrap_or("");
        let read = match tree.nodes[at].kind() {
            // The body of a class is where the default of a parameter is read.
            "identifier" if is_patched(tree, at, name) => false,
            "identifier" if is_of_class(tree, at) => {
                of_classes.insert(name);
                true
            }
            "identifier" => {
                if above.ends_with("default_parameter") && field == "value" {
                    defaults.insert(name);
                }
                reads(above, field)
            }
            // A type has another meaning than a value, except for a class.
            "type_identifier" => {
                field != "name" || matches!(above, "generic_type" | "nested_type_identifier")
            }
            "undefined" => reads(above, field) || above.ends_with("_type"),
            _ => false,
        };
        *only_read.entry(name).or_insert(true) &= read;
    }
    let is_of_both = |name: &[u8]| of_classes.contains(name) && defaults.contains(name);
    let names = only_read
        .iter()
        .filter(|(name, only_read)| **only_read && !is_of_both(name));
    let names = names.filter_map(|(name, _)| std::str::from_utf8(name).ok());
    let mut names: Vec<u64> = names.map(stable_symbol_hash).collect();
    names.sort_unstable();
    il.edit().global_names = names;
}

/// Whether the JavaScript class or `console` gets a member here, as in `JSON.parse = f` and
/// `Array.prototype.last = f`. To set `document.title` changes no meaning.
fn is_patched(tree: &FlatTree, at: usize, name: &[u8]) -> bool {
    let is_member = |at: usize| tree.nodes[at].kind() == "member_expression";
    let mut member = tree.items[at].parent as usize;
    if !is_member(member) || !(name[0].is_ascii_uppercase() || name == b"console") {
        return false;
    }
    let object = |member: usize| tree.nodes[member].child_by_field_name("object");
    if object(member).map(|it| it.id()) != Some(tree.nodes[at].id()) {
        return false;
    }
    let mut outer = tree.items[member].parent as usize;
    if is_member(outer) {
        (member, outer) = (outer, tree.items[outer].parent as usize);
    }
    let node = tree.nodes[outer];
    node.kind() == "assignment_expression"
        && node.child_by_field_name("left").map(|it| it.id()) == Some(tree.nodes[member].id())
}

/// Whether the name is defined in the body of a Python class, which its methods do not see.
fn is_of_class(tree: &FlatTree, at: usize) -> bool {
    let mut child = at;
    loop {
        let parent = tree.items[child].parent as usize;
        if parent == child {
            return false;
        }
        match tree.nodes[parent].kind() {
            // The name of a function belongs to what is around it.
            "function_definition" if child == at => {}
            "class_definition" => return child != at,
            "block"
            | "expression_statement"
            | "assignment"
            | "decorated_definition"
            | "pattern_list"
            | "typed_assignment" => {}
            _ => return false,
        }
        child = parent;
    }
}

/// Whether a child of a node of the kind `above`, in its `field`, is read there.
fn reads_in_python(above: &str, field: &str) -> bool {
    match above {
        "assignment" | "augmented_assignment" => matches!(field, "right" | "type"),
        "for_statement" | "for_in_clause" => field == "right",
        "default_parameter" | "typed_default_parameter" | "named_expression" => field == "value",
        // The name in `f(id=1)` and in `a.id` is not a variable.
        "keyword_argument"
        | "attribute"
        | "argument_list"
        | "as_pattern"
        | "assert_statement"
        | "await"
        | "binary_operator"
        | "boolean_operator"
        | "call"
        | "comparison_operator"
        | "conditional_expression"
        | "decorator"
        | "dictionary_splat"
        | "elif_clause"
        | "except_clause"
        | "expression_list"
        | "expression_statement"
        | "generic_type"
        | "if_clause"
        | "if_statement"
        | "interpolation"
        | "lambda"
        | "list"
        | "list_splat"
        | "not_operator"
        | "pair"
        | "parenthesized_expression"
        | "raise_statement"
        | "return_statement"
        | "set"
        | "slice"
        | "subscript"
        | "tuple"
        | "type"
        | "unary_operator"
        | "union_type"
        | "while_statement"
        | "yield" => true,
        _ => false,
    }
}

fn reads_in_javascript(above: &str, field: &str) -> bool {
    match above {
        "assignment_expression" | "for_in_statement" => field == "right",
        "variable_declarator" | "public_field_definition" | "field_definition" | "pair" => {
            field == "value"
        }
        "arrow_function" => field == "body",
        "object_assignment_pattern" => field == "right",
        "optional_parameter" | "required_parameter" => field == "value",
        "arguments"
        | "array"
        | "instantiation_expression"
        | "jsx_expression"
        | "as_expression"
        | "await_expression"
        | "binary_expression"
        | "call_expression"
        | "class_heritage"
        | "computed_property_name"
        | "export_statement"
        | "expression_statement"
        | "extends_clause"
        | "member_expression"
        | "new_expression"
        | "non_null_expression"
        | "parenthesized_expression"
        | "return_statement"
        | "satisfies_expression"
        | "sequence_expression"
        | "spread_element"
        | "subscript_expression"
        | "switch_case"
        | "template_substitution"
        | "ternary_expression"
        | "throw_statement"
        | "type_query"
        | "unary_expression"
        | "yield_expression" => true,
        _ => false,
    }
}
