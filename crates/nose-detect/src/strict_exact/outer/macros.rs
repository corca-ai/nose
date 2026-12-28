//! The macros of a file, as far as a function depends on more than their names.
use super::sees::Sees;
use super::*;
use rustc_hash::FxHashMap;
use std::collections::BTreeSet;

struct Macro {
    name: String,
    text: String,
}

/// Where the macros change what they stand for, and what they see of the code that uses them. A
/// macro does what the macros in it do.
#[derive(Default)]
pub(super) struct Macros {
    /// Each definition of a name and each end of one, in the order of the file.
    changes: FxHashMap<String, BTreeSet<u32>>,
    sees: FxHashMap<String, Sees>,
}

impl Macros {
    pub(super) fn of(lang: Lang, source: &[u8]) -> Self {
        let source = String::from_utf8_lossy(source);
        let mut macros = Self::default();
        let defined = match lang {
            Lang::C => macros.read_c(&source),
            Lang::Rust => macros.read_rust(&source),
            _ => return macros,
        };
        // Each round goes one macro further; no real chain is longer.
        for _ in 0..8 {
            if !defined.iter().any(|one| macros.follow(one)) {
                break;
            }
        }
        macros
    }

    /// How often the names in `text` change their meaning after `place`, as a hash. That is 0 for
    /// what is below all macros, so it is equal in files with the same macros.
    pub(super) fn versions(&self, text: &str, place: u32) -> u64 {
        if self.changes.is_empty() {
            return 0;
        }
        let later = |(_, name)| {
            let changes = self.changes.get(name)?;
            let count = changes.range(place..).count() as u64;
            (count > 0).then(|| nose_il::unread_hash(stable_symbol_hash(name), count))
        };
        // The order of the names is part of what the function says anyway.
        let later: BTreeSet<u64> = same_source::words(text).filter_map(later).collect();
        later.into_iter().fold(0, nose_il::unread_hash)
    }

    fn change(&mut self, name: &str, place: usize) {
        // Older compilers call it something else.
        if name == "inline" {
            return;
        }
        let changes = self.changes.entry(name.to_string()).or_default();
        changes.insert(place as u32);
    }

    pub(super) fn see(&self, name: &str) -> Sees {
        self.sees.get(name).copied().unwrap_or(Sees::Nothing)
    }

    /// Give `one` what the macros in its text have, and tell whether that is new.
    fn follow(&mut self, one: &Macro) -> bool {
        let words = || same_source::words(&one.text).map(|(_, word)| word);
        let sees = words().map(|word| self.see(word)).max();
        let sees = sees.unwrap_or(Sees::Nothing);
        let mut is_new = sees > self.see(&one.name);
        if is_new {
            self.sees.insert(one.name.clone(), sees);
        }
        let inner = words().filter_map(|word| self.changes.get(word));
        let inner: BTreeSet<u32> = inner.flatten().copied().collect();
        let changes = self.changes.entry(one.name.clone()).or_default();
        let known = changes.len();
        changes.extend(inner);
        is_new |= changes.len() > known;
        is_new
    }

    fn read_c(&mut self, source: &str) -> Vec<Macro> {
        let mut defined = Vec::new();
        if !source.contains("define") && !source.contains("undef") {
            return defined;
        }
        let mut lines = source.lines();
        while let Some(line) = lines.next() {
            let place = line.as_ptr() as usize - source.as_ptr() as usize;
            let Some(directive) = line.trim_start().strip_prefix('#') else {
                continue;
            };
            let directive = directive.trim_start();
            if let Some(name) = directive.strip_prefix("undef") {
                self.change(first_word(name), place);
            }
            let Some(rest) = directive.strip_prefix("define") else {
                continue;
            };
            let mut text = rest.to_string();
            while text.trim_end().ends_with('\\') {
                text.truncate(text.trim_end().len() - 1);
                let Some(next) = lines.next() else {
                    break;
                };
                text.push(' ');
                text.push_str(next);
            }
            let name = first_word(&text).to_string();
            self.change(&name, place);
            let start = text.len() - text.trim_start().len() + name.len();
            let text = text.split_off(start);
            let sees = match shows_argument(&text) {
                true => Sees::Variables,
                false => sees::of(Lang::C, &text, 0, self),
            };
            self.sees.insert(name.clone(), sees);
            defined.push(Macro { name, text });
        }
        defined
    }

