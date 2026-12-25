//! C: a file defines functions, constants and macros. Any other name is one of the standard
//! library, or it comes from the files that this one includes, seen from its directory.
use super::*;

pub(super) fn scan(scan: &mut Scan) {
    let tree = scan.tree;
    let (mut includes, mut has_include) = (Vec::new(), false);
    let mut macros = Vec::new();
    // The list of constants that the last one was in, and what it says of each.
    let mut constants = None;
    let kinds = [
        "preproc_include",
        "preproc_def",
        "preproc_function_def",
        "preproc_call",
        "function_definition",
        "declaration",
        "enumerator",
    ];
    for at in tree.of_kinds(kinds) {
        let node = tree.nodes[at];
        let mut around = tree.parents(node);
        let is_local = around.any(|it| it.kind() == "compound_statement");
        match node.kind() {
            "preproc_include" => {
                let path = node.child_by_field_name("path");
                let is_known = |path: &TsNode| is_standard(scan.text(*path));
                has_include = true;
                includes.extend(path.filter(|it| !is_known(it)).map(|it| scan.hash(it)));
            }
            "preproc_def" | "preproc_function_def" => macros.push(node),
            // `#undef` and the like
            "preproc_call" => {
                if let Some(argument) = node.child_by_field_name("argument") {
                    let name = scan.text(argument).trim();
                    let name = name.split(|c: char| !is_word(c)).next().unwrap_or("");
                    scan.scopes[0].define(stable_symbol_hash(name), DefinitionKind::Unknown);
                }
            }
            "function_definition" => {
                let name = node.child_by_field_name("declarator").and_then(declared);
                if let Some((name, true)) = name {
                    let start = node.start_byte() as u32;
                    scan.define(0, name, DefinitionKind::Function(start));
                }
            }
            "enumerator" => {
                let (Some(name), Some(list)) = (node.child_by_field_name("name"), node.parent())
                else {
                    continue;
                };
                let kind = match constants {
                    Some((of, kind)) if of == list.id() => kind,
                    _ if is_local => DefinitionKind::Unknown,
                    _ => enumeration(scan, list),
                };
                constants = Some((list.id(), kind));
                scan.define(0, name, kind);
            }
            _ if is_local => {}
            _ => {
                let mut cursor = node.walk();
                for part in node.children_by_field_name("declarator", &mut cursor) {
                    if let Some((name, false)) = declared(part) {
                        scan.define(0, name, DefinitionKind::Unknown);
                    }
                }
            }
        }
    }
    define_macros(scan, &macros);
    includes.sort_unstable();
    includes.dedup();
    let includes = includes.into_iter().fold(1, unread_hash);
    // Without an include, only the command of the compiler can define a name.
    scan.scopes[0].beyond = match has_include {
        true => Beyond::Directory(includes),
        false => Beyond::Unknown,
    };
}

/// The name in a declarator, and whether it is a function.
fn declared(mut node: TsNode) -> Option<(TsNode, bool)> {
    let mut is_function = false;
    while node.kind() != "identifier" {
        is_function = match node.kind() {
            "function_declarator" => true,
            // A pointer to a function
            "parenthesized_declarator" => false,
            _ => is_function,
        };
        let inner = node.child_by_field_name("declarator");
        node = inner.or_else(|| node.named_child(0))?;
    }
    Some((node, is_function))
}

/// What each constant of a list is: its place there, if the values in the list say all.
fn enumeration(scan: &Scan, list: TsNode) -> DefinitionKind {
    let own = Lowering::named_children(list).into_iter();
    let own: Vec<TsNode> = own.filter(|it| it.kind() == "enumerator").collect();
    let text = |node: TsNode| scan.text(node);
    let names: FxHashSet<&str> = own
        .iter()
        .filter_map(|it| it.child_by_field_name("name").map(text))
        .collect();
    let values = own
        .iter()
        .filter_map(|it| it.child_by_field_name("value").map(text));
    let is_known = |word: &str| !is_name(word) || KEYWORDS.contains(&word) || names.contains(word);
    match values
        .flat_map(|value| value.split(|c| !is_word(c)))
        .all(is_known)
    {
        true => DefinitionKind::Constant(scan.hash(list)),
        false => DefinitionKind::Unknown,
    }
}

fn is_name(word: &str) -> bool {
    word.starts_with(|c: char| c.is_alphabetic() || c == '_')
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// A macro is what its text says, if that has no name but its parameters and other such macros.
fn define_macros(scan: &mut Scan, macros: &[TsNode]) {
    let mut known: FxHashMap<&str, Option<u64>> = FxHashMap::default();
    for &node in macros {
        let Some(name) = node.child_by_field_name("name") else {
            continue;
        };
        let part = |field| node.child_by_field_name(field).map(|it| scan.text(it));
        let parameters = part("parameters").unwrap_or("");
        let is_parameter = |word: &str| parameters.split(|c| !is_word(c)).any(|it| it == word);
        let words = part("value").unwrap_or("").split(|c| !is_word(c));
        let mut names =
            words.filter(|word| is_name(word) && !is_parameter(word) && !KEYWORDS.contains(word));
        let meaning = names.try_fold(scan.hash(node), |hash, word| {
            known
                .get(word)
                .copied()
                .flatten()
                .map(|it| unread_hash(hash, it))
        });
        known.insert(scan.text(name), meaning);
        let kind = meaning.map_or(DefinitionKind::Unknown, DefinitionKind::Constant);
        scan.define(0, name, kind);
    }
}

/// Whether the header belongs to the language or the operating system, so that every file that
/// uses one of its names means the same.
fn is_standard(header: &str) -> bool {
    let header = header.trim_matches(['<', '>']);
    let of_system = ["sys/", "arpa/", "linux/", "mach/", "net/", "netinet/"];
    of_system
        .iter()
        .any(|directory| header.starts_with(directory))
        || header
            .strip_suffix(".h")
            .is_some_and(|name| HEADERS.contains(&name))
}

const HEADERS: [&str; 47] = [
    "assert",
    "complex",
    "ctype",
    "dirent",
    "dlfcn",
    "errno",
    "fcntl",
    "fenv",
    "float",
    "fnmatch",
    "getopt",
    "glob",
    "grp",
    "ifaddrs",
    "inttypes",
    "iso646",
    "libgen",
    "limits",
    "locale",
    "malloc",
    "math",
    "netdb",
    "poll",
    "pthread",
    "pwd",
    "regex",
    "sched",
    "semaphore",
    "setjmp",
    "signal",
    "stdarg",
    "stdbool",
    "stddef",
    "stdint",
    "stdio",
    "stdlib",
    "string",
    "strings",
    "syslog",
    "termios",
    "time",
    "ucontext",
    "unistd",
    "utime",
    "wchar",
    "wctype",
    "windows",
];

const KEYWORDS: [&str; 24] = [
    "break", "case", "char", "const", "continue", "default", "do", "double", "else", "float",
    "for", "if", "int", "long", "return", "short", "signed", "sizeof", "struct", "switch",
    "unsigned", "void", "volatile", "while",
];
