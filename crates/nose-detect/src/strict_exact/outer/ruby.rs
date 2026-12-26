//! What an outer name of a Ruby method stands for.
//!
//! `foo` and `foo(x)` ask the receiver, which is an input of the method like Python's `self`. A
//! constant comes from the modules around the method, then from the parents of its class.
use super::meaning::{Lookup, Meaning};
use super::*;
use nose_il::{is_language_name, scopes_around, unread_hash, Beyond, NameScope};

/// Methods whose result depends on where the call stands.
const OF_PLACE: &[&str] = &[
    "__dir__",
    "autoload",
    "binding",
    "caller",
    "caller_locations",
    "eval",
    "local_variables",
    "require_relative",
];

impl Lookup<'_> {
    pub(super) fn ruby(&self, root: NodeId, name: &str) -> Option<Meaning> {
        let span = self.il.node(root).span;
        let range = (span.start_byte, span.end_byte);
        let around: Vec<&NameScope> = scopes_around(&self.il.name_scopes, range).collect();
        let (file, around) = around.split_last()?;
        if file.beyond == Beyond::Unknown || OF_PLACE.contains(&name) || name.starts_with('\\') {
            return None;
        }
        let hash = stable_symbol_hash(name);
        if name.starts_with(|c: char| c.is_uppercase() || c == ':') {
            return self
                .ruby_constant(file, around, name)
                .map(Meaning::constant);
        }
        // The receiver of a method outside of any class is the program.
        if around.is_empty() {
            return None;
        }
        let definitions = file.definitions(hash);
        let of_file = match definitions.is_empty() {
            true => Meaning::constant(0),
            false => self.defined(file, definitions)?,
        };
        Some(Meaning {
            hash: unread_hash(of_file.hash, hash),
            is_constant: name == "self",
            ..of_file
        })
    }

    fn ruby_constant(&self, file: &NameScope, around: &[&NameScope], name: &str) -> Option<u64> {
        let hash = stable_symbol_hash(name);
        let first = name.split("::").next().unwrap_or("");
        if first.is_empty() {
            return Some(stable_symbol_hash(name.trim_start_matches(':')));
        }
        let first_hash = stable_symbol_hash(first);
        for scope in around.iter().chain([&file]) {
            let definitions = scope.definitions(first_hash);
            if !definitions.is_empty() {
                let found = self.defined(scope, definitions)?;
                return Some(unread_hash(found.hash, hash));
            }
        }
        if is_language_name(Lang::Ruby, first) {
            return Some(hash);
        }
        // Outside of any module nothing tells two programs apart that define it differently.
        let outermost = around.last()?;
        // Another file may add the constant to any module around, to a class as well. Only the
        // outermost one is no part of itself.
        if outermost.owner == first_hash {
            return Some(hash);
        }
        let mut found = hash;
        for scope in around {
            let Beyond::From(parents) = scope.beyond else {
                return None;
            };
            found = unread_hash(unread_hash(found, scope.identity), parents);
        }
        Some(found)
    }
}
