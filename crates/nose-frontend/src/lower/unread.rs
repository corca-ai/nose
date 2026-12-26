//! Record the source text that lowering left out of the IL.
//!
//! The IL drops types, defaults, `*rest` markers and syntax a frontend does not read. Units that
//! differ only there have equal value fingerprints without behaving alike. Instead of one rule per
//! construct, this pass compares the finished IL with the syntax tree and records each token no IL
//! node stands for, so a construct nobody thought of is recorded as well. The exact channel
//! compares the record: equal text on both sides keeps the match.
mod assumed;
mod dropped;
mod grammar;
mod implied;
mod words;

use super::flat_tree::{FlatNode, FlatTree};
use super::*;
use dropped::Lowered;
use grammar::{Field, Grammar, Kind};
use implied::Signature;
use nose_il::{stable_symbol_hash, unread_hash, UnreadKind, UnreadSource};
use rustc_hash::{FxHashMap, FxHashSet};
use words::{is_inert_word, is_parameter_marker, is_structure_word};

/// How many enclosing syntax nodes may carry the name of a token.
const NAME_REACH: usize = 6;

/// Annotations that only inform the compiler or the reader.
pub(super) const INERT_ANNOTATIONS: &str = " Override Deprecated SuppressWarnings SafeVarargs \
     Nullable NonNull NotNull Nonnull CheckForNull Null ParametricNullness \
     FunctionalInterface inline allow warn deny expect must_use doc cold track_caller inlinable \
     usableFromInline discardableResult available ";

fn listed(list: &str, word: &str) -> bool {
    list.split_ascii_whitespace().any(|entry| entry == word)
}

