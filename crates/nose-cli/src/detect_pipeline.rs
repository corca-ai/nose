use crate::query_options::DetectionChannels;
use anyhow::{Context, Result};

/// Detection options for the resolved query channels — shared by `analysis` and `divergence`.
pub(crate) fn detection_options(
    channels: DetectionChannels,
    min_tokens: usize,
    min_lines: u32,
) -> Result<nose_detect::DetectOptions> {
    let opts = nose_detect::DetectOptions {
        scoring: nose_detect::ScoreConfig::from_environment()?,
        threshold: channels.threshold(),
        min_lines,
        min_tokens,
        contiguous_min_tokens: min_tokens,
        contiguous_min_lines: min_lines,
        structural: channels.structural(),
        contiguous: channels.syntax,
        // Near also generates VALUE candidates so behaviorally-convergent but shape-divergent
        // pairs (async `.then` ≡ await, impure loop ≡ comprehension) reach the candidate scorer —
        // they share no shape band, so shape-LSH alone would never propose them.
        value_candidates: channels.semantic || channels.near || channels.abstraction,
        value_lsh_candidates: channels.near || channels.abstraction,
        shape_candidates: channels.near || channels.abstraction,
        shape_features: channels.near || channels.abstraction,
        connected_witnesses: channels.near || channels.abstraction,
        abstraction_witnesses: channels.abstraction,
        emit_pairs: false,
        ..Default::default()
    };
    opts.validate()?;
    Ok(opts)
}

pub(crate) fn validate_exclude_globs(exclude: &[String]) -> Result<()> {
    if exclude.is_empty() {
        return Ok(());
    }
    let mut builder = ignore::overrides::OverrideBuilder::new(".");
    for glob in exclude {
        // An empty pattern negates to a bare `!`, which excludes every file.
        anyhow::ensure!(!glob.trim().is_empty(), "exclude glob must not be empty");
        builder
            .add(&format!("!{glob}"))
            .with_context(|| format!("invalid exclude glob {glob:?}"))?;
    }
    builder.build().context("building exclude glob matcher")?;
    Ok(())
}

pub(crate) fn detection_engine(
    channels: DetectionChannels,
    opts: &nose_detect::DetectOptions,
) -> Box<dyn nose_detect::Detector> {
    if !(channels.near || channels.abstraction) {
        return match channels.semantic {
            true => Box::new(nose_detect::ExactBehaviorDetector),
            false => Box::new(nose_detect::CopyPasteDetector),
        };
    }
    let near = nose_detect::StructuralDetector::candidates(opts.jaccard_weight)
        .with_scoring(opts.scoring)
        .with_threshold(opts.threshold);
    Box::new(
        match (channels.semantic, channels.near, channels.abstraction) {
            (false, ..) => near.without_exact_behavior(),
            (true, true, true) => near.with_name("semantic+near+abstraction"),
            (true, true, false) => near.with_name("semantic+near"),
            (true, false, _) => near.with_name("semantic+abstraction"),
        },
    )
}

pub(crate) fn ensure_candidate_budget(
    units: &[nose_detect::UnitFeat],
    opts: &nose_detect::DetectOptions,
    explicit_limit: Option<usize>,
) -> Result<()> {
    if let Some(limit) = candidate_limit(explicit_limit)? {
        nose_detect::ensure_candidate_budget(units, opts, limit)?;
    }
    Ok(())
}

pub(crate) fn candidate_limit(explicit_limit: Option<usize>) -> Result<Option<usize>> {
    if let Some(limit) = explicit_limit {
        anyhow::ensure!(
            limit > 0,
            "--max-candidate-pairs must be a positive integer"
        );
        return Ok(Some(limit));
    }
    let limit = match std::env::var("NOSE_MAX_CANDIDATE_PAIRS") {
        Ok(value) => value
            .parse::<usize>()
            .ok()
            .filter(|&n| n > 0)
            .context("NOSE_MAX_CANDIDATE_PAIRS must be a positive integer")?,
        Err(std::env::VarError::NotPresent) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    Ok(Some(limit))
}
