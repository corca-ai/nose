//! What a function sees of itself: its own name and place, or the names of its variables.
//!
//! Two functions with equal code do the same as long as neither looks at what tells them apart.
//! `__LINE__` looks at the place, and `locals()` or a macro with `#x` looks at the names of the
//! variables, which are no part of what is compared otherwise.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Sees {
    Nothing,
    /// How its variables are called.
    Variables,
    /// Its own name or place, or something that it alone keeps.
    Itself,
}

/// What the function with this `text` sees. Its own name ends at `inside`, and what stands before
/// that is about access and the type.
pub(super) fn of(lang: Lang, text: &str, inside: usize, macros: &Macros) -> Sees {
    let mut all = match lang {
        // `f"{x=}"` prints `x=1`.
        Lang::Python if text.contains("=}") => Sees::Variables,
        _ => Sees::Nothing,
    };
    for (at, word) in same_source::words(text) {
        if at >= inside {
            all = all.max(word_sees(lang, word, &text[..at], &text[at + word.len()..]));
            all = all.max(macros.see(word));
        }
        if all == Sees::Itself {
            break;
        }
    }
    all
}

fn word_sees(lang: Lang, word: &str, before: &str, after: &str) -> Sees {
    let is_member = before.ends_with('.') && !before.ends_with("Kernel.");
    let is_called = after.starts_with('(');
    let dynamic = matches!(
        lang,
        Lang::Python | Lang::Ruby | Lang::JavaScript | Lang::TypeScript
    );
    let itself = match word {
        "__LINE__"
        | "__COUNTER__"
        | "__func__"
        | "__FUNCTION__"
        | "__PRETTY_FUNCTION__"
        | "__method__"
        | "__callee__" => true,
        "line" | "column" | "function" => before.ends_with('#') || after.starts_with('!'),
        // `arguments.callee` is the function itself.
        "callee" => before.ends_with("arguments."),
        // Code in a string can name anything, also what is not visible here.
        "eval" => dynamic && !is_member && (is_called || lang == Lang::Ruby),
        "exec" => lang == Lang::Python && !is_member && is_called,
        "binding" => lang == Lang::Ruby && !is_member,
        "instance_eval" | "class_eval" | "module_eval" => {
            let code = after.trim_start_matches(['(', ' ']);
            code.starts_with(['"', '\'', '%']) || code.starts_with("<<")
        }
        "super" | "caller" | "caller_locations" => lang == Lang::Ruby && !is_member,
        "_getframe" | "currentframe" => lang == Lang::Python,
        "stack" => lang == Lang::Python && before.ends_with("inspect."),
        // Not the lifetime, and not a table that nobody changes.
        "static" => !(before.ends_with('\'') || lang == Lang::C && is_constant(after)),
        _ => false,
    };
    if itself {
        return Sees::Itself;
    }
    let names = match (lang, word) {
        (Lang::Python, "locals" | "vars" | "dir") => after.starts_with("()"),
        // `arguments[0]` is the first parameter by another name.
        (Lang::JavaScript | Lang::TypeScript, "arguments") => !is_member,
        (Lang::Ruby, "local_variables") => !is_member,
        (Lang::Rust, "stringify" | "dbg") => after.starts_with('!'),
        _ => false,
    };
    if names {
        Sees::Variables
    } else {
        Sees::Nothing
    }
}

/// Whether `static` stands before something constant; `const char *a` can point elsewhere later.
fn is_constant(after: &str) -> bool {
    let declared = after.split(['=', ';']).next().unwrap_or("");
    declared.trim_start().starts_with("const ") && !declared.contains(['*', '('])
}