/// Type names of a file whose meaning is proven, with that meaning in words.
pub(super) type Aliases = Vec<(String, [&'static str; 2])>;

/// The byte and 32-bit names a C file gets from its own or its headers' typedefs.
pub(super) fn type_aliases(lo: &Lowering) -> Aliases {
    if lo.lang != Lang::C {
        return Vec::new();
    }
    let known = [
        ("uint8_t", ["unsigned", "char"]),
        ("uint32_t", ["unsigned", "int"]),
    ];
    let known = known.map(|(name, words)| (name.to_string(), words));
    let words = lo.unsigned_32_aliases.iter();
    let words = words.map(|known| (known.alias.clone(), ["unsigned", "int"]));
    let bytes = lo.type_domain_aliases.iter();
    let bytes = bytes.filter(|known| known.domain == DomainEvidence::ByteArray);
    let bytes = bytes.map(|known| (known.alias.clone(), ["unsigned", "char"]));
    known.into_iter().chain(words).chain(bytes).collect()
}

pub(super) fn record_unread_source(
    il: &mut Il,
    tree: &FlatTree,
    src: &[u8],
    interner: &Interner,
    aliases: &Aliases,
) {
    let mut walk = Walk {
        tree,
        interner,
        read: read_spans(il),
        lowered: Lowered::new(il),
        collections: collection_parameters(il),
        builtin_classes: assumed::builtin_classes(il),
        known_calls: assumed::known_rust_calls(il),
        src,
        valid: std::str::from_utf8(src).ok(),
        lang: il.meta.lang,
        aliases,
        grammar: Grammar::new(il.meta.lang, tree),
        open: Vec::new(),
        out: Vec::new(),
    };
    walk.run();
    il.edit().unread = walk.out;
}

/// What the IL knows about one span.
#[derive(Default)]
struct Read {
    node: bool,
    /// A literal, a name or a path.
    plain: bool,
    /// A known library call.
    known_call: bool,
    /// The same for names only: `typeof x === "object"` is one comparison.
    names_inside: bool,
    /// The same for a call that became a tagged sequence.
    tagged: bool,
    name: Option<Symbol>,
    more_names: Vec<Symbol>,
    /// Some node of the span is more than a literal or a name.
    compound: bool,
}

/// Parameters that lowering knows to be sequences, such as `List<T>`, `Queue<T>` or `&[T]`.
fn collection_parameters(il: &Il) -> FxHashSet<u32> {
    let records = il.evidence.iter().filter(|record| {
        let sequence = matches!(
            record.kind,
            EvidenceKind::Domain(DomainEvidence::Collection | DomainEvidence::Array)
        );
        sequence && record.status == EvidenceStatus::Asserted
    });
    records
        .filter_map(|record| match record.anchor {
            EvidenceAnchor::Param { span } => Some(span.start_byte),
            _ => None,
        })
        .collect()
}

fn read_spans(il: &Il) -> FxHashMap<(u32, u32), Read> {
    let mut read: FxHashMap<(u32, u32), Read> = FxHashMap::default();
    read.reserve(il.nodes.len());
    for node in &il.nodes {
        if node.kind == NodeKind::Block {
            continue;
        }
        let entry = read
            .entry((node.span.start_byte, node.span.end_byte))
            .or_default();
        entry.node |= node.kind != NodeKind::Param;
        let plain = matches!(node.kind, NodeKind::Lit | NodeKind::Var);
        entry.compound |= !plain;
        entry.plain |= plain;
        entry.known_call |= matches!(node.payload, Payload::Builtin(_));
        entry.names_inside |= matches!(node.kind, NodeKind::BinOp | NodeKind::UnOp | NodeKind::HoF);
        entry.tagged |= node.kind == NodeKind::Seq && matches!(node.payload, Payload::Name(_));
        if let Payload::Name(name) = node.payload {
            match entry.name {
                None => entry.name = Some(name),
                Some(known) if known == name => {}
                Some(_) => entry.more_names.push(name),
            }
        }
    }
    read
}

impl Read {
    /// The frontend made the node from the text itself, so types inside are part of what it
    /// recognized. In `int c = a;` the variable may have the span of the whole declaration; that
    /// says nothing about the type.
    fn reads_types(&self) -> bool {
        self.known_call || self.plain && !self.compound
    }

    fn reads_names(&self, kind: Kind) -> bool {
        self.known_call || self.plain || self.names_inside || self.tagged && kind.is(Kind::CALL)
    }

    fn names(&self, name: Option<Symbol>) -> bool {
        name.is_some() && (self.name == name || name.is_some_and(|n| self.more_names.contains(&n)))
    }

    /// Whether it is an inner variable `name` that hides an outer one.
    fn names_hiding(&self, name: &str, interner: &Interner) -> bool {
        let mut names = self.name.iter().chain(&self.more_names);
        names.any(|&it| {
            let hiding = interner.resolve(it).strip_prefix(nose_il::HIDING_VARIABLE);
            hiding.is_some_and(|it| it.trim_start_matches(nose_il::HIDING_VARIABLE) == name)
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    /// Code counts when the IL has no node or name for it.
    Code,
    /// A type or an annotation counts whatever the IL knows.
    Type,
    /// A default, or a marker such as `*rest`.
    Binding,
    /// Access and other modifiers.
    Modifier,
    /// Text without effect.
    Ignored,
}

/// The type text of one parameter, collected until the parameter ends.
struct Param {
    start_byte: u32,
    position: u64,
    /// Where its record belongs in the output.
    at: usize,
    names: usize,
    text: u64,
}

/// A syntax node whose children are being visited.
struct Open {
    /// Where the nodes inside end in the list of nodes.
    end: usize,
    kind: Kind,
    span: (u32, u32),
    role: Role,
    in_param: bool,
    /// Nothing below is in the IL.
    dropped: bool,
    param: Option<Param>,
    /// For a definition: the types it declares outside its body.
    signature: Signature,
    /// Named children seen so far.
    children: u64,
}

/// A token and where it stands.
struct Token {
    span: (u32, u32),
    named: bool,
    role: Role,
    in_param: bool,
    position: u64,
}

struct Walk<'a> {
    tree: &'a FlatTree<'a>,
    interner: &'a Interner,
    read: FxHashMap<(u32, u32), Read>,
    lowered: Lowered,
    /// Where parameters start whose container type lowering has read.
    collections: FxHashSet<u32>,
    /// Where names of classes stand that cannot be called without `new`.
    builtin_classes: FxHashSet<u32>,
    /// The Rust calls of library functions that nose models, with what `&` means to them.
    known_calls: FxHashSet<(u32, u32)>,
    src: &'a [u8],
    /// `src`, if all of it is valid. To check each token again takes longer than to read it.
    valid: Option<&'a str>,
    lang: Lang,
    aliases: &'a Aliases,
    grammar: Grammar,
    open: Vec<Open>,
    out: Vec<UnreadSource>,
}

impl<'a> Walk<'a> {
    fn source(&self, (start, end): (u32, u32)) -> Option<&'a str> {
        let range = start as usize..end as usize;
        match self.valid {
            Some(text) => text.get(range),
            None => std::str::from_utf8(&self.src[range]).ok(),
        }
    }

    fn run(&mut self) {
        let tree = self.tree;
        let mut at = 0;
        while at < tree.items.len() {
            let item = tree.items[at];
            while self.open.last().is_some_and(|open| open.end <= at) {
                self.leave();
            }
            let comment = item.is_extra() && !item.is_error();
            at = match !comment && self.enter(at, item) {
                true => at + 1,
                false => item.end as usize,
            };
        }
        while !self.open.is_empty() {
            self.leave();
        }
    }

    /// Open `node`, or record it and return `false` when it is a token.
    fn enter(&mut self, at: usize, item: FlatNode) -> bool {
        let (node, field) = (self.tree.nodes[at], self.grammar.field(item.field));
        let has_children = item.end as usize > at + 1;
        // In JavaScript this is mostly a Flow type, which does nothing when the program runs.
        let inert = item.is_extra() && !self.typed();
        if item.is_error() && (inert || !has_children) {
            // `y: __owned String`, where the grammar does not know the modifier.
            let kind = if inert {
                UnreadKind::Assumed
            } else {
                UnreadKind::Meaning
            };
            self.record(node, kind);
            return false;
        }
        let kind = self.grammar.kind(item.kind, node);
        let named = item.is_named();
        let (outer_role, in_param, outer, position) = match self.open.last_mut() {
            Some(open) => {
                open.children += u64::from(named);
                (open.role, open.in_param, open.kind, open.children)
            }
            None => (Role::Code, false, Kind::default(), 0),
        };
        let role = self.role(node, kind, field, outer_role, in_param);
        let span = item.span();
        let is_leaf = !item.holds_named() || kind.is(Kind::TEXT);
        if !has_children || named && role != Role::Modifier && is_leaf {
            if is_declared_name(kind, field, outer, in_param) {
                if role != Role::Ignored && outer.is(Kind::DEFINITION) {
                    // It only matters for a definition inside the unit, such as a method of an
                    // object that the unit makes.
                    self.record(node, UnreadKind::Assumed);
                }
            } else if role != Role::Ignored {
                self.token(&Token {
                    span,
                    named,
                    role,
                    in_param,
                    position,
                });
            }
            return false;
        }
        let read = (role == Role::Code && !in_param).then(|| self.read.get(&span));
        if read.flatten().is_some_and(|read| !read.compound) {
            // A literal or a path: nothing below it is unread.
            return false;
        }
        let starts =
            !in_param && named && (outer.is(Kind::PARAMETER_LIST) || kind.is(Kind::PARAMETER));
        let param = starts.then(|| Param {
            start_byte: span.0,
            position,
            at: self.out.len(),
            names: node
                .children_by_field_name("name", &mut node.walk())
                .count()
                .max(1),
            text: 0,
        });
        let dropped = role == Role::Code && !in_param && self.is_dropped(item, kind);
        self.open.push(Open {
            end: item.end as usize,
            dropped,
            kind,
            span,
            role,
            in_param: (in_param || starts) && !kind.is(Kind::FRESH),
            param,
            signature: Signature::default(),
            children: 0,
        });
        true
    }

    fn leave(&mut self) {
        let left = self.open.pop();
        let is_block = |open: &Open| open.dropped && open.kind.is(Kind::FRESH);
        if let Some(block) = left.as_ref().filter(|open| is_block(open)) {
            // Where indentation ends a block, no token does.
            self.push(
                block.span.1 - 1,
                UnreadKind::Meaning,
                stable_symbol_hash("}"),
            );
        }
        let param = left.and_then(|open| open.param);
        if let Some(param) = param.filter(|param| param.text != 0) {
            // `a, b int` declares what `a int, b int` does.
            let piece = UnreadSource {
                start_byte: param.start_byte,
                kind: UnreadKind::Meaning,
                text: param.text,
            };
            let pieces = std::iter::repeat_n(piece, param.names);
            self.out.splice(param.at..param.at, pieces);
        }
    }

    /// Whether types and annotations of parameters are looked at when the program runs.
    fn typed(&self) -> bool {
        !matches!(
            self.lang,
            Lang::Python | Lang::JavaScript | Lang::TypeScript | Lang::Ruby
        )
    }

    fn role(&self, node: TsNode, kind: Kind, field: Field, outer: Role, in_param: bool) -> Role {
        if outer == Role::Ignored || kind.is(Kind::INERT) || self.is_docstring(node, kind) {
            return Role::Ignored;
        }
        if kind.is(Kind::FRESH) {
            return Role::Code;
        }
        if outer == Role::Type {
            return outer;
        }
        if kind.is(Kind::ANNOTATION) {
            let inert = listed(INERT_ANNOTATIONS, self.annotation_name(node));
            return if inert { Role::Ignored } else { Role::Type };
        }
        if kind.is(Kind::MODIFIER) {
            return Role::Modifier;
        }
        if kind.is(Kind::CLOSURE_SIGNATURE) {
            return outer;
        }
        if kind.is(Kind::TYPE) || field == Field::Type {
            return if self.typed() && !self.is_implied_type(node) {
                Role::Type
            } else {
                Role::Ignored
            };
        }
        if kind.is(Kind::DEFAULT) || field == Field::Default || in_param && field == Field::Value {
            return Role::Binding;
        }
        outer
    }

    fn is_docstring(&self, node: TsNode, kind: Kind) -> bool {
        self.lang == Lang::Python
            && kind.is(Kind::EXPRESSION_STATEMENT)
            && node.named_child_count() == 1
            && node
                .named_child(0)
                .is_some_and(|child| child.kind() == "string")
    }

    fn annotation_name(&self, node: TsNode) -> &str {
        std::str::from_utf8(&self.src[node.start_byte()..node.end_byte()])
            .unwrap_or("")
            .trim_start_matches(['@', '#', '!', '['])
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .next()
            .unwrap_or("")
    }

    fn token(&mut self, token: &Token) {
        let (span, role) = (token.span, token.role);
        let Some(text) = self.source(span) else {
            return;
        };
        let word = text
            .bytes()
            .any(|c| c.is_ascii_alphanumeric() || !c.is_ascii());
        // `f(*rest)`, and `f(a, *, b)` or `f(a, /, b)`, where the marker stands in the list itself.
        let outer = self.open.last().map_or(Kind::default(), |open| open.kind);
        let marker = !word
            && (token.in_param || outer.is(Kind::PARAMETER_LIST))
            && is_parameter_marker(text);
        // `constructor(public a: A)` stores `a` in a field.
        let makes_field = role == Role::Modifier && token.in_param && self.lang == Lang::TypeScript;
        let counts = match role {
            Role::Ignored => false,
            Role::Type => {
                (word || is_parameter_marker(text))
                    && !self.is_read_type()
                    && !self.is_read_container(token)
            }
            Role::Modifier if makes_field => word,
            Role::Modifier => word && !is_inert_word(text) && !self.is_access_static(text),
            Role::Code | Role::Binding => {
                marker
                    || role == Role::Binding && !word && !listed(" = ( ) [ ] { } , : ", text)
                    || self.is_dropped_word(token, text)
                    || text == "var" && self.is_shared_by_closures()
                    || self.is_changed_operand(token, text)
                    || word && token.named && !self.is_read(token, text)
            }
        };
        if !counts {
            if word && self.is_assumed(token, text) {
                self.push(span.0, UnreadKind::Assumed, stable_symbol_hash(text));
            }
            return;
        }
        if role == Role::Type && word {
            self.note_signature(text);
        }
        if role == Role::Binding || makes_field || marker && (!self.typed() || text == "...") {
            // `f(a, b=1)` and `f(a=1, b)` differ in which parameter has the default.
            let param = self.open.iter().rev().find_map(|open| open.param.as_ref());
            let position = param.map_or(token.position, |param| param.position);
            let text = unread_hash(position, stable_symbol_hash(text));
            self.push(span.0, UnreadKind::Binding, text);
            return;
        }
        match self.aliases.iter().find(|(alias, _)| alias == text) {
            Some((_, words)) => {
                for word in words {
                    self.meaning(token, word);
                }
            }
            None => self.meaning(token, text),
        }
    }

    fn meaning(&mut self, token: &Token, text: &str) {
        let hash = stable_symbol_hash(text);
        let mut open = self.open.iter_mut().rev();
        match open.find_map(|open| open.param.as_mut()) {
            Some(param) if token.in_param => param.text = unread_hash(param.text, hash),
            _ => self.push(token.span.0, UnreadKind::Meaning, hash),
        }
    }

    fn push(&mut self, start_byte: u32, kind: UnreadKind, text: u64) {
        self.out.push(UnreadSource {
            start_byte,
            kind,
            text,
        });
    }

    /// `static` on a function is about access; on a C variable it keeps the value between calls.
    fn is_access_static(&self, text: &str) -> bool {
        let mut outer = self.open.iter().rev().take(2);
        text == "static" && !outer.any(|open| open.kind.is(Kind::DECLARATION))
    }

    /// Whether the innermost IL node around the token accounts for a type inside it.
    fn is_read_type(&self) -> bool {
        self.open
            .iter()
            .rev()
            .find_map(|open| Some((open.role, self.read.get(&open.span)?)))
            .is_some_and(|(role, read)| read.reads_types() || role == Role::Type && read.node)
    }

    /// Whether the token only names the container of a parameter known to be a sequence. The type of
    /// the elements still counts.
    fn is_read_container(&self, token: &Token) -> bool {
        if !token.in_param || self.collections.is_empty() {
            return false;
        }
        let mut containers = 0;
        for open in self.open.iter().rev() {
            if let Some(param) = &open.param {
                return containers == 1 && self.collections.contains(&param.start_byte);
            }
            if open.kind.is(Kind::CONTAINER) {
                containers += 1;
                let own = self.open.last().is_some_and(|last| last.span == open.span);
                // In `T[]` the name is the one of the elements.
                let element = open.kind.is(Kind::ARRAY) || open.children != 1;
                if !own || token.named && element {
                    return false;
                }
            }
        }
        false
    }

    /// Whether the IL has a node or a name for the token.
    fn is_read(&self, token: &Token, text: &str) -> bool {
        let own = self.read.get(&token.span);
        if own.is_some_and(|read| read.node) {
            return true;
        }
        let name = self.interner.get(text);
        if own.is_some_and(|read| read.names(name)) {
            return true;
        }
        let mut inside = true;
        for (reach, open) in self.open.iter().rev().enumerate() {
            let Some(read) = self.read.get(&open.span) else {
                continue;
            };
            if inside && read.node && read.reads_names(open.kind)
                || reach < NAME_REACH && read.names(name)
            {
                return true;
            }
            inside &= !read.node;
            if !inside && reach >= NAME_REACH {
                break;
            }
        }
        false
    }
}

/// The name a definition or a parameter introduces: renaming it changes nothing.
fn is_declared_name(kind: Kind, field: Field, outer: Kind, in_param: bool) -> bool {
    match field {
        Field::Name if outer.is(Kind::DEFINITION) => kind.is(Kind::IDENTIFIER),
        Field::Declarator => kind.is(Kind::IDENTIFIER) && outer.is(Kind::FUNCTION_DECLARATOR),
        Field::Name | Field::Pattern => {
            in_param && kind.is(Kind::IDENTIFIER) && !kind.is(Kind::TYPE_IDENTIFIER)
        }
        // `(a, b)` in a language without types, or in a lambda.
        Field::Other if outer.is(Kind::PARAMETER_LIST) => {
            kind.is(Kind::IDENTIFIER) && !kind.is(Kind::TYPE_IDENTIFIER)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests;
