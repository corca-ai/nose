use crate::baseline_comparison::BaselineComparison;
use crate::cli_args::{Cmd, QueryArgs, ScopeFilter};
use crate::divergence;
use crate::path_utils::{paths_as_refs, require_paths_exist, warn_no_files};
use crate::query_baseline_gate::{
    apply_query_baseline, compare_since, partition_ignored, write_query_baseline,
};
use crate::query_dataset::{build_query_dataset, resolve_query_semantic_packs, QueryDataset};
use crate::query_opportunities::OpportunityGroups;
use crate::query_options::{FailOn, ReportFormat};
use crate::query_output::{query_gate, render_query_output, QueryOutput};
use crate::query_semantic_packs::semantic_packs_json;
use crate::query_terms::{parse_query, Query};
use crate::query_views::render_query_base;
use crate::query_witness::enrich_graded_witnesses;
use crate::source_lines::family_anchor;
use crate::surfaces::{
    classify_surface_overrides_with_generated_paths, is_default_opportunity_family,
    is_default_report_family, SurfaceOverrides,
};
use crate::timing::time_stage;
use anyhow::Result;
use std::path::PathBuf;

/// The `base=<git-ref>` view: divergent edits (a clone changed in one copy but not its
/// siblings) detected at the ref and surfaced under query. Default CI gates only on the
/// strict tier; broader divergences remain visible as review/report-only evidence.
fn run_query_base(args: &QueryArgs, base_ref: &str, q: &Query, path_arg: &str) -> Result<()> {
    validate_base_query(q, args)?;
    // `base=` gates on a diff against a ref, not a saved baseline — `--fail-on new` (which
    // needs `--baseline`) is meaningless here.
    if matches!(args.fail_on, Some(FailOn::New)) {
        anyhow::bail!(
            "`base=` gates on a diff, not a baseline — use `--fail-on any` (fires on unsuppressed strict divergences)"
        );
    }
    let semantic_packs_json = if matches!(args.format, ReportFormat::Json) {
        semantic_packs_json(&resolve_query_semantic_packs(args)?, None, None)
    } else {
        Vec::new()
    };
    let (flagged, changed_files) =
        divergence::detect_divergences(args, base_ref)?.unwrap_or_default();
    // The default gate fires on the v2 strict tier. Decide it before printing: a reader that
    // closes the pipe must not skip it.
    let gate_fails =
        matches!(args.fail_on, Some(FailOn::Any)) && divergence::divergences_fire(&flagged);
    crate::runtime::set_gate_passed(!gate_fails);
    if args.format == ReportFormat::Sarif {
        println!(
            "{}",
            divergence::divergence_sarif(&flagged, q.top, "top=0")?
        );
    } else {
        let actions = crate::query_views::base_actions(args, base_ref)?;
        render_query_base(
            &flagged,
            changed_files,
            base_ref,
            path_arg,
            q.top,
            crate::query_views::BaseViewOptions {
                format: args.format,
                actions: &actions,
                semantic_packs: &semantic_packs_json,
            },
        );
    }
    if gate_fails {
        std::process::exit(1);
    }
    Ok(())
}

fn validate_base_query(q: &Query, args: &QueryArgs) -> Result<()> {
    let unsupported_terms = q.reinvented
        || q.all
        || q.id_full
        || q.group.is_some()
        || q.id.is_some()
        || q.at.is_some()
        || q.since.is_some()
        || q.sort.is_some()
        || !q.filters.is_empty();
    if unsupported_terms {
        anyhow::bail!(
            "`base=` is its own divergent-edit view; combine it only with `top=N`, detection flags, `--format`, or `--fail-on any`"
        );
    }
    let mut unsupported_flags = Vec::new();
    if args.min_members.is_some() {
        unsupported_flags.push("--min-members");
    }
    if args.min_value.is_some() {
        unsupported_flags.push("--min-value");
    }
    let cfg = crate::config::load_query(args.config.as_deref())?;
    if !cfg.generated_paths.is_empty() {
        unsupported_flags.push("generated-paths config");
    }
    // Shared with the ordinary query in one config file, so not an error like the flags.
    for (set, key) in [
        (cfg.min_members.is_some(), "min-members"),
        (cfg.min_value.is_some(), "min-value"),
    ] {
        if set {
            eprintln!("note: `base=` does not apply the configured `{key}`");
        }
    }
    if !args.generated_path.is_empty() {
        unsupported_flags.push("--generated-path");
    }
    if args.baseline.is_some() {
        unsupported_flags.push("--baseline");
    }
    if args.write_baseline {
        unsupported_flags.push("--write-baseline");
    }
    if !unsupported_flags.is_empty() {
        anyhow::bail!(
            "`base=` does not support {}; combine it only with `top=N`, detection flags, `--format`, or `--fail-on any`",
            unsupported_flags.join(", ")
        );
    }
    Ok(())
}

