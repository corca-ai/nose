//! Frontends for file types that *embed* JavaScript/TypeScript in `<script>`
//! blocks: Vue single-file components, Svelte components, and HTML.
//!
//! Rather than model the template/markup grammar, we analyze the script logic —
//! which is what clone detection cares about. The trick that keeps provenance exact:
//! every byte outside a `<script>` block is blanked to a space (newlines kept), so
//! the script content stays at its *original* byte/line offsets and the whole
//! buffer is valid JS/TS (the markup becomes whitespace). Reported spans therefore
//! point at the right lines in the original `.vue`/`.svelte`/`.html` file.

mod scan;

use crate::InlineSuppression;
use nose_il::{FileId, Il, Interner, Lang, UnitContainerKind};
use scan::{extract_scripts, extract_styles};

/// Lower an embedded-script file: extract its `<script>` blocks, parse them as
/// JS/TS in place, and tag the IL with the script language. The path still preserves
/// the container file provenance for reporting.
pub(crate) fn lower(
    file: FileId,
    path: &str,
    src: &[u8],
    container: Lang,
    interner: &Interner,
) -> anyhow::Result<Il> {
    let (scripts, dialect) = extract_scripts(src, container);
    let blanked = blank_except(src, &scripts);
    // Tag the IL with the *script* language it's actually analyzed as (TS/JS), not the
    // container (`vue`/`svelte`/`html`). The file path already shows it's a component;
    // tagging by container made a `<script lang="ts">` block and a plain `.ts` file
    // look like a *cross-language* clone ("2 languages: svelte, typescript") when they
    // are both TypeScript — which mislabeled honest same-language type/code duplication
    // and sent it down the cross-language (no line-diff) path. They're still a
    // cross-*container* family (different files); the language count is just honest now.
    crate::js_ts::lower_dialect(file, path, &blanked, dialect, interner)
}

/// Lower ALL analyzable regions of an embedded-script file into separate `Il`s: the
/// `<script>` block(s) as JS/TS (as [`lower`]) and the `<style>` block(s) as CSS. Each
/// region `Il` shares the container's `FileId` and `path` (so two regions of the same
/// file are correctly treated as the SAME file by the path-keyed detector, while a clone
/// between a component's `<style>` and a standalone `.css` is cross-file). Markup-tree
/// analysis is a separate follow-up. Returns an empty vec if nothing analyzable is found.
pub(crate) fn lower_regions(
    file: FileId,
    path: &str,
    src: &[u8],
    container: Lang,
    interner: &Interner,
    policy: InlineSuppression,
) -> anyhow::Result<Vec<Il>> {
    let mut out = Vec::new();

    let (scripts, dialect) = extract_scripts(src, container);
    if !scripts.is_empty() {
        let blanked = blank_except(src, &scripts);
        out.push(crate::js_ts::lower_dialect(
            file, path, &blanked, dialect, interner,
        )?);
    }

    let styles = extract_styles(src, container);
    if !styles.is_empty() {
        let blanked = blank_except(src, &styles);
        out.push(crate::css::lower_with_container(
            file,
            path,
            &blanked,
            container_kind(container),
            interner,
        )?);
    }

    for il in &mut out {
        policy.apply(il);
    }

    // Markup tree (the whole document parsed as HTML — a `.vue`/`.svelte` `<template>`
    // parses as an element too). `<script>`/`<style>` internals are skipped by the HTML
    // frontend, so they are not double-counted with the regions above.
    let markup = if container == Lang::Html {
        crate::html::lower(file, path, src, interner)
    } else {
        crate::html::lower_with_container(file, path, src, container_kind(container), interner)
    };
    {
        let mut il = markup?;
        policy.apply(&mut il);
        if !il.units.is_empty() {
            out.push(il);
        }
    }

    Ok(out)
}

fn container_kind(container: Lang) -> UnitContainerKind {
    match container {
        Lang::Vue => UnitContainerKind::VueSfc,
        Lang::Svelte => UnitContainerKind::SvelteComponent,
        Lang::Html => UnitContainerKind::HtmlDocument,
        _ => UnitContainerKind::Unknown,
    }
}

/// Replace every byte outside `keep` with a space, preserving `\n`/`\r` so line
/// numbers stay aligned with the original file, and TRUNCATE the buffer at the
/// last kept byte. Truncation matters: trailing markup left as blanked lines made
/// the top-level (whole-script-block) unit's span bleed past `</script>` onto the
/// closing tag and following markup (coevo §CE / #280 defect 4). Markup BETWEEN
/// blocks stays blanked (offsets preserved); only the tail after the final block
/// is dropped.
fn blank_except(src: &[u8], keep: &[(usize, usize)]) -> Vec<u8> {
    let end = keep.iter().map(|&(_, e)| e).max().unwrap_or(0);
    let mut out: Vec<u8> = src[..end]
        .iter()
        .map(|&b| if b == b'\n' || b == b'\r' { b } else { b' ' })
        .collect();
    for &(s, e) in keep {
        if e <= end {
            out[s..e].copy_from_slice(&src[s..e]);
        }
    }
    out
}

#[cfg(test)]
mod style_region_tests {
    use super::*;
    use nose_il::NodeKind;

    fn css_rule_units(src: &[u8], container: Lang) -> usize {
        let i = Interner::new();
        lower_regions(
            FileId(0),
            "c",
            src,
            container,
            &i,
            InlineSuppression::Respect,
        )
        .unwrap()
        .iter()
        .filter(|il| il.meta.lang == Lang::Css)
        .flat_map(|il| {
            il.units
                .iter()
                .filter(|u| il.node(u.root).kind == NodeKind::CssRule)
                .map(move |_| ())
        })
        .count()
    }

    #[test]
    fn html_style_block_lowers_to_a_css_rule_unit() {
        let html = b"<!doctype html><html><head>\n<style>\n.panel { display: flex; gap: 8px; padding: 12px; }\n</style>\n</head></html>";
        assert_eq!(
            css_rule_units(html, Lang::Html),
            1,
            "one CSS rule from <style>"
        );
    }

    #[test]
    fn vue_extracts_both_script_and_style_regions() {
        let i = Interner::new();
        let vue = b"<template><div/></template>\n<script>export function f(n){return n+1;}</script>\n<style>.a { color: red; padding: 4px; }</style>";
        let ils = lower_regions(
            FileId(0),
            "C.vue",
            vue,
            Lang::Vue,
            &i,
            InlineSuppression::Respect,
        )
        .unwrap();
        assert!(ils.iter().any(|il| il.meta.lang == Lang::Css), "css region");
        assert!(
            ils.iter()
                .any(|il| matches!(il.meta.lang, Lang::JavaScript | Lang::TypeScript)),
            "script region",
        );
    }

    #[test]
    fn scss_style_blocks_are_skipped() {
        let html = b"<style lang=\"scss\">\n.a { .nested { color: red; } }\n</style>";
        assert_eq!(
            css_rule_units(html, Lang::Html),
            0,
            "preprocessor <style> skipped"
        );
    }
}
