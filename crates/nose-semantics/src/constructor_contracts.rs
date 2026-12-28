//! Collection constructor and factory contracts.

use super::*;
use rustc_hash::FxHashSet;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SwiftCollectionFactoryKind {
    Array,
    Set,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SwiftCollectionFactoryContract {
    pub type_name: &'static str,
    pub kind: SwiftCollectionFactoryKind,
}

pub fn swift_collection_factory_contract(
    lang: Lang,
    type_name: &str,
) -> Option<SwiftCollectionFactoryContract> {
    if lang != Lang::Swift {
        return None;
    }
    Some(match type_name {
        "Array" => SwiftCollectionFactoryContract {
            type_name: "Array",
            kind: SwiftCollectionFactoryKind::Array,
        },
        "Set" => SwiftCollectionFactoryContract {
            type_name: "Set",
            kind: SwiftCollectionFactoryKind::Set,
        },
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SwiftMapFactoryKind {
    DictionaryUniqueKeysWithValues,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SwiftMapFactoryContract {
    pub type_name: &'static str,
    pub first_label: &'static str,
    pub kind: SwiftMapFactoryKind,
}

pub fn swift_map_factory_contract(
    lang: Lang,
    type_name: &str,
    first_label: &str,
) -> Option<SwiftMapFactoryContract> {
    if lang != Lang::Swift {
        return None;
    }
    Some(match (type_name, first_label) {
        ("Dictionary", "uniqueKeysWithValues") => SwiftMapFactoryContract {
            type_name: "Dictionary",
            first_label: "uniqueKeysWithValues",
            kind: SwiftMapFactoryKind::DictionaryUniqueKeysWithValues,
        },
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum JavaCollectionFactoryKind {
    ListOf,
    SetOf,
    ArraysAsList,
    CollectionsEmptyList,
    CollectionsEmptySet,
    CollectionsSingleton,
    CollectionsSingletonList,
    GuavaImmutableListOf,
    GuavaImmutableSetOf,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct JavaCollectionFactoryContract {
    pub module: &'static str,
    pub receiver: &'static str,
    pub method: &'static str,
    pub kind: JavaCollectionFactoryKind,
    pub single_arg_spreads_array: bool,
}

pub fn java_collection_factory_contract(
    lang: Lang,
    receiver: &str,
    method: &str,
) -> Option<JavaCollectionFactoryContract> {
    if lang != Lang::Java {
        return None;
    }
    Some(match (receiver, method) {
        ("List", "of") => JavaCollectionFactoryContract {
            module: "java.util",
            receiver: "List",
            method: "of",
            kind: JavaCollectionFactoryKind::ListOf,
            single_arg_spreads_array: false,
        },
        ("Set", "of") => JavaCollectionFactoryContract {
            module: "java.util",
            receiver: "Set",
            method: "of",
            kind: JavaCollectionFactoryKind::SetOf,
            single_arg_spreads_array: false,
        },
        ("Arrays", "asList") => JavaCollectionFactoryContract {
            module: "java.util",
            receiver: "Arrays",
            method: "asList",
            kind: JavaCollectionFactoryKind::ArraysAsList,
            single_arg_spreads_array: true,
        },
        ("Collections", "emptyList") => JavaCollectionFactoryContract {
            module: "java.util",
            receiver: "Collections",
            method: "emptyList",
            kind: JavaCollectionFactoryKind::CollectionsEmptyList,
            single_arg_spreads_array: false,
        },
        ("Collections", "emptySet") => JavaCollectionFactoryContract {
            module: "java.util",
            receiver: "Collections",
            method: "emptySet",
            kind: JavaCollectionFactoryKind::CollectionsEmptySet,
            single_arg_spreads_array: false,
        },
        ("Collections", "singleton") => JavaCollectionFactoryContract {
            module: "java.util",
            receiver: "Collections",
            method: "singleton",
            kind: JavaCollectionFactoryKind::CollectionsSingleton,
            single_arg_spreads_array: false,
        },
        ("Collections", "singletonList") => JavaCollectionFactoryContract {
            module: "java.util",
            receiver: "Collections",
            method: "singletonList",
            kind: JavaCollectionFactoryKind::CollectionsSingletonList,
            single_arg_spreads_array: false,
        },
        ("ImmutableList", "of") => JavaCollectionFactoryContract {
            module: "com.google.common.collect",
            receiver: "ImmutableList",
            method: "of",
            kind: JavaCollectionFactoryKind::GuavaImmutableListOf,
            single_arg_spreads_array: false,
        },
        ("ImmutableSet", "of") => JavaCollectionFactoryContract {
            module: "com.google.common.collect",
            receiver: "ImmutableSet",
            method: "of",
            kind: JavaCollectionFactoryKind::GuavaImmutableSetOf,
            single_arg_spreads_array: false,
        },
        _ => return None,
    })
}

pub fn java_collection_factory_contract_by_hash(
    lang: Lang,
    receiver: &str,
    method_hash: u64,
) -> Option<JavaCollectionFactoryContract> {
    [
        "of",
        "asList",
        "emptyList",
        "emptySet",
        "singleton",
        "singletonList",
    ]
    .into_iter()
    .find_map(|method| {
        (stable_symbol_hash(method) == method_hash)
            .then(|| java_collection_factory_contract(lang, receiver, method))
            .flatten()
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum JavaCollectionConstructorKind {
    EmptyList,
}

/// A Java type coordinate whose simple spelling requires an import and must not
/// be shadowed by a visible local type declaration.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct JavaTypeReference {
    module: &'static str,
    simple_type: &'static str,
    qualified_type: Option<&'static str>,
}

impl JavaTypeReference {
    /// Creates the only simple-name resolution policy supported by library API
    /// contracts.
    pub const fn imported_unshadowed(
        module: &'static str,
        simple_type: &'static str,
        qualified_type: Option<&'static str>,
    ) -> Self {
        Self {
            module,
            simple_type,
            qualified_type,
        }
    }

    pub const fn module(self) -> &'static str {
        self.module
    }

    pub const fn simple_type(self) -> &'static str {
        self.simple_type
    }

    pub const fn qualified_type(self) -> Option<&'static str> {
        self.qualified_type
    }

    pub fn matches_qualified_name(self, actual: &str) -> bool {
        self.qualified_type.is_some_and(|name| actual == name)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct JavaCollectionConstructorContract {
    pub type_ref: JavaTypeReference,
    pub kind: JavaCollectionConstructorKind,
}

pub fn java_collection_constructor_contract(
    lang: Lang,
    type_name: &str,
    arg_count: usize,
) -> Option<JavaCollectionConstructorContract> {
    if lang != Lang::Java || arg_count != 0 {
        return None;
    }
    let simple_type = match type_name {
        "ArrayList" | "java.util.ArrayList" => "ArrayList",
        "LinkedList" | "java.util.LinkedList" => "LinkedList",
        _ => return None,
    };
    Some(JavaCollectionConstructorContract {
        type_ref: JavaTypeReference::imported_unshadowed(
            "java.util",
            simple_type,
            Some(match simple_type {
                "ArrayList" => "java.util.ArrayList",
                "LinkedList" => "java.util.LinkedList",
                _ => return None,
            }),
        ),
        kind: JavaCollectionConstructorKind::EmptyList,
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum JavaMapFactoryKind {
    Of,
    OfEntries,
    CollectionsEmptyMap,
    CollectionsSingletonMap,
    GuavaImmutableMapOf,
}

#[derive(Clone, Copy)]
enum JavaMapFactoryArity {
    Any,
    Never,
    Even,
    Exact(usize),
    EvenPairsAtMost(usize),
}

impl JavaMapFactoryArity {
    fn supports(self, arg_count: usize) -> bool {
        match self {
            Self::Any => true,
            Self::Never => false,
            Self::Even => arg_count % 2 == 0,
            Self::Exact(expected) => arg_count == expected,
            Self::EvenPairsAtMost(max_pairs) => arg_count % 2 == 0 && arg_count / 2 <= max_pairs,
        }
    }
}

#[derive(Clone, Copy)]
struct JavaMapFactoryPolicy {
    stable_key: &'static str,
    pack_id: &'static str,
    positional_arity: JavaMapFactoryArity,
    result_domain_arity: JavaMapFactoryArity,
}

fn java_map_factory_policy(kind: JavaMapFactoryKind) -> JavaMapFactoryPolicy {
    use JavaMapFactoryArity::{Any, Even, EvenPairsAtMost, Exact, Never};

    match kind {
        JavaMapFactoryKind::Of => JavaMapFactoryPolicy {
            stable_key: "of",
            pack_id: JAVA_STDLIB_MAP_FACTORY_PACK_ID,
            positional_arity: Even,
            result_domain_arity: Even,
        },
        JavaMapFactoryKind::OfEntries => JavaMapFactoryPolicy {
            stable_key: "of_entries",
            pack_id: JAVA_STDLIB_MAP_FACTORY_PACK_ID,
            positional_arity: Never,
            result_domain_arity: Any,
        },
        JavaMapFactoryKind::CollectionsEmptyMap => JavaMapFactoryPolicy {
            stable_key: "collections_empty_map",
            pack_id: JAVA_STDLIB_MAP_FACTORY_PACK_ID,
            positional_arity: Exact(0),
            result_domain_arity: Exact(0),
        },
        JavaMapFactoryKind::CollectionsSingletonMap => JavaMapFactoryPolicy {
            stable_key: "collections_singleton_map",
            pack_id: JAVA_STDLIB_MAP_FACTORY_PACK_ID,
            positional_arity: Exact(2),
            result_domain_arity: Exact(2),
        },
        JavaMapFactoryKind::GuavaImmutableMapOf => JavaMapFactoryPolicy {
            stable_key: "guava_immutable_map_of",
            pack_id: JAVA_GUAVA_IMMUTABLE_COLLECTION_FACTORY_PACK_ID,
            positional_arity: EvenPairsAtMost(JAVA_GUAVA_IMMUTABLE_MAP_OF_MAX_ENTRIES),
            result_domain_arity: EvenPairsAtMost(JAVA_GUAVA_IMMUTABLE_MAP_OF_MAX_ENTRIES),
        },
    }
}

pub(crate) fn java_map_factory_kind_key(kind: JavaMapFactoryKind) -> &'static str {
    java_map_factory_policy(kind).stable_key
}

pub(crate) fn java_map_factory_pack_id(kind: JavaMapFactoryKind) -> &'static str {
    java_map_factory_policy(kind).pack_id
}

pub const JAVA_GUAVA_IMMUTABLE_MAP_OF_MAX_ENTRIES: usize = 10;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct JavaMapFactoryContract {
    pub module: &'static str,
    pub receiver: &'static str,
    pub method: &'static str,
    pub kind: JavaMapFactoryKind,
}

pub fn java_map_factory_contract(
    lang: Lang,
    receiver: &str,
    method: &str,
) -> Option<JavaMapFactoryContract> {
    if lang != Lang::Java {
        return None;
    }
    Some(match (receiver, method) {
        ("Map", "of") => JavaMapFactoryContract {
            module: "java.util",
            receiver: "Map",
            method: "of",
            kind: JavaMapFactoryKind::Of,
        },
        ("Map", "ofEntries") => JavaMapFactoryContract {
            module: "java.util",
            receiver: "Map",
            method: "ofEntries",
            kind: JavaMapFactoryKind::OfEntries,
        },
        ("Collections", "emptyMap") => JavaMapFactoryContract {
            module: "java.util",
            receiver: "Collections",
            method: "emptyMap",
            kind: JavaMapFactoryKind::CollectionsEmptyMap,
        },
        ("Collections", "singletonMap") => JavaMapFactoryContract {
            module: "java.util",
            receiver: "Collections",
            method: "singletonMap",
            kind: JavaMapFactoryKind::CollectionsSingletonMap,
        },
        ("ImmutableMap", "of") => JavaMapFactoryContract {
            module: "com.google.common.collect",
            receiver: "ImmutableMap",
            method: "of",
            kind: JavaMapFactoryKind::GuavaImmutableMapOf,
        },
        _ => return None,
    })
}

pub fn java_map_factory_contract_by_hash(
    lang: Lang,
    receiver: &str,
    method_hash: u64,
) -> Option<JavaMapFactoryContract> {
    ["of", "ofEntries", "emptyMap", "singletonMap"]
        .into_iter()
        .find_map(|method| {
            (stable_symbol_hash(method) == method_hash)
                .then(|| java_map_factory_contract(lang, receiver, method))
                .flatten()
        })
}

pub fn java_guava_immutable_map_of_arg_count_supported(arg_count: usize) -> bool {
    JavaMapFactoryArity::EvenPairsAtMost(JAVA_GUAVA_IMMUTABLE_MAP_OF_MAX_ENTRIES)
        .supports(arg_count)
}

pub fn java_map_factory_positional_arg_count_supported(
    kind: JavaMapFactoryKind,
    arg_count: usize,
) -> bool {
    java_map_factory_policy(kind)
        .positional_arity
        .supports(arg_count)
}

pub fn java_map_factory_result_domain_arg_count_supported(
    kind: JavaMapFactoryKind,
    arg_count: usize,
) -> bool {
    java_map_factory_policy(kind)
        .result_domain_arity
        .supports(arg_count)
}

pub fn java_map_factory_uses_positional_entries(kind: JavaMapFactoryKind) -> bool {
    !matches!(
        java_map_factory_policy(kind).positional_arity,
        JavaMapFactoryArity::Never
    )
}

pub fn java_collection_factory_rejects_null_literal(kind: JavaCollectionFactoryKind) -> bool {
    matches!(
        kind,
        JavaCollectionFactoryKind::GuavaImmutableListOf
            | JavaCollectionFactoryKind::GuavaImmutableSetOf
    )
}

pub fn node_is_static_null_literal(il: &Il, node: NodeId) -> bool {
    matches!(
        (il.kind(node), il.node(node).payload),
        (NodeKind::Lit, Payload::Lit(LitClass::Null))
    )
}

pub fn nodes_contain_static_null_literal(il: &Il, nodes: impl IntoIterator<Item = NodeId>) -> bool {
    nodes
        .into_iter()
        .any(|node| node_is_static_null_literal(il, node))
}

pub fn nodes_contain_duplicate_static_literal_keys(
    il: &Il,
    nodes: impl IntoIterator<Item = NodeId>,
) -> bool {
    let mut seen = FxHashSet::default();
    for node in nodes {
        // `"\x61"` may be the same key as `"a"`.
        if il.kind(node) == NodeKind::Raw {
            return true;
        }
        let Some(key) = static_literal_key(il, node) else {
            continue;
        };
        if !seen.insert(key) {
            return true;
        }
    }
    false
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum StaticLiteralKey {
    LiteralClass(LitClass),
    Int(i64),
    Bool(bool),
    Str(u64),
    Float(u64),
}

fn static_literal_key(il: &Il, node: NodeId) -> Option<StaticLiteralKey> {
    if il.kind(node) != NodeKind::Lit {
        return None;
    }
    match il.node(node).payload {
        Payload::Lit(class) => Some(StaticLiteralKey::LiteralClass(class)),
        Payload::LitInt(value) => Some(StaticLiteralKey::Int(value)),
        Payload::LitBool(value) => Some(StaticLiteralKey::Bool(value)),
        Payload::LitStr(value) => Some(StaticLiteralKey::Str(value)),
        Payload::LitFloat(value) => Some(StaticLiteralKey::Float(value)),
        _ => None,
    }
}

pub fn java_map_entry_contract(lang: Lang, receiver: &str, method: &str) -> bool {
    lang == Lang::Java && receiver == "Map" && method == "entry"
}

pub fn java_map_entry_contract_by_hash(lang: Lang, receiver: &str, method_hash: u64) -> bool {
    java_map_entry_contract(lang, receiver, "entry") && method_hash == stable_symbol_hash("entry")
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RubySetFactoryContract {
    pub receiver: &'static str,
    pub method: &'static str,
    pub required_module: &'static str,
    pub shadow_root: &'static str,
}

pub fn ruby_set_factory_contract(
    lang: Lang,
    receiver: &str,
    method: &str,
    arg_count: usize,
) -> Option<RubySetFactoryContract> {
    (lang == Lang::Ruby && receiver == "Set" && method == "new" && arg_count == 1).then_some(
        RubySetFactoryContract {
            receiver: "Set",
            method: "new",
            required_module: "set",
            shadow_root: "Set",
        },
    )
}

pub fn ruby_set_factory_contract_by_hash(
    lang: Lang,
    receiver: &str,
    method_hash: u64,
    arg_count: usize,
) -> Option<RubySetFactoryContract> {
    (method_hash == stable_symbol_hash("new"))
        .then(|| ruby_set_factory_contract(lang, receiver, "new", arg_count))
        .flatten()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ConstructorProofRequirement {
    ConstructSyntax,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ClosedConstructorContract {
    pub receiver: &'static str,
    pub required_proof: ConstructorProofRequirement,
    pub requires_unshadowed_global: bool,
    pub entry_seq_tag: Option<u64>,
}

pub fn js_like_set_constructor_contract(
    lang: Lang,
    receiver: &str,
) -> Option<ClosedConstructorContract> {
    (js_like_lang(lang) && receiver == "Set").then_some(ClosedConstructorContract {
        receiver: "Set",
        required_proof: ConstructorProofRequirement::ConstructSyntax,
        requires_unshadowed_global: true,
        entry_seq_tag: None,
    })
}

pub fn js_like_map_constructor_contract(
    lang: Lang,
    receiver: &str,
) -> Option<ClosedConstructorContract> {
    (js_like_lang(lang) && receiver == "Map").then_some(ClosedConstructorContract {
        receiver: "Map",
        required_proof: ConstructorProofRequirement::ConstructSyntax,
        requires_unshadowed_global: true,
        entry_seq_tag: Some(SEQ_VALUE_COLLECTION),
    })
}