/// The `reinvented` view lists helper/site pairs, not families: nothing that selects, orders,
/// gates or reports families applies to it, and ignoring such a request would read as a pass.
fn validate_reinvented_query(q: &Query, args: &QueryArgs) -> Result<()> {
    let mut unsupported = Vec::new();
    for (used, name) in [
        (!q.filters.is_empty(), "family filters"),
        (q.group.is_some(), "`group=`"),
        (q.id.is_some(), "`id=`"),
        (q.at.is_some(), "`at=`"),
        (q.since.is_some(), "`since=`"),
        (q.sort.is_some(), "`sort=`"),
        (q.id_full, "`full`"),
        (q.all, "`all`"),
        (q.base.is_some(), "`base=`"),
        (args.fail_on.is_some(), "`--fail-on`"),
        (args.baseline.is_some(), "`--baseline`"),
        (args.format == ReportFormat::Sarif, "`--format sarif`"),
        (args.format == ReportFormat::Markdown, "`--format markdown`"),
    ] {
        if used {
            unsupported.push(name);
        }
    }
    anyhow::ensure!(
        unsupported.is_empty(),
        "`reinvented` is its own view and does not support {}; combine it only with `top=N`, detection flags, or `--format human|json`",
        unsupported.join(", ")
    );
    Ok(())
}

fn ensure_query_fail_on_is_valid(args: &QueryArgs) -> Result<()> {
    if matches!(args.fail_on, Some(FailOn::New)) && args.baseline.is_none() {
        anyhow::bail!(
            "--fail-on new requires --baseline (it gates on families new vs the baseline)"
        );
    }
    Ok(())
}

/// What the accepted state of a project had to say about an analysis.
pub(super) struct Activation {
    pub(super) baseline: Option<BaselineComparison>,
    pub(super) ignored_ids: crate::ignores::IdUse,
}

/// Leave out the families that a baseline or an ignore file accepts.
pub(super) fn activate_query_families(
    args: &QueryArgs,
    dataset: &mut QueryDataset,
) -> Result<Activation> {
    let ignore_set = dataset.settings.ignore_set.take();
    let ignored_ids = ignore_set
        .as_ref()
        .map(|set| set.id_use(&dataset.families))
        .unwrap_or_default();
    let baseline = apply_query_baseline(args, &dataset.settings, &mut dataset.families)?;
    dataset.families =
        partition_ignored(std::mem::take(&mut dataset.families), ignore_set.as_ref());
    Ok(Activation {
        baseline,
        ignored_ids,
    })
}

fn query_needs_spotclass(q: &Query) -> bool {
    q.group.as_deref() == Some("spotclass") || q.filters.iter().any(|flt| flt.field == "spotclass")
}

fn query_uses_status(q: &Query) -> bool {
    q.group.as_deref() == Some("status") || q.filters.iter().any(|flt| flt.field == "status")
}

fn query_since<'a>(
    q: &Query,
    families: &[nose_detect::RefactorFamily],
    slot: &'a mut Option<BaselineComparison>,
) -> Result<Option<&'a BaselineComparison>> {
    if query_uses_status(q) && q.since.is_none() {
        anyhow::bail!("`status` needs a snapshot — add `since=<baseline-file>` (write one with `--write-baseline`)");
    }
    *slot = match &q.since {
        Some(p) => Some(compare_since(p, families)?),
        None => None,
    };
    Ok(slot.as_ref())
}

fn sort_query_families(q: &Query, families: &mut [nose_detect::RefactorFamily]) {
    if let Some(sk) = q.sort {
        families.sort_by(|a, b| {
            sk.score(b)
                .total_cmp(&sk.score(a))
                .then(b.value.total_cmp(&a.value))
                .then_with(|| family_anchor(a).cmp(&family_anchor(b)))
        });
    }
}

pub(super) fn query_opportunities(
    families: &[nose_detect::RefactorFamily],
    overrides: &SurfaceOverrides,
) -> OpportunityGroups {
    let mut default_fams: Vec<&nose_detect::RefactorFamily> = families
        .iter()
        .filter(|f| is_default_opportunity_family(f, overrides))
        .collect();
    // Folding defines the visible population, so its order cannot depend on a
    // display sort (including a configured default or a watch-session sort).
    default_fams.sort_by(|a, b| {
        b.extractability()
            .total_cmp(&a.extractability())
            .then(b.value.total_cmp(&a.value))
            .then_with(|| family_anchor(a).cmp(&family_anchor(b)))
            .then_with(|| crate::baseline::family_id(a).cmp(&crate::baseline::family_id(b)))
    });
    OpportunityGroups::from_ranked_with_default(&default_fams, |family| {
        is_default_report_family(family, overrides)
    })
}

