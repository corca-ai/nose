//! What the node kinds and fields of the grammars mean to the unread-source pass.
use super::telling::may_tell;
use super::{FlatTree, Lang, TsNode};

const CLOSURE_SIGNATURE: &str = "lambda_function_type";

/// The meaning of a node kind, as a set of the constants below.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) struct Kind(u32);

impl Kind {
    pub(super) const PARAMETER_LIST: Self = Self(1);
    /// A parameter that stands directly in its function.
    pub(super) const PARAMETER: Self = Self(1 << 1);
    /// A body or a definition, where code starts afresh.
    pub(super) const FRESH: Self = Self(1 << 2);
    pub(super) const DEFINITION: Self = Self(1 << 3);
    pub(super) const ANNOTATION: Self = Self(1 << 4);
    pub(super) const MODIFIER: Self = Self(1 << 5);
    pub(super) const TYPE: Self = Self(1 << 6);
    /// Checked by a compiler only.
    pub(super) const INERT: Self = Self(1 << 7);
    pub(super) const DEFAULT: Self = Self(1 << 8);
    pub(super) const IDENTIFIER: Self = Self(1 << 9);
    pub(super) const TYPE_IDENTIFIER: Self = Self(1 << 10);
    pub(super) const FUNCTION_DECLARATOR: Self = Self(1 << 11);
    pub(super) const DECLARATION: Self = Self(1 << 12);
    pub(super) const EXPRESSION_STATEMENT: Self = Self(1 << 13);
    pub(super) const CALL: Self = Self(1 << 14);
    /// The `(x: Int) -> Int` before the `in` of a Swift closure.
    pub(super) const CLOSURE_SIGNATURE: Self = Self(1 << 15);
    /// `List<T>` or `[T]`: a type with the type of its elements inside.
    pub(super) const CONTAINER: Self = Self(1 << 16);
    /// `T[]`, where the first name is the type of the elements.
    pub(super) const ARRAY: Self = Self(1 << 17);
    pub(super) const LOOP: Self = Self(1 << 18);
    /// Text between quotes, which is one token although escapes stand out in it.
    pub(super) const TEXT: Self = Self(1 << 19);
    /// `#if` and `#elif`, whose condition the IL leaves out.
    pub(super) const PREPROCESSOR_IF: Self = Self(1 << 20);
    pub(super) const TRY: Self = Self(1 << 21);
    pub(super) const STATEMENT: Self = Self(1 << 22);
    pub(super) const ARGUMENTS: Self = Self(1 << 23);
    pub(super) const MEMBER: Self = Self(1 << 24);
    /// Rust's `(x)` and `&x`, inside which `x` is still the operand of what is around.
    pub(super) const WRAPPER: Self = Self(1 << 25);
    /// What `Walk::tell` looks at.
    pub(super) const TELLING: Self = Self(1 << 26);
    const KNOWN: Self = Self(1 << 27);

