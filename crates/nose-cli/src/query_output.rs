use super::query_dashboard::render_query_dashboard;
use super::query_model::*;
use super::query_open::render_query_family;
use super::query_views::*;
use crate::baseline;
use crate::baseline_comparison::BaselineComparison;
use crate::cli_args::QueryArgs;
use crate::markdown;
use crate::query_baseline_gate::query_gate_failure;
use crate::query_dataset::QuerySettings;
use crate::query_markdown;
use crate::query_opportunities::OpportunityGroups;
use crate::query_options::{QueryScope, ReportFormat};
use crate::query_sarif::refactor_sarif;
use crate::query_terms::{family_at, Query};
use crate::surfaces::{is_default_report_family, SurfaceOverrides};
use anyhow::Result;
use rustc_hash::FxHashSet;

pub(super) struct QueryOutput<'a> {
    pub(super) args: &'a QueryArgs,
    pub(super) terms: &'a [String],
    pub(super) q: &'a Query,
    pub(super) path_arg: &'a str,
    pub(super) families: &'a [nose_detect::RefactorFamily],
    pub(super) reinvented: &'a [nose_detect::ReinventedHelper],
    pub(super) scope: &'a QueryScope,
    pub(super) settings: &'a QuerySettings,
    pub(super) semantic_packs: &'a [serde_json::Value],
    pub(super) overrides: &'a SurfaceOverrides,
    pub(super) opp: &'a OpportunityGroups,
    pub(super) baseline_comparison: Option<&'a BaselineComparison>,
    pub(super) since: Option<&'a BaselineComparison>,
}

impl QueryOutput<'_> {
    fn navigation_path(&self) -> String {
        crate::query_navigation::path(self.args, self.path_arg)
    }
}

/// The flat family set a report format (`--format markdown`/`sarif`) emits for a query: the
/// single addressed family for `at=`/`id=`, otherwise the same default-surface (or `all`/
/// `surface=`-widened, slice-folded, filtered) selection the list view shows. Report formats
/// are non-interactive, so they collapse the dashboard/group views to this set.
pub(super) fn query_selection<'a>(
    families: &'a [nose_detect::RefactorFamily],
    ov: &SurfaceOverrides,
    opp: &OpportunityGroups,
    q: &Query,
    path_arg: &str,
    since: Option<&BaselineComparison>,
) -> Result<Vec<&'a nose_detect::RefactorFamily>> {
    if let Some(at) = &q.at {
        let idv = baseline::family_id(family_at(families, at, path_arg)?);
        return Ok(families
            .iter()
            .filter(|f| baseline::family_id(f) == idv)
            .collect());
    }
    if let Some(idv) = &q.id {
        return Ok(vec![crate::query_terms::family_by_id(families, idv)?]);
    }
    let widen = q.all || q.filters.iter().any(|flt| flt.field == "surface");
    if q.filters.is_empty() {
        return Ok(families
            .iter()
            .filter(|family| widen || is_default_surface(family, ov))
            .filter(|family| {
                !(if widen {
                    opp.is_slice(family)
                } else {
                    opp.is_default_slice(family)
                })
            })
            .collect());
    }
    let candidates: Vec<(&nose_detect::RefactorFamily, String)> = families
        .iter()
        .filter(|f| {
            (widen || is_default_surface(f, ov))
                && q.filters
                    .iter()
                    .all(|flt| family_matches(f, ov, flt, since))
        })
        .map(|family| (family, baseline::family_id(family)))
        .collect();
    let candidate_ids: FxHashSet<&str> = candidates
        .iter()
        .map(|(_, family_id)| family_id.as_str())
        .collect();
    Ok(candidates
        .iter()
        .filter(|(_, family_id)| {
            opp.primary_of
                .get(family_id)
                .is_none_or(|primary| !candidate_ids.contains(primary.as_str()))
        })
        .map(|(family, _)| *family)
        .collect())
}

pub(super) fn render_query_output(ctx: &QueryOutput<'_>) -> Result<bool> {
    if let Some(id) = &ctx.q.id {
        if let Err(error) = crate::query_terms::family_by_id(ctx.families, id) {
            if matches!(ctx.args.format, ReportFormat::Json) {
                println!(
                    "{}",
                    serde_json::json!({
                        "schema_version": crate::schema_versions::QUERY_JSON_SCHEMA_VERSION,
                        "tool": "nose", "view": "family", "path": ctx.path_arg,
                        "family": null, "error": {"message": error.to_string()}
                    })
                );
            }
            return Err(error);
        }
    }
    match ctx.args.format {
        ReportFormat::Markdown | ReportFormat::Sarif => {
            render_query_report_format(ctx)?;
            Ok(false)
        }
        _ => render_query_exploration(ctx),
    }
}

