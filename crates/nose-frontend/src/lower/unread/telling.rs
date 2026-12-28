//! Tokens that lowering reads without a trace although they change what the code does: the suffix
//! of `1u16`, the `ifndef` of a condition, the end of a block at which values are dropped.
use super::*;

const RUST_INTEGERS: [&str; 12] = [
    "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize",
];

/// Methods whose result holds something until it is dropped.
const GUARDS: &str = " lock read write borrow borrow_mut try_lock try_read try_write try_borrow \
     try_borrow_mut ";

/// Whether [`Walk::tell`] looks at nodes of this kind.
pub(super) fn may_tell(lang: Lang, kind: &str) -> bool {
    match lang {
        Lang::Rust => matches!(kind, "integer_literal" | "block" | "call_expression"),
        Lang::Swift => kind == "do_statement",
        Lang::C => matches!(kind, "||" | "&&" | "#ifdef" | "#ifndef"),
        Lang::Java => kind == "assert",
        Lang::Python => matches!(kind, "is" | "is not"),
        Lang::Ruby => kind == ":",
        _ => false,
    }
}

impl Walk<'_> {
    /// Record what the node `at` says beyond its place in the IL.
    pub(super) fn tell(&mut self, at: usize) {
        let kind = self.tree.nodes[at].kind();
        let said = match kind {
            "integer_literal" => {
                let text = self.source(self.tree.items[at].span()).unwrap_or("");
                let suffix = RUST_INTEGERS.iter().find(|&&end| text.ends_with(end));
                suffix.copied().map(stable_symbol_hash)
            }
            "block" | "do_statement" => return self.tell_scope(at),
            "call_expression" => self.temporary_guard(at),
            "||" | "&&" => self
                .is_number_of_operands(at)
                .then(|| stable_symbol_hash(kind)),
            "is" | "is not" => (!self.is_with_singleton(at)).then(|| stable_symbol_hash(kind)),
            // `"a": 1` has a symbol for its key, and `"a" => 1` a string.
            ":" => {
                (self.kind_at(self.sibling(at, 0)) == "string").then(|| stable_symbol_hash(kind))
            }
            _ => Some(stable_symbol_hash(kind)),
        };
        if let Some(text) = said {
            self.push(self.tree.items[at].start_byte, UnreadKind::Meaning, text);
        }
    }

    fn parent(&self, at: usize) -> usize {
        self.tree.items[at].parent as usize
    }

    fn kind_at(&self, at: usize) -> &'static str {
        self.tree.nodes[at].kind()
    }

    fn named_inside(&self, at: usize) -> impl Iterator<Item = usize> + '_ {
        let items = &self.tree.items;
        let end = items[at].end as usize;
        let next = move |&child: &usize| Some(items[child].end as usize).filter(|&it| it < end);
        let first = Some(at + 1).filter(|&it| it < end);
        std::iter::successors(first, next)
            .filter(|&child| items[child].is_named() && !items[child].is_extra())
    }

    /// The named child number `index` of the parent of `at`, or the parent.
    fn sibling(&self, at: usize, index: usize) -> usize {
        let parent = self.parent(at);
        self.named_inside(parent).nth(index).unwrap_or(parent)
    }

    /// At the end of a block the values it holds are dropped, and a `defer` in it runs. The IL has
    /// the statements only, so record how many of them the block has and where it stands.
    fn tell_scope(&mut self, at: usize) {
        let body = match self.kind_at(at) {
            "do_statement" => {
                let mut inside = self.named_inside(at);
                inside.find(|&it| self.kind_at(it) == "statements")
            }
            _ => Some(at),
        };
        let ends_with_outer = self.ends_with_outer(at);
        let Some(body) = body.filter(|_| !ends_with_outer) else {
            return;
        };
        let holds = |it| match self.kind_at(it) {
            "let_declaration" => self.may_hold(it),
            // The grammar of Swift takes `defer { .. }` for a call.
            kind => kind == "call_expression" && self.starts_with(it, b"defer"),
        };
        if !self.named_inside(body).any(holds) {
            return;
        }
        let place = self.named_inside(self.parent(at)).position(|it| it == at);
        let statements = self.named_inside(body).count();
        let text = unread_hash(stable_symbol_hash("{}"), place.unwrap_or(0) as u64);
        let text = unread_hash(text, statements as u64);
        self.push(self.tree.items[at].start_byte, UnreadKind::Meaning, text);
    }

    /// Whether nothing runs between the end of the block and the end of what it belongs to.
    fn ends_with_outer(&self, at: usize) -> bool {
        let mut inner = at;
        loop {
            let outer = self.parent(inner);
            let is_last = self.named_inside(outer).last() == Some(inner);
            match self.kind_at(outer) {
                "block" | "statements" if !is_last => return false,
                "block" | "statements" => return true,
                "expression_statement" | "unsafe_block" => inner = outer,
                "let_declaration"
                | "arguments"
                | "binary_expression"
                | "return_expression"
                | "assignment_expression" => return false,
                // The body of a function, a branch or a loop.
                _ => return true,
            }
        }
    }

    /// Whether `let` binds what a call made, which may do something when it is dropped.
    fn may_hold(&self, declaration: usize) -> bool {
        let value = self.tree.nodes[declaration].child_by_field_name("value");
        value.is_some_and(|value| {
            matches!(
                value.kind(),
                "call_expression"
                    | "macro_invocation"
                    | "struct_expression"
                    | "try_expression"
                    | "await_expression"
                    | "match_expression"
                    | "if_expression"
            )
        })
    }

    /// `b.go(a.lock().get())` holds the lock while `go` runs, and `let x = a.lock().get(); b.go(x)`
    /// does not: a temporary value lives as long as its statement.
    fn temporary_guard(&self, at: usize) -> Option<u64> {
        let node = self.tree.nodes[at];
        let arguments = node.child_by_field_name("arguments")?;
        let method = node.child_by_field_name("function")?;
        let name = method.child_by_field_name("field")?;
        let span = |node: TsNode| (node.start_byte() as u32, node.end_byte() as u32);
        if arguments.named_child_count() > 0 || !listed(GUARDS, self.source(span(name))?) {
            return None;
        }
        let mut at = at;
        // `a.lock().unwrap()` and `a.lock()?` are still the guard.
        loop {
            let outer = self.parent(at);
            let unwraps = match self.kind_at(outer) {
                "try_expression" | "await_expression" => true,
                "field_expression" => {
                    let name = self.tree.nodes[outer].child_by_field_name("field")?;
                    listed(" unwrap expect await ", self.source(span(name))?)
                }
                "call_expression" => self.sibling(at, 0) == at,
                _ => false,
            };
            if !unwraps {
                break;
            }
            at = outer;
        }
        if self.kind_at(self.parent(at)) == "let_declaration" {
            return None;
        }
        // Up to the statement or the body of a closure.
        while !matches!(
            self.kind_at(self.parent(at)),
            "block" | "closure_expression" | "source_file"
        ) && self.parent(at) != at
        {
            at = self.parent(at);
        }
        let mut statement = self.kind_at(at);
        if statement == "expression_statement" {
            statement = self
                .named_inside(at)
                .next()
                .map_or("", |it| self.kind_at(it));
        }
        let lasting = match statement {
            "let_declaration" | "match_expression" | "if_expression" | "while_expression"
            | "for_expression" => statement,
            _ => "",
        };
        Some(unread_hash(
            stable_symbol_hash("guard"),
            stable_symbol_hash(lasting),
        ))
    }

    /// In C `a || b` is 0 or 1, while the IL has one of the operands. That matters where the value
    /// is used and an operand may be another number.
    fn is_number_of_operands(&self, at: usize) -> bool {
        if [0, 1].iter().all(|&it| self.is_truth(self.sibling(at, it))) {
            return false;
        }
        let mut inner = self.parent(at);
        loop {
            let outer = self.parent(inner);
            match self.kind_at(outer) {
                "parenthesized_expression" => {}
                "binary_expression" if self.is_logical(outer) => {}
                "unary_expression" => return !self.starts_with(outer, b"!"),
                "conditional_expression" => return self.sibling(inner, 0) != inner,
                "if_statement" | "while_statement" | "do_statement" | "for_statement" => {
                    return false
                }
                _ => return true,
            }
            if outer == inner {
                return true;
            }
            inner = outer;
        }
    }

    fn is_logical(&self, at: usize) -> bool {
        let operator = self.tree.nodes[at].child_by_field_name("operator");
        operator.is_some_and(|it| matches!(it.kind(), "||" | "&&"))
    }

    fn starts_with(&self, at: usize, text: &[u8]) -> bool {
        self.src[self.tree.items[at].start_byte as usize..].starts_with(text)
    }

    /// Whether a C expression is 0 or 1 by its form.
    fn is_truth(&self, at: usize) -> bool {
        match self.kind_at(at) {
            "parenthesized_expression" => self
                .named_inside(at)
                .next()
                .is_some_and(|it| self.is_truth(it)),
            "binary_expression" => {
                let operator = self.tree.nodes[at].child_by_field_name("operator");
                operator.is_some_and(|it| {
                    let kind = it.kind();
                    matches!(kind, "||" | "&&" | "==" | "!=" | "<" | "<=" | ">" | ">=")
                })
            }
            "unary_expression" => self.starts_with(at, b"!"),
            "true" | "false" => true,
            _ => false,
        }
    }

    /// `x is None` asks what `x == None` does.
    fn is_with_singleton(&self, at: usize) -> bool {
        let mut operands = self.named_inside(self.parent(at));
        operands.any(|it| matches!(self.kind_at(it), "none" | "true" | "false" | "ellipsis"))
    }
}