    pub(super) fn is(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    fn read(lang: Lang, kind: &str) -> Self {
        let definition = is_definition(kind);
        let sets = [
            (Self::PARAMETER_LIST, is_parameter_list(kind)),
            (Self::PARAMETER, kind == "parameter"),
            (Self::FRESH, definition || is_body(kind)),
            (Self::DEFINITION, definition),
            (Self::ANNOTATION, is_annotation(lang, kind)),
            (Self::MODIFIER, is_modifier(kind)),
            (Self::TYPE, is_type(kind) && kind != CLOSURE_SIGNATURE),
            (Self::CLOSURE_SIGNATURE, kind == CLOSURE_SIGNATURE),
            (
                Self::CONTAINER,
                matches!(kind, "generic_type" | "array_type"),
            ),
            (Self::ARRAY, kind == "array_type"),
            (
                Self::INERT,
                matches!(kind, "throws" | "lifetime" | "visibility_modifier"),
            ),
            (
                Self::DEFAULT,
                lang == Lang::Ruby && matches!(kind, "keyword_parameter" | "optional_parameter"),
            ),
            (Self::IDENTIFIER, kind.ends_with("identifier")),
            (Self::TYPE_IDENTIFIER, kind == "type_identifier"),
            (Self::FUNCTION_DECLARATOR, kind == "function_declarator"),
            (Self::DECLARATION, kind == "declaration"),
            (
                Self::LOOP,
                matches!(
                    kind,
                    "for_statement" | "for_in_statement" | "while_statement" | "do_statement"
                ),
            ),
            (Self::TEXT, kind == "string_content"),
            (Self::TRY, kind == "try_statement"),
            (Self::ARGUMENTS, kind == "arguments"),
            (Self::MEMBER, kind == "field_expression"),
            (
                Self::WRAPPER,
                matches!(kind, "parenthesized_expression" | "reference_expression"),
            ),
            (Self::STATEMENT, kind.ends_with("_statement")),
            (
                Self::PREPROCESSOR_IF,
                matches!(kind, "preproc_if" | "preproc_elif"),
            ),
            (Self::TELLING, may_tell(lang, kind)),
            (Self::EXPRESSION_STATEMENT, kind == "expression_statement"),
            (
                Self::CALL,
                matches!(kind, "call_expression" | "call" | "method_invocation"),
            ),
        ];
        let set = sets.iter().filter(|(_, holds)| *holds);
        Self(set.fold(Self::KNOWN.0, |all, (one, _)| all | one.0))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Field {
    Type,
    Default,
    Value,
    Name,
    Pattern,
    Declarator,
    Other,
}

impl Field {
    fn read(lang: Lang, field: &str) -> Self {
        match field {
            "type" | "return_type" => Self::Type,
            "result" if lang == Lang::Go => Self::Type,
            "default_value" => Self::Default,
            "value" => Self::Value,
            "name" => Self::Name,
            "pattern" | "external_name" => Self::Pattern,
            "declarator" => Self::Declarator,
            _ => Self::Other,
        }
    }
}

/// Each kind and field is read once per file; the ids index the answers.
pub(super) struct Grammar {
    lang: Lang,
    kinds: Vec<Kind>,
    fields: Vec<Field>,
}

impl Grammar {
    pub(super) fn new(lang: Lang, tree: &FlatTree) -> Self {
        let grammar = tree.nodes.first().map(TsNode::language);
        let last = grammar.as_ref().map_or(0, |grammar| grammar.field_count());
        let name = |id| grammar.as_ref()?.field_name_for_id(id);
        let read = |id| Field::read(lang, name(id as u16).unwrap_or(""));
        Self {
            lang,
            kinds: Vec::new(),
            fields: (0..=last).map(read).collect(),
        }
    }

    pub(super) fn kind(&mut self, id: u16, node: TsNode) -> Kind {
        // The id of a syntax error is the largest one.
        if id == u16::MAX {
            return Kind::read(self.lang, node.kind());
        }
        let id = usize::from(id);
        if id >= self.kinds.len() {
            self.kinds.resize(id + 1, Kind::default());
        }
        if self.kinds[id] == Kind::default() {
            self.kinds[id] = Kind::read(self.lang, node.kind());
        }
        self.kinds[id]
    }

    pub(super) fn field(&self, id: u16) -> Field {
        self.fields[usize::from(id)]
    }
}

fn is_parameter_list(kind: &str) -> bool {
    matches!(
        kind,
        "parameters"
            | "parameter_list"
            | "formal_parameters"
            | "inferred_parameters"
            | "lambda_parameters"
            | "lambda_function_type_parameters"
            | "method_parameters"
            | "block_parameters"
            | "closure_parameters"
    )
}

fn is_body(kind: &str) -> bool {
    matches!(
        kind,
        "block" | "compound_statement" | "body_statement" | "declaration_list" | "statements"
    ) || ["_body", "_block", "_declaration_list"]
        .iter()
        .any(|end| kind.ends_with(end))
}

fn is_definition(kind: &str) -> bool {
    if matches!(
        kind,
        "arrow_function" | "lambda" | "method" | "singleton_method" | "class" | "module"
    ) {
        return true;
    }
    let of = [
        "function",
        "method",
        "class",
        "struct",
        "interface",
        "enum",
        "trait",
        "impl",
        "protocol",
        "constructor",
        "init",
        "generator",
        "lambda",
        "closure",
        "func",
    ];
    let forms = [
        "_definition",
        "_declaration",
        "_item",
        "_expression",
        "_literal",
    ];
    // Rust's `struct_expression` builds a value.
    !matches!(kind, "struct_expression" | "method_reference_expression")
        && of.iter().any(|of| kind.starts_with(of))
        && forms.iter().any(|form| kind.ends_with(form))
}

fn is_annotation(lang: Lang, kind: &str) -> bool {
    matches!(
        kind,
        "annotation"
            | "marker_annotation"
            | "attribute_item"
            | "inner_attribute_item"
            | "attribute_specifier"
            | "attribute_declaration"
            | "decorator"
    ) || lang == Lang::Swift && kind == "attribute"
}

fn is_modifier(kind: &str) -> bool {
    // Ruby's `x if y` is a statement.
    let statement = matches!(
        kind,
        "if_modifier" | "unless_modifier" | "while_modifier" | "until_modifier" | "rescue_modifier"
    );
    let named = ["_modifier", "modifiers"]
        .iter()
        .any(|end| kind.ends_with(end));
    named && !statement
        || matches!(
            kind,
            "modifier"
                | "storage_class_specifier"
                | "type_qualifier"
                | "mutable_specifier"
                | "value_binding_pattern"
        )
}

fn is_type(kind: &str) -> bool {
    kind.ends_with("_type")
        || kind.ends_with("type_identifier")
        || matches!(
            kind,
            "type"
                | "type_annotation"
                | "type_arguments"
                | "type_parameters"
                | "type_descriptor"
                | "type_list"
                | "type_constraints"
                | "type_predicate_annotation"
                | "sized_type_specifier"
        )
}