pub(super) fn discard_accepted_coverage(families: &mut [nose_detect::RefactorFamily]) {
    for family in families {
        family.accepted_coverage.clear();
    }
}

pub(super) fn semantic_packs_for_output(
    format: ReportFormat,
    dataset: &QueryDataset,
) -> Vec<serde_json::Value> {
    if matches!(format, ReportFormat::Json | ReportFormat::Jsonl) {
        semantic_packs_json(
            &dataset.semantic_packs,
            Some(&dataset.semantic_pack_near_report),
            Some(&dataset.semantic_pack_external_exact_report),
        )
    } else {
        Vec::new()
    }
}

fn split_query_roots_and_terms(
    roots: Vec<PathBuf>,
    positionals: Vec<String>,
) -> Result<(Vec<PathBuf>, Vec<String>, String, bool)> {
    if roots.is_empty() {
        let Some((path, terms)) = positionals.split_first() else {
            anyhow::bail!(
                "`nose query` needs a root path — use `nose query <path>` or `nose query --root <path>`"
            );
        };
        return Ok((
            vec![PathBuf::from(path)],
            terms.to_vec(),
            path.to_string(),
            false,
        ));
    }
    let path_arg = roots
        .iter()
        .map(|root| format!("-r {}", root.display()))
        .collect::<Vec<_>>()
        .join(" ");
    Ok((roots, positionals, path_arg, true))
}

fn parse_query_with_path_hint(
    terms: &[String],
    roots: &[PathBuf],
    path_arg: &str,
    roots_are_explicit: bool,
) -> Result<Query> {
    match parse_query(terms) {
        Ok(q) => Ok(q),
        Err(err) => {
            if let Some(term) = terms
                .iter()
                .find(|term| std::path::Path::new(term).exists())
            {
                if roots_are_explicit {
                    anyhow::bail!(
                        "{err}\n\
                         `{term}` looks like a path. When using `--root`/`-r`, pass every analyzed path with `--root <path>` or `-r <path>`; bare arguments are query terms."
                    );
                }
                let first = roots
                    .first()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| path_arg.to_string());
                anyhow::bail!(
                    "{err}\n\
                     `{term}` looks like another path. `nose query` accepts one positional root; pass multiple roots explicitly, for example `nose query -r {first} -r {term}`."
                );
            }
            Err(err)
        }
    }
}

pub(super) fn run_query_cmd(cmd: Cmd) -> Result<()> {
    if crate::query_evolution::try_compare(&cmd)? {
        return Ok(());
    }
    let Cmd::Query {
        analysis,
        roots,
        positionals,
        format,
        watch,
        include_inline_suppressed,
        mode,
        limits,
        exclude,
        generated_path,
        cache_dir,
        cache_max_bytes,
        ignore_file,
        semantic_pack,
        semantic_pack_lock,
        config,
        config_root,
        show_config,
        fail_on,
        baseline,
        write_baseline,
    } = cmd
    else {
        unreachable!("run_query_cmd requires Cmd::Query")
    };
    let crate::cli_args::QueryLimits {
        max_candidate_pairs,
        min_size,
        min_lines,
        min_value,
        min_members,
    } = *limits;
    let (paths, terms, path_arg, roots_are_explicit) =
        split_query_roots_and_terms(roots, positionals)?;
    require_paths_exist(&paths)?;
    let config = if config_root {
        Some(crate::config::discover_for_roots(&paths)?)
    } else {
        config
    };
    let q = parse_query_with_path_hint(&terms, &paths, &path_arg, roots_are_explicit)?;
    anyhow::ensure!(!q.member_view.active() || (!watch && matches!(format, ReportFormat::Human | ReportFormat::Json)),
        "member navigation supports human/json inspection; watch and report formats have separate selection contracts");
    // The path as the user typed it — every suggested next-command echoes it so the links
    // are runnable verbatim. Multi-root commands echo the explicit root flags.
    let args = QueryArgs {
        include_inline_suppressed,
        paths,
        min_members,
        min_value,
        sort: None,
        config,
        mode,
        cache_dir,
        cache_max_bytes,
        max_candidate_pairs,
        fail_on,
        baseline,
        ignore_file,
        semantic_pack,
        semantic_pack_lock,
        write_baseline,
        format,
        exclude,
        generated_path,
        min_size,
        min_lines,
        scope: ScopeFilter::All,
    };
    crate::query_evolution::validate_capture(&analysis, &args, &terms, watch || show_config)?;
    if let Some(path) = &analysis.save_analysis {
        return crate::query_evolution::capture(&args, path);
    }
    if show_config {
        return crate::config::print_effective(&args, &q);
    }
    ensure_query_fail_on_is_valid(&args)?;
    if q.reinvented {
        validate_reinvented_query(&q, &args)?;
    }
    crate::runtime::set_gate_passed(args.fail_on.is_none());
    if watch {
        return crate::query_watch::run(&args, &terms, &q, &path_arg);
    }
    if matches!(args.format, ReportFormat::Jsonl) {
        anyhow::bail!("--format jsonl requires --watch");
    }
    if let Some(base_ref) = &q.base {
        return run_query_base(&args, base_ref, &q, &path_arg);
    }
    run_regular_query(args, &terms, &q, &path_arg)
}

