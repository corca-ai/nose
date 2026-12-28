//! How the duplicates of a baseline were found.

use crate::cli_args::QueryArgs;
use crate::query_dataset::QuerySettings;
use serde::{Deserialize, Serialize};

/// The settings that decide which families an analysis has.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct AnalysisSettings {
    roots: Vec<String>,
    modes: Vec<String>,
    exclude: Vec<String>,
    min_size: usize,
    min_lines: u32,
    min_members: usize,
    min_value: f64,
}

impl AnalysisSettings {
    pub(crate) fn of(args: &QueryArgs, settings: &QuerySettings) -> Self {
        let roots = args.paths.iter();
        Self {
            roots: roots.map(|root| root.display().to_string()).collect(),
            modes: settings.channels.mode_names(),
            exclude: settings.exclude.clone(),
            min_size: settings.min_tokens,
            min_lines: settings.min_lines,
            min_members: settings.min_members,
            min_value: settings.min_value,
        }
    }

    /// What `now` has that differs, as `name: before → now`.
    pub(crate) fn changes_to(&self, now: &Self) -> Vec<String> {
        let list = |values: &[String]| match values {
            [] => "none".to_owned(),
            values => values.join(", "),
        };
        let fields = |of: &Self| {
            [
                ("paths", list(&of.roots)),
                ("mode", list(&of.modes)),
                ("exclude", list(&of.exclude)),
                ("min-size", of.min_size.to_string()),
                ("min-lines", of.min_lines.to_string()),
                ("min-members", of.min_members.to_string()),
                ("min-value", of.min_value.to_string()),
            ]
        };
        fields(self)
            .into_iter()
            .zip(fields(now))
            .filter(|(before, now)| before != now)
            .map(|((name, before), (_, now))| format!("{name}: {before} → {now}"))
            .collect()
    }
}