fn render_query_report_format(ctx: &QueryOutput<'_>) -> Result<()> {
    let selected = query_selection(
        ctx.families,
        ctx.overrides,
        ctx.opp,
        ctx.q,
        &ctx.navigation_path(),
        ctx.since,
    )?;
    let top = query_row_limit(ctx.q.top);
    let shown: Vec<&nose_detect::RefactorFamily> = selected.iter().take(top).copied().collect();
    if matches!(ctx.args.format, ReportFormat::Sarif) {
        println!("{}", refactor_sarif(&shown, selected.len())?);
        return Ok(());
    }
    query_markdown::print_refactor_markdown(
        &selected,
        &shown,
        ctx.settings.channels,
        ctx.baseline_comparison,
        None,
        0,
        None,
    );
    // `id=<fam>` is a single-family drilldown: render the bounded source comparison
    // (and, on `full`, the representative diff) so markdown composes with
    // `id=`/`full` the way the human/JSON views do (#422). Bulk reports stay a
    // compact location list — the skeleton is paid only on drilldown.
    if ctx.q.id.is_some() {
        for f in &shown {
            if f.locations.len() >= 2 {
                crate::query_source_evidence::render(
                    &crate::query_source_evidence::collect(f, ctx.q.id_full),
                    true,
                );
            }
        }
        println!(
            "\nUnclipped collected source evidence (JSON): `{}`",
            crate::query_navigation::source_json(ctx.args, ctx.terms)
        );
    }
    Ok(())
}

fn render_query_exploration(ctx: &QueryOutput<'_>) -> Result<bool> {
    let json = matches!(ctx.args.format, ReportFormat::Json);
    let analysis = crate::query_context::describe(ctx.args, ctx.settings, ctx.scope);
    if !json {
        print_query_prelude();
        crate::query_context::render(&analysis);
    }
    if ctx.q.reinvented {
        render_query_reinvented(
            ctx.reinvented,
            &analysis,
            ctx.path_arg,
            &ctx.navigation_path(),
            ctx.q.top,
            json,
            ctx.semantic_packs,
        );
        return Ok(false);
    }
    if ctx.terms.is_empty() {
        let reinvented_prod = ctx
            .reinvented
            .iter()
            .filter(|r| !r.container_in_test && !r.helper_in_test)
            .count();
        let markdown_report = markdown::QueryMarkdownReport::detect_under(
            &ctx.args.paths,
            &ctx.settings.exclude,
            ctx.args.cache_dir.as_deref(),
            ctx.settings.cache_max_bytes,
        )?;
        let markdown_found = markdown_report.has_findings();
        render_query_dashboard(
            &analysis,
            ctx.families,
            ctx.overrides,
            ctx.opp,
            ctx.scope,
            ctx.path_arg,
            &ctx.navigation_path(),
            reinvented_prod,
            json,
            ctx.baseline_comparison,
            ctx.since,
            &markdown_report,
            ctx.semantic_packs,
        );
        return Ok(markdown_found);
    }
    if let Some(at) = &ctx.q.at {
        let idv = baseline::family_id(family_at(ctx.families, at, &ctx.navigation_path())?);
        render_query_family_view(ctx, &idv, json);
    } else if let Some(idv) = &ctx.q.id {
        render_query_family_view(ctx, idv, json);
    } else {
        render_query_list_or_group(ctx, json)?;
    }
    Ok(false)
}

fn render_query_family_view(ctx: &QueryOutput<'_>, idv: &str, json: bool) {
    render_query_family(ctx, idv, json);
}

fn render_query_list_or_group(ctx: &QueryOutput<'_>, json: bool) -> Result<()> {
    let widen = ctx.q.all || ctx.q.filters.iter().any(|flt| flt.field == "surface");
    let sel = query_selection(
        ctx.families,
        ctx.overrides,
        ctx.opp,
        ctx.q,
        &ctx.navigation_path(),
        ctx.since,
    )?;
    let analysis = crate::query_context::describe(ctx.args, ctx.settings, ctx.scope);
    match &ctx.q.group {
        Some(field) => render_query_group(QueryGroupView {
            top: ctx.q.top,
            analysis: &analysis,
            selection: &sel,
            field,
            terms: ctx.terms,
            path: ctx.path_arg,
            navigation_path: &ctx.navigation_path(),
            json,
            baseline_comparison: ctx.baseline_comparison,
            since: ctx.since,
            semantic_packs: ctx.semantic_packs,
        }),
        None => render_query_list(QueryListView {
            analysis: &analysis,
            selection: &sel,
            overrides: ctx.overrides,
            opportunities: ctx.opp,
            query: ctx.q,
            terms: ctx.terms,
            path: ctx.path_arg,
            navigation_path: &ctx.navigation_path(),
            widen,
            json,
            baseline_comparison: ctx.baseline_comparison,
            since: ctx.since,
            semantic_packs: ctx.semantic_packs,
        }),
    }
    Ok(())
}

