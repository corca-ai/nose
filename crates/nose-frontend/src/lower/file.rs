use super::global_names::record_global_names;
use super::import_bases::record_import_bases;
use super::library_api_post_lower::record_post_lower_library_api_evidence;
use super::name_scopes::record_name_scopes;
use super::named_in_text::show_locals_named_in_text;
use super::post_lower_evidence::record_post_lower_bound_order_guard_evidence;
use super::python_binding::record_python_binding;
use super::suppression::record_suppressed_units;
use super::unread::{record_unread_source, type_aliases};
use super::*;

/// Largest subtree, in nodes, that a lowering may repeat under several parents. In real
/// code the largest one is well below 100 nodes.
const MAX_REPEATED_SUBTREE: u32 = 256;

/// The shared parse → lower-root → finish pipeline every frontend's `lower` entry
/// point repeats. The frontend supplies only what is language-specific: the grammar
/// (`key` + `lang_fn`), its [`Lang`] tag, and `lower_root`, which turns the parsed
/// CST root into the file's `Module` node.
// The arguments are irreducible: the four file-context values (which mirror every
// frontend's `lower` signature) plus the three grammar/lang specifics and the root
// lowering. Bundling them into a struct used by this one function would add
// indirection without clarifying anything.
#[allow(clippy::too_many_arguments)]
pub(crate) fn lower_file(
    file: FileId,
    path: &str,
    src: &[u8],
    interner: &Interner,
    key: u16,
    lang_fn: impl FnOnce() -> tree_sitter::Language,
    lang: Lang,
    lower_root: impl FnOnce(&mut Lowering, TsNode) -> NodeId,
) -> anyhow::Result<Il> {
    lower_file_with_setup(
        file,
        path,
        src,
        interner,
        key,
        lang_fn,
        lang,
        |_| {},
        lower_root,
    )
}

/// Like [`lower_file`], but lets a frontend seed file-local proof facts after
/// parsing and before walking the root. This keeps language-specific facts in the
/// frontend while preserving the shared IL construction path.
#[allow(clippy::too_many_arguments)]
pub(crate) fn lower_file_with_setup(
    file: FileId,
    path: &str,
    src: &[u8],
    interner: &Interner,
    key: u16,
    lang_fn: impl FnOnce() -> tree_sitter::Language,
    lang: Lang,
    setup: impl FnOnce(&mut Lowering),
    lower_root: impl FnOnce(&mut Lowering, TsNode) -> NodeId,
) -> anyhow::Result<Il> {
    let tree = parse(key, lang_fn, src)?;
    let root = tree.root_node();
    // A rule or an element is compared by its declarations; its selector is left out on purpose,
    // so no pass has to look for source that the IL lacks.
    let is_declarative = matches!(lang, Lang::Css | Lang::Html);
    let mut lo = Lowering::new(file, src, lang, interner);
    setup(&mut lo);
    let module = lower_root(&mut lo, root);
    let meta = FileMeta {
        path: path.to_string(),
        lang,
    };
    let aliases = type_aliases(&lo);
    let units = std::mem::take(&mut lo.units);
    let evidence = std::mem::take(&mut lo.evidence);
    let opaque = lo.sym("repeated operand");
    lo.b.limit_repeated_subtrees(module, MAX_REPEATED_SUBTREE, opaque);
    let mut il = lo.b.finish(module, meta, units, Vec::new());
    (*il.evidence_mut()) = evidence;
    record_post_lower_bound_order_guard_evidence(&mut il, interner);
    record_post_lower_library_api_evidence(&mut il, interner);
    record_suppressed_units(&mut il, root, src);
    if !is_declarative {
        record_unread_source(&mut il, &tree, src, interner, &aliases);
        show_locals_named_in_text(&mut il, interner);
        record_global_names(&mut il, &tree, src);
        record_import_bases(&mut il, &tree, src);
        record_python_binding(&mut il, &tree, src);
        record_name_scopes(&mut il, &tree, src);
    }
    Ok(il)
}