fn run_regular_query(args: QueryArgs, terms: &[String], q: &Query, path_arg: &str) -> Result<()> {
    anyhow::ensure!(
        !args.write_baseline || terms.is_empty(),
        "--write-baseline records the complete analyzed population and does not accept query terms; remove terms to accept that population, or use a structured ignore for selected findings"
    );
    let mut dataset = build_query_dataset(&args, &paths_as_refs(&args.paths), terms)?;
    if args.write_baseline {
        return write_query_baseline(&args, &dataset.settings, &dataset.families);
    }
    let activation = time_stage("query_activate", || {
        activate_query_families(&args, &mut dataset)
    })?;
    activation.ignored_ids.warn_old_ids();
    let overrides = time_stage("query_surface", || query_surface_overrides(&mut dataset));
    if query_needs_spotclass(q) {
        time_stage("query_spot", || {
            enrich_graded_witnesses(
                &mut dataset.families,
                &dataset.opts,
                args.inline_suppression(),
            )
        });
    }
    if q.id_full && !query_needs_spotclass(q) {
        let selected = if let Some(id) = &q.id {
            crate::query_terms::family_by_id(&dataset.families, id).ok()
        } else if let Some(at) = &q.at {
            crate::query_terms::family_at(&dataset.families, at, path_arg).ok()
        } else {
            None
        };
        let key = selected.map(crate::baseline::family_id);
        if let Some(family) = dataset
            .families
            .iter_mut()
            .find(|f| key.as_ref() == Some(&crate::baseline::family_id(f)))
        {
            enrich_graded_witnesses(
                std::slice::from_mut(family),
                &dataset.opts,
                args.inline_suppression(),
            );
        }
    }
    let mut since_cmp = None;
    let since = time_stage("query_since", || {
        query_since(q, &dataset.families, &mut since_cmp)
    })?;
    time_stage("query_sort", || {
        sort_query_families(q, &mut dataset.families)
    });
    let opp = time_stage("query_opp", || {
        query_opportunities(&dataset.families, &overrides)
    });
    // Accepted-edge graphs are needed only to decide the fold forest. Drop the
    // potentially large internal provenance before list selection and JSON
    // rendering; it is intentionally absent from the product schema.
    discard_accepted_coverage(&mut dataset.families);
    let semantic_packs_json = semantic_packs_for_output(args.format, &dataset);
    let output = QueryOutput {
        args: &args,
        terms,
        q,
        path_arg,
        families: &dataset.families,
        reinvented: &dataset.reinvented,
        scope: &dataset.scope,
        settings: &dataset.settings,
        semantic_packs: &semantic_packs_json,
        overrides: &overrides,
        opp: &opp,
        baseline_comparison: activation.baseline.as_ref(),
        since,
    };
    let gate = time_stage("query_gate", || query_gate(&output));
    let markdown_found = time_stage("query_render", || render_query_output(&output))?;
    if dataset.scope.files == 0 && !markdown_found {
        warn_no_files(&args.paths);
    }
    if let Some(failure) = gate? {
        eprintln!("{failure}");
        if let Some(note) = activation.ignored_ids.unused_note() {
            eprintln!("{note}");
        }
        std::process::exit(1);
    }
    Ok(())
}

pub(super) fn query_surface_overrides(dataset: &mut QueryDataset) -> SurfaceOverrides {
    classify_surface_overrides_with_generated_paths(
        &mut dataset.families,
        &dataset.settings.generated_paths,
        &dataset.settings.ambient_paths,
        &mut std::mem::take(&mut dataset.source_facts),
    )
}