    fn read_rust(&mut self, source: &str) -> Vec<Macro> {
        const KEYWORD: &str = "macro_rules!";
        let mut defined: Vec<Macro> = Vec::new();
        for (at, _) in source.match_indices(KEYWORD) {
            let rest = source[at + KEYWORD.len()..].trim_start();
            let name = first_word(rest).to_string();
            let text = in_brackets(&rest[name.len()..]).to_string();
            self.change(&name, at);
            let sees = sees::of(Lang::Rust, &text, 0, self);
            self.sees.insert(name.clone(), sees.max(self.see(&name)));
            defined.push(Macro { name, text });
        }
        defined
    }
}

fn first_word(text: &str) -> &str {
    let text = text.trim_start();
    let end = text.find(|c: char| !c.is_alphanumeric() && c != '_');
    &text[..end.unwrap_or(text.len())]
}

/// Whether the macro makes a string of an argument: `#x`, but not `a##b`.
fn shows_argument(text: &str) -> bool {
    let Some(end) = text.starts_with('(').then(|| text.find(')')).flatten() else {
        return false;
    };
    let (parameters, body) = text.split_at(end);
    let is_parameter = |name: &str| same_source::words(parameters).any(|(_, it)| it == name);
    body.match_indices('#').any(|(at, _)| {
        let is_joined = body[..at].ends_with('#') || body[at + 1..].starts_with('#');
        let name = first_word(&body[at + 1..]);
        !is_joined && (is_parameter(name) || name == "__VA_ARGS__")
    })
}

/// The text up to the end of the first bracket.
fn in_brackets(text: &str) -> &str {
    let mut open = 0_usize;
    for (at, byte) in text.bytes().enumerate() {
        match byte {
            b'{' | b'(' | b'[' => open += 1,
            b'}' | b')' | b']' => {
                open = open.saturating_sub(1);
                if open == 0 {
                    return &text[..at];
                }
            }
            _ => {}
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_macro_does_what_the_macros_in_it_do() {
        let source = "# define SHOW(v) print(#v, v)\n#define BOTH(a, b) SHOW(a); \\\n  SHOW(b)\n\
                      #define JOIN(a, b) a##b\n#define AT log(__LINE__)\n#define OTHER AT\n\
                      #define ONE 1\n#define TWO (ONE + ONE)\n #  undef ONE\n#define THREE 3\n";
        let macros = Macros::of(Lang::C, source.as_bytes());
        for (name, sees) in [
            ("SHOW", Sees::Variables),
            ("BOTH", Sees::Variables),
            ("JOIN", Sees::Nothing),
            ("OTHER", Sees::Itself),
            ("TWO", Sees::Nothing),
        ] {
            assert_eq!(macros.see(name), sees, "{name}");
        }
        let place = source.find("#define TWO").unwrap() as u32;
        let end = source.len() as u32;
        for name in ["ONE", "TWO", "THREE"] {
            assert_ne!(macros.versions(name, place), 0, "{name}");
            assert_eq!(macros.versions(name, end), 0, "{name}");
        }
        assert_eq!(macros.versions("JOIN", place), 0);
        let source = "macro_rules! k { () => { 1 } }\nmacro_rules! k { () => { 2 } }\n\
                      macro_rules! show { ($e:expr) => { log(stringify!($e)) } }\n\
                      macro_rules! both { ($e:expr) => { show!($e); k!() } }\nfn f() {}\n";
        let macros = Macros::of(Lang::Rust, source.as_bytes());
        let place = source.find("macro_rules! show").unwrap() as u32;
        assert_eq!(macros.versions("k", place), 0);
        assert_ne!(macros.versions("k both", 1), 0);
        assert_eq!(macros.see("both"), Sees::Variables);
    }
}
