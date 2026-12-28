use super::*;
use rayon::prelude::*;

pub(super) fn family_declaration_run(
    family: &nose_detect::RefactorFamily,
    overrides: &SurfaceOverrides,
) -> bool {
    overrides
        .declaration_run_families
        .contains(&family_handle(family))
}

pub(super) fn family_declaration_only_type_contract(
    family: &nose_detect::RefactorFamily,
    overrides: &SurfaceOverrides,
) -> bool {
    overrides
        .declaration_only_type_contract_families
        .contains(&family_handle(family))
}

/// Apply the typed product form of `declaration-only-type.v1` frozen by #841.
///
/// Every member needs an un-sliced type-unit location plus positive whole-unit,
/// type-only, declaration-only proof. The location-kind check prevents a
/// pair-local connected witness from reusing its enclosing unit's origin after
/// the actionable span has been narrowed to a block.
/// The taxonomy's abstract `runtime` domain maps to the IL's `Imperative`
/// domain and explicit runtime-value/validation flags. Data/implementation
/// domains and every reusable/default/extension body signal are also defensive
/// disqualifiers. Because every condition is positive and all-member, unknown,
/// partial, mixed, default-body, extension, enum, and schema origins remain on
/// their ranked surface.
pub(super) fn declaration_only_type_contract_families(
    families: &[nose_detect::RefactorFamily],
) -> FxHashSet<FamilyHandle> {
    families
        .iter()
        .filter(|family| is_declaration_only_type_contract(family))
        .map(family_handle)
        .collect()
}

fn is_declaration_only_type_contract(family: &nose_detect::RefactorFamily) -> bool {
    use nose_il::{
        SourceGranularity, UnitBodyKind, UnitDomain, UnitEvidenceFlag, UnitKind, UnitSubkind,
    };

    !family.locations.is_empty()
        && family.locations.iter().all(|location| {
            let origin = location.origin;
            location.kind == UnitKind::Class
                && !location.is_fragment
                && origin.has_domain(UnitDomain::TypeContract)
                && origin
                    .domains
                    .iter()
                    .all(|domain| domain == UnitDomain::TypeContract)
                && matches!(
                    origin.subkind,
                    UnitSubkind::InterfaceTraitProtocol
                        | UnitSubkind::TypeAlias
                        | UnitSubkind::DefinedType
                )
                && origin.body_kind == UnitBodyKind::DeclarationOnly
                && origin.source_granularity == SourceGranularity::WholeUnit
                && origin.has_evidence(UnitEvidenceFlag::DeclarationOnly)
                && origin.has_evidence(UnitEvidenceFlag::TypeOnly)
                && !origin.evidence_flags.iter().any(|flag| {
                    matches!(
                        flag,
                        UnitEvidenceFlag::HasRuntimeBody
                            | UnitEvidenceFlag::HasReusableBody
                            | UnitEvidenceFlag::RuntimeValue
                            | UnitEvidenceFlag::RuntimeValidation
                            | UnitEvidenceFlag::HasDefaultBody
                            | UnitEvidenceFlag::ProtocolExtension
                            | UnitEvidenceFlag::ConcreteTypeExtension
                            | UnitEvidenceFlag::ConstrainedExtension
                            | UnitEvidenceFlag::InterfaceDefaultMethod
                            | UnitEvidenceFlag::InterfaceStaticMethod
                            | UnitEvidenceFlag::InterfacePrivateMethod
                    )
                })
        })
}

/// Classify the mechanically-decidable declaration runs in `families`.
///
/// A *declaration run* is a family whose every member span consists solely of
/// import/include/use/re-export declarations (plus blank lines and full-line
/// comments). The duplication is real — the syntax channel is right that the
/// lines match — but the language mandates these declarations per file, so no
/// extraction exists and no judgment is owed.
///
/// Fail-open by construction: any line not provably part of a declaration, an
/// unsupported extension, an unreadable span, or an unclosed multi-line
/// statement keeps the family on its ranked surface.
pub(super) fn declaration_run_families(
    families: &[nose_detect::RefactorFamily],
    known: &mut SourceFacts,
) -> FxHashSet<FamilyHandle> {
    // Prescreen serially, parse the unique candidate files in parallel, then
    // classify against the shared facts. Parallel parsing avoids the measured
    // large-repository cost without duplicating work for repeated locations.
    let SourceFacts {
        declarations: facts,
        lines,
        ..
    } = known;
    let mut candidates: Vec<&nose_detect::RefactorFamily> = Vec::new();
    // The files with the last line that a family needs.
    let mut wanted: std::collections::BTreeMap<String, u32> = std::collections::BTreeMap::new();
    for family in families {
        if !declaration_run_candidate(family) {
            continue;
        }
        let pass = family.locations.iter().all(|location| {
            location_lines(location, lines).is_some_and(|lines| declaration_prescreen(&lines))
        });
        if pass {
            candidates.push(family);
            for location in &family.locations {
                let last = wanted.entry(location.file.clone()).or_default();
                *last = location.end_line.max(*last);
            }
        }
    }
    wanted.retain(|file, last| facts.get(file).is_none_or(|(read, _)| *read < *last));
    let read = wanted
        .into_iter()
        .collect::<Vec<_>>()
        .into_par_iter()
        .map(|(file, last)| {
            let parsed = std::path::Path::new(&file)
                .extension()
                .and_then(|extension| extension.to_str())
                .and_then(|extension| {
                    let source = std::fs::read_to_string(&file).ok()?;
                    nose_frontend::declaration_facts_up_to(extension, &source, last)
                });
            (file, (last, parsed))
        })
        .collect::<Vec<_>>();
    facts.extend(read);
    candidates
        .iter()
        .filter(|family| {
            family
                .locations
                .iter()
                .all(|location| declaration_run_span(location, lines, facts))
        })
        .map(|family| family_handle(family))
        .collect()
}

