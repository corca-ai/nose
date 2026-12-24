use crate::{cli_args::QueryArgs, path_utils::shell_word, query_options::DetectionMode};

/// Replay inspection settings without gates or write operations.
pub(crate) fn words(args: &QueryArgs) -> Vec<String> {
    let mut words = vec!["nose".into(), "query".into()];
    for path in &args.paths {
        words.extend(flag("--root", &path.to_string_lossy()));
    }
    words.extend(options(args));
    words
}

/// A flag and its value. The argument parser accepts a value that starts with `-` only when
/// `=` attaches it.
pub(crate) fn flag(name: &str, value: &str) -> Vec<String> {
    if value.starts_with('-') {
        vec![format!("{name}={value}")]
    } else {
        vec![name.into(), value.into()]
    }
}

/// [`words`] after the command and its roots.
pub(crate) fn options(args: &QueryArgs) -> Vec<String> {
    let mut words = Vec::new();
    if args.include_inline_suppressed {
        words.push("--include-inline-suppressed".into());
    }
    for mode in &args.mode {
        let name = match mode {
            DetectionMode::Syntax => "syntax".into(),
            DetectionMode::Semantic => "semantic".into(),
            DetectionMode::Near(t) => t.map_or_else(|| "near".into(), |t| format!("near:{t}")),
            DetectionMode::Abstraction(t) => {
                t.map_or_else(|| "abstraction".into(), |t| format!("abstraction:{t}"))
            }
        };
        words.extend(["--mode".into(), name]);
    }
    for (name, value) in [
        ("--min-size", args.min_size.map(|n| n.to_string())),
        (
            "--max-candidate-pairs",
            args.max_candidate_pairs.map(|n| n.to_string()),
        ),
        ("--min-lines", args.min_lines.map(|n| n.to_string())),
        ("--min-members", args.min_members.map(|n| n.to_string())),
        ("--min-value", args.min_value.map(|n| n.to_string())),
        (
            "--cache-max-bytes",
            args.cache_max_bytes.map(|n| n.to_string()),
        ),
    ] {
        if let Some(value) = value {
            words.extend(flag(name, &value));
        }
    }
    for (name, value) in [
        ("--config", &args.config),
        ("--baseline", &args.baseline),
        ("--ignore-file", &args.ignore_file),
        ("--cache-dir", &args.cache_dir),
        ("--semantic-pack-lock", &args.semantic_pack_lock),
    ] {
        if let Some(value) = value {
            words.extend(flag(name, &value.to_string_lossy()));
        }
    }
    for path in &args.semantic_pack {
        words.extend(flag("--semantic-pack", &path.to_string_lossy()));
    }
    for glob in &args.exclude {
        words.extend(flag("--exclude", glob));
    }
    for glob in &args.generated_path {
        words.extend(flag("--generated-path", glob));
    }
    words
}

/// Keep the caller's root spelling while sharing the option replay contract.
/// `root_expression` is the display form; the result is safe to paste into a shell.
pub(crate) fn path(args: &QueryArgs, root_expression: &str) -> String {
    let positional = matches!(args.paths.as_slice(), [root]
        if root.to_string_lossy() == root_expression && !root_expression.starts_with('-'));
    let root_expression = if positional {
        shell_word(root_expression)
    } else {
        args.paths
            .iter()
            .map(|root| {
                let root = root.to_string_lossy();
                let name = if root.starts_with('-') {
                    "--root"
                } else {
                    "-r"
                };
                flag(name, &root)
                    .iter()
                    .map(|word| shell_word(word))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    let options = options(args)
        .into_iter()
        .map(|word| crate::path_utils::shell_quote(&word))
        .collect::<Vec<_>>();
    if options.is_empty() {
        root_expression
    } else {
        format!("{root_expression} {}", options.join(" "))
    }
}

/// Recover collected source text without human presentation clipping.
pub(crate) fn source_json(args: &QueryArgs, terms: &[String]) -> String {
    words(args)
        .into_iter()
        .chain(terms.iter().filter(|term| term.as_str() != "full").cloned())
        .chain(["full".into(), "--format".into(), "json".into()])
        .map(|word| crate::path_utils::shell_quote(&word))
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn review_capture(args: &QueryArgs) -> String {
    capture_words(args)
        .into_iter()
        .chain(["--save-analysis".into(), "nose-analysis.json".into()])
        .map(|word| crate::path_utils::shell_quote(&word))
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn review_capture_request(args: &QueryArgs, family_id: &str) -> serde_json::Value {
    let prefix = capture_words(args)
        .into_iter()
        .chain(["--format".into(), "json".into()])
        .map(|word| crate::path_utils::shell_quote(&word))
        .collect::<Vec<_>>()
        .join(" ");
    serde_json::json!({
        "command_prefix":prefix,
        "required_arguments":{"--save-analysis":"New file path; never overwrites an existing file"},
        "family_lookup_term":format!("id={family_id}"),
        "meaning":"Save the admitted population before baseline/ignore suppressions, then append family_lookup_term to the capture's explore command. Follow the selected change's review_recording requirements; no decision is chosen or stored by inspection."
    })
}

fn capture_words(args: &QueryArgs) -> Vec<String> {
    let mut capture = args.clone();
    capture.baseline = None;
    capture.ignore_file = None;
    words(&capture)
}
