//! `base=REF --format markdown`: the human divergence report as a review document.

use super::*;

pub(super) fn render(
    flagged: &[divergence::Divergence],
    headline: &str,
    limit: usize,
    actions: &[serde_json::Value],
) {
    println!("# Divergent edits\n\n{headline}");
    for (index, d) in flagged.iter().take(limit).enumerate() {
        println!(
            "\n## {}. `{}` — {}\n\n{} · {} · {}\n",
            index + 1,
            d.family_id,
            propagation_label(d),
            witness_label(d.witness_kind),
            d.scope,
            divergence::lane_value(d.lane),
        );
        let (changed, sibling) = site_labels(d.lane);
        for site in &d.changed {
            println!("- {changed}: {}", site_ref(site));
            if let Some(witness) = &site.semantic_change {
                println!("  - semantic: {}", witness.concise_label());
            }
        }
        for site in &d.not_updated {
            println!("- {sibling}: {}", site_ref(site));
        }
        for target in &d.targets {
            println!(
                "- target `{}`: {} from {} ({} {:.3})",
                short_id(&target.target_id),
                site_ref(&target.skipped),
                site_ref(&target.changed),
                target.direct_witness.kind,
                target.direct_witness.similarity,
            );
            if let Some(label) = target.variant_evidence.concise_label() {
                println!("  - variant: {label}");
            }
        }
    }
    if flagged.len() > limit {
        println!(
            "\n{} more; pass `top=0` to list all.",
            flagged.len() - limit
        );
    }
    if !flagged.is_empty() {
        println!("\n## Next");
        for action in actions {
            println!(
                "\n{}\n\n```sh\n{}\n```",
                action["label"].as_str().unwrap(),
                action["command"].as_str().unwrap()
            );
        }
    }
}

fn site_labels(lane: divergence::DivergenceLane) -> (&'static str, &'static str) {
    match lane {
        divergence::DivergenceLane::BaseDivergence => ("changed", "not updated"),
        divergence::DivergenceLane::NewCopy => ("new/changed", "sibling"),
    }
}

fn site_ref(site: &divergence::Site) -> String {
    let name = site
        .name
        .as_deref()
        .map(|name| format!(" `{name}`"))
        .unwrap_or_default();
    format!(
        "`{}:{}-{}`{name}",
        site.file, site.start_line, site.end_line
    )
}