fn declaration_run_candidate(family: &nose_detect::RefactorFamily) -> bool {
    !family.locations.is_empty()
        && family
            .witness
            .as_ref()
            .is_some_and(|witness| witness.kind() == "copy-paste-run")
        && family.locations.iter().all(|location| {
            declaration_candidate_lang(&location.lang)
                && location.kind == nose_il::UnitKind::Block
                && location.name.is_none()
                && location.end_line.saturating_sub(location.start_line) <= DECLARATION_SPAN_CAP
        })
}

fn declaration_candidate_lang(lang: &str) -> bool {
    matches!(lang, "javascript" | "typescript")
}

/// An import run longer than this is implausible; skip the read and fail open.
const DECLARATION_SPAN_CAP: u32 = 80;

fn declaration_run_span(
    location: &nose_detect::Loc,
    lines: &mut FileLineCache,
    facts: &DeclarationsByFile,
) -> bool {
    if location.end_line.saturating_sub(location.start_line) > DECLARATION_SPAN_CAP {
        return false;
    }
    let Some((_, Some(facts))) = facts.get(&location.file) else {
        return false;
    };
    location_lines(location, lines)
        .is_some_and(|lines| span_is_declarations(facts, &lines, location.start_line))
}

fn location_lines(location: &nose_detect::Loc, lines: &mut FileLineCache) -> Option<Vec<String>> {
    let (start, end) = (location.start_line, location.end_line);
    (start > 0).then(|| lines.slice(&location.file, start, end))?
}

/// Cheap starter check before the AST parse. Comment lines are transparent;
/// the first content line must begin like wiring. False negatives only fail
/// open, so they cannot misclassify an actionable family.
fn declaration_prescreen(lines: &[String]) -> bool {
    const STARTERS: &[&str] = &[
        "import",
        "from ",
        "use ",
        "pub use ",
        "pub mod ",
        "pub extern ",
        "pub(",
        "#include",
        "#pragma",
        "package ",
        "require",
        "export ",
        "extern ",
        "mod ",
    ];
    // Of the declarations, only `require` has a call. A path or a comment can have a parenthesis.
    let is_code = |line: &String| {
        line.contains('(')
            && !line.contains("require")
            && !line.contains(['"', '\'', '`', '*'])
            && !line.contains("//")
    };
    if lines.iter().any(is_code) {
        return false;
    }
    for line in lines {
        // The AST classifier strips one leading UTF-8 BOM, so the prescreen
        // must do the same.
        let text = line.trim_start_matches('\u{feff}').trim_start();
        if text.is_empty() || text.starts_with("//") || text.starts_with("/*") {
            continue;
        }
        if text.starts_with('#') && !text.starts_with("#include") && !text.starts_with("#pragma") {
            continue;
        }
        // A reported span can start inside a multi-line declaration.
        if text.starts_with('}') || text.starts_with(')') {
            return true;
        }
        if text.chars().all(|character| {
            character.is_alphanumeric() || matches!(character, '_' | '$' | ',' | ' ' | '.')
        }) {
            return true;
        }
        // CommonJS wiring needs the call, not only the declaration keyword.
        for head in ["const ", "let ", "var "] {
            if text.starts_with(head) {
                return text.contains("= require(");
            }
        }
        return STARTERS.iter().any(|starter| text.starts_with(starter));
    }
    false
}

/// Every line in the span must be blank, a comment, or part of a declaration
/// statement, and at least one declaration line must be present. A named code
/// leaf on a declaration line poisons that line, so mixed `import; work()`
/// statements fail open. The first of `lines` is the line `start`.
pub(crate) fn span_is_declarations(
    facts: &nose_frontend::DeclarationFacts,
    lines: &[String],
    start: u32,
) -> bool {
    let mut any = false;
    for (line_no, line) in (start..).zip(lines) {
        if facts.is_code_line(line_no) {
            return false;
        }
        if facts.is_declaration_line(line_no) {
            any = true;
            continue;
        }
        if facts.is_comment_line(line_no) || line.trim().is_empty() {
            continue;
        }
        return false;
    }
    any
}
