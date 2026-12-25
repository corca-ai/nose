//! Local types that state what the compiler infers without them.
//!
//! Another spelling of the same code has no place for such a type: `reduce(0, ..)` does not say
//! that its total is an `int`, and `{ x in .. }` leaves out what `{ (x: Int) in .. }` says.
use super::{Kind, Lang, TsNode, Walk};

/// Swift methods that call a closure with elements of the receiver.
const ELEMENT_METHODS: &str =
    " map flatMap compactMap filter allSatisfy contains forEach first reduce ";

/// The types a definition names outside its body.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Signature {
    #[default]
    Untyped,
    OnlyInt,
    Other,
}

impl Walk<'_> {
    pub(super) fn note_signature(&mut self, word: &str) {
        let mut open = self.open.iter_mut().rev();
        // A body stands between its definition and the types inside it.
        let Some(open) = open.find(|open| open.kind.is(Kind::FRESH)) else {
            return;
        };
        if open.kind.is(Kind::DEFINITION) {
            open.signature = match open.signature {
                Signature::Untyped | Signature::OnlyInt if word == "int" => Signature::OnlyInt,
                _ => Signature::Other,
            };
        }
    }

    pub(super) fn is_implied_type(&self, node: TsNode) -> bool {
        match self.lang {
            Lang::Swift => self.is_implied_in_closure(node) || self.is_implied_by_literal(node),
            Lang::Java | Lang::C => self.is_implied_int(node),
            Lang::Rust => self.is_destructured(node),
            _ => false,
        }
    }

    /// `xs.map { (x: Int) in .. }`: the elements decide the type, and Swift converts nothing by
    /// itself. For another callee, as in `decode { (x: Int) in .. }`, the closure may decide it.
    fn is_implied_in_closure(&self, node: TsNode) -> bool {
        let mut open = self.open.iter().rev();
        let place =
            open.find(|open| open.kind.is(Kind::FRESH) || open.kind.is(Kind::CLOSURE_SIGNATURE));
        if place.is_none_or(|open| !open.kind.is(Kind::CLOSURE_SIGNATURE))
            || !matches!(self.text(node), "Int" | "[Int]" | "Bool" | "String")
        {
            return false;
        }
        let call = std::iter::successors(node.parent(), TsNode::parent)
            .find(|outer| outer.kind() == "call_expression");
        let callee = call.and_then(|call| call.named_child(0));
        callee.is_some_and(|callee| {
            let method = self.text(callee).rsplit_once('.').map(|(_, method)| method);
            method.is_some_and(|method| super::listed(ELEMENT_METHODS, method))
        })
    }

    /// Swift's `var n: Int = 0` and `var out: [Int] = []`.
    fn is_implied_by_literal(&self, node: TsNode) -> bool {
        let literal = match self.text(node).trim_start_matches([':', ' ']) {
            "Int" => "integer_literal",
            "[Int]" => "array_literal",
            _ => return false,
        };
        let declaration = std::iter::successors(node.parent(), TsNode::parent)
            .take(2)
            .find(|outer| outer.kind() == "property_declaration");
        let value = declaration.and_then(|outer| outer.child_by_field_name("value"));
        value.is_some_and(|value| value.kind() == literal)
    }

    /// The type of `int total = 0`, and of `for (int x : xs)` over a parameter, in a function that
    /// takes and returns nothing but `int`. With another type in the signature, `total += x` could
    /// narrow, so the type counts. `int x = c` counts as well: `c` may be a `char`.
    fn is_implied_int(&self, node: TsNode) -> bool {
        let text = self.text(node);
        if !matches!(text, "int" | "var") {
            return false;
        }
        let Some(statement) = node.parent() else {
            return false;
        };
        let mut open = self.open.iter().rev();
        let function = open.find(|open| open.kind.is(Kind::DEFINITION));
        let only_int = function.is_some_and(|open| open.signature == Signature::OnlyInt);
        match statement.kind() {
            "local_variable_declaration" | "declaration" => statement
                .children_by_field_name("declarator", &mut statement.walk())
                .all(|declared| {
                    let value = declared.child_by_field_name("value");
                    value.is_some_and(|value| {
                        let number = self.text(value);
                        if number.starts_with(|c: char| c.is_ascii_digit()) {
                            only_int && number.bytes().all(|c| c.is_ascii_digit())
                        } else {
                            // `var` takes over the type of a value that is no number.
                            text == "var"
                        }
                    })
                }),
            "enhanced_for_statement" => only_int && self.runs_over_parameter(statement),
            _ => false,
        }
    }

    /// Whether `for (.. : xs)` reads a parameter `int[] xs`. Java allows no local `xs` beside it.
    fn runs_over_parameter(&self, statement: TsNode) -> bool {
        let value = statement.child_by_field_name("value");
        let Some(value) = value.filter(|value| value.kind() == "identifier") else {
            return false;
        };
        let method = std::iter::successors(statement.parent(), TsNode::parent)
            .find(|outer| outer.kind() == "method_declaration");
        let Some(parameters) = method.and_then(|m| m.child_by_field_name("parameters")) else {
            return false;
        };
        let found = parameters
            .named_children(&mut parameters.walk())
            .any(|parameter| {
                let part = |field| parameter.child_by_field_name(field).map(|n| self.text(n));
                part("name") == Some(self.text(value)) && part("type") == Some("int[]")
            });
        found
    }

    /// Rust's `let Reading { today, .. } = row;` names the type that `row` has anyway.
    fn is_destructured(&self, node: TsNode) -> bool {
        let mut parents = self.tree.parents(node);
        parents.next().is_some_and(|p| p.kind() == "struct_pattern")
            && parents.next().is_some_and(|outer| {
                outer.kind() == "let_declaration"
                    && outer.child_by_field_name("alternative").is_none()
            })
    }

    fn text(&self, node: TsNode) -> &str {
        std::str::from_utf8(&self.src[node.start_byte()..node.end_byte()]).unwrap_or("?")
    }
}