/// Decide the requested gate. Runs before rendering so that a reader closing the pipe
/// cannot skip it.
pub(super) fn query_gate(ctx: &QueryOutput<'_>) -> Result<Option<String>> {
    if ctx.args.fail_on.is_none() {
        return Ok(None);
    }
    let reportable: Vec<_> = query_selection(
        ctx.families,
        ctx.overrides,
        ctx.opp,
        ctx.q,
        &ctx.navigation_path(),
        ctx.since,
    )?
    .into_iter()
    .filter(|f| is_default_report_family(f, ctx.overrides))
    .collect();
    let failure = query_gate_failure(
        ctx.args,
        ctx.settings.channels,
        &reportable,
        ctx.baseline_comparison,
    );
    crate::runtime::set_gate_passed(failure.is_none());
    Ok(failure)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::main_tests::query_family::fam_at;
    use crate::query_terms::{QFilter, QOp};

    #[test]
    fn sorting_does_not_change_opportunity_roots_or_selection() {
        let mut broad = fam_at(&[("src/a.rs", 1, 30), ("src/b.rs", 1, 30)]);
        broad.shared_lines = 20;
        broad.shared_weight = 20.0;
        let narrow = fam_at(&[("src/a.rs", 5, 25), ("src/b.rs", 5, 25)]);
        let overrides = SurfaceOverrides {
            generated_sources: Default::default(),
            additional_generated_surface_sources: Default::default(),
            caller_generated_surface_sources: Default::default(),
            declaration_run_families: Default::default(),
            declaration_only_type_contract_families: Default::default(),
            ranked_surfaces: Default::default(),
        };
        let mut families = vec![broad, narrow];
        let first = crate::query_commands::query_opportunities(&families, &overrides);
        families.reverse();
        let reversed = crate::query_commands::query_opportunities(&families, &overrides);
        assert!(
            !first.primary_of.is_empty(),
            "exercise overlapping families"
        );
        assert_eq!(first.primary_of, reversed.primary_of);
        for q in [
            Query::default(),
            Query {
                all: true,
                ..Query::default()
            },
        ] {
            let ids = |groups: &OpportunityGroups| {
                let mut ids: Vec<_> = query_selection(&families, &overrides, groups, &q, ".", None)
                    .unwrap()
                    .into_iter()
                    .map(baseline::family_id)
                    .collect();
                ids.sort();
                ids
            };
            assert_eq!(ids(&first), ids(&reversed));
        }
    }

    #[test]
    fn surface_filters_keep_a_partial_default_slice_when_its_primary_is_filtered_out() {
        let primary = fam_at(&[
            ("docs/generated-a.html", 100, 130),
            ("docs/generated-b.html", 50, 70),
        ]);
        let slice = fam_at(&[
            ("docs/generated-a.html", 105, 128),
            ("docs/generated-b.html", 52, 66),
            ("docs/hand-written.html", 10, 20),
        ]);
        let families = vec![primary, slice];
        let overrides = SurfaceOverrides {
            generated_sources: Default::default(),
            additional_generated_surface_sources: [
                "docs/generated-a.html".to_string(),
                "docs/generated-b.html".to_string(),
            ]
            .into_iter()
            .collect(),
            caller_generated_surface_sources: Default::default(),
            declaration_run_families: Default::default(),
            declaration_only_type_contract_families: Default::default(),
            ranked_surfaces: Default::default(),
        };
        let ranked: Vec<_> = families.iter().collect();
        let groups = OpportunityGroups::from_ranked_with_default(&ranked, |family| {
            is_default_report_family(family, &overrides)
        });
        let filters = [
            ("surface=default", QOp::Eq, "default", false),
            ("surface~default", QOp::Has, "default", false),
            ("surface!=generated", QOp::Eq, "generated", true),
        ];
        for (label, op, value, negate) in filters {
            let query = Query {
                filters: vec![QFilter {
                    field: "surface".into(),
                    op,
                    value: value.into(),
                    negate,
                }],
                ..Query::default()
            };
            let selected = query_selection(&families, &overrides, &groups, &query, ".", None)
                .expect("selection succeeds");

            assert_eq!(selected.len(), 1, "{label}");
            assert_eq!(
                baseline::family_id(selected[0]),
                baseline::family_id(&families[1]),
                "{label}"
            );
        }
        assert!(groups.is_slice(&families[1]), "the all view keeps its fold");
        assert!(
            !groups.is_default_slice(&families[1]),
            "the default view cannot fold under its generated primary"
        );
    }
}
