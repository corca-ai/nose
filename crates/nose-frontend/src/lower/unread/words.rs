//! Word lists of the unread-source pass. `matches!` compares lengths first, which matters as the
//! pass asks for every token.

/// Words that decide who may use, override or reassign something, not what it does.
pub(super) fn is_inert_word(word: &str) -> bool {
    matches!(
        word,
        "public"
            | "private"
            | "protected"
            | "internal"
            | "fileprivate"
            | "open"
            | "final"
            | "abstract"
            | "override"
            | "inline"
            | "extern"
            | "pub"
            | "crate"
            | "super"
            | "self"
            | "in"
            | "default"
            | "const"
            | "let"
            | "var"
            | "mut"
            | "register"
            | "restrict"
            | "sealed"
            | "readonly"
            | "declare"
            | "export"
            | "required"
            | "convenience"
    )
}

/// Marks in a parameter or a type that change what is passed.
pub(super) fn is_parameter_marker(word: &str) -> bool {
    matches!(
        word,
        "*" | "**" | "..." | ".." | "/" | "&" | "&&" | "[" | "[]" | "?" | "!"
    )
}

/// Words that the shape of the IL stands for.
pub(super) fn is_structure_word(word: &str) -> bool {
    matches!(
        word,
        "if" | "elif"
            | "elsif"
            | "unless"
            | "else"
            | "then"
            | "end"
            | "do"
            | "begin"
            | "for"
            | "foreach"
            | "while"
            | "until"
            | "loop"
            | "in"
            | "of"
            | "return"
            | "switch"
            | "case"
            | "when"
            | "match"
            | "default"
            | "break"
            | "continue"
            | "function"
            | "func"
            | "fn"
            | "def"
            | "fun"
            | "let"
            | "var"
            | "val"
            | "const"
            | "and"
            | "or"
            | "not"
            | "try"
            | "catch"
            | "except"
            | "rescue"
            | "finally"
            | "ensure"
            | "throw"
            | "raise"
            | "lambda"
            | "static"
            | "class"
            | "struct"
            | "interface"
            | "extends"
            | "implements"
            | "async"
            | "null"
            | "nil"
            | "None"
            | "true"
            | "false"
            | "this"
            | "self"
    )
}
