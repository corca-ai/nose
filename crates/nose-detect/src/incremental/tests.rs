use super::*;
use crate::candidates::structural_candidates;
use crate::{DetectOptions, StructuralDetector, UnitFeat};
use nose_il::{Corpus, FileId, Interner, Lang};
use std::collections::{BTreeMap, BTreeSet};

fn features(source: &[(&str, &str)], opts: &DetectOptions) -> Vec<UnitFeat> {
    features_in_lang(source, Lang::Python, opts)
}

fn features_in_lang(source: &[(&str, &str)], lang: Lang, opts: &DetectOptions) -> Vec<UnitFeat> {
    let interner = Interner::new();
    let files = source
        .iter()
        .enumerate()
        .map(|(index, (path, text))| {
            nose_frontend::lower_source(
                FileId(index as u32),
                path,
                text.as_bytes(),
                lang,
                &interner,
            )
            .expect("Python fixture lowers")
        })
        .collect();
    let corpus = Corpus::new(interner, files);
    crate::corpus_features(&corpus, opts).units
}

#[test]
fn incremental_buckets_match_clean_candidate_generation() {
    let opts = DetectOptions {
        shape_candidates: true,
        ..DetectOptions::default()
    };
    let units = features(
        &[
            ("a.py", "def f(xs):\n    return sum(x * x for x in xs)\n"),
            ("b.py", "def g(xs):\n    return sum(x * x for x in xs)\n"),
            ("c.py", "def h(xs):\n    return sum(x + x for x in xs)\n"),
        ],
        &opts,
    );
    let mut stats = IncrementalDetectionStats::new();
    let prepared = prepare(&units, None, &opts, None, &mut stats);
    assert_eq!(prepared.candidates, structural_candidates(&units, &opts));
}

#[test]
fn dense_bucket_growth_matches_clean_scoring_without_losing_old_pairs() {
    let opts = DetectOptions {
        min_lines: 1,
        min_tokens: 1,
        block_units: false,
        ..Default::default()
    };
    let paths = (0..49)
        .map(|index| format!("{index}.py"))
        .collect::<Vec<_>>();
    let sources = paths
        .iter()
        .map(|path| (path.as_str(), "def f(x):\n    return x + 1\n"))
        .collect::<Vec<_>>();
    let units = features(&sources, &opts);
    assert_eq!(units.len(), 49);
    let detector = StructuralDetector::strict(opts.jaccard_weight);
    let mut stats = IncrementalDetectionStats::new();
    let first = prepare(&units[..48], None, &opts, None, &mut stats);
    let old_pairs = first.candidates.clone();
    let (scored, accepted) = score(&units[..48], &first, &detector, opts.threshold, &mut stats);
    let groups = components(&first, &accepted, opts.threshold, &mut stats);
    let state = finish_state(
        first,
        &scored,
        &groups,
        IncrementalConnected::default(),
        None,
    );
    let next = prepare(&units, None, &opts, Some(state), &mut stats);
    assert_eq!(next.candidates, structural_candidates(&units, &opts));
    assert_eq!(next.candidates.len(), 49 * 48 / 2);
    assert!(old_pairs
        .iter()
        .all(|pair| next.candidates.binary_search(pair).is_ok()));
    let (_, cached) = score(&units, &next, &detector, opts.threshold, &mut stats);
    let fresh = prepare(&units, None, &opts, None, &mut stats);
    let (_, clean) = score(&units, &fresh, &detector, opts.threshold, &mut stats);
    assert_eq!(cached, clean);
}

#[test]
fn unchanged_state_reuses_buckets_and_scores() {
    let opts = DetectOptions::default();
    let units = features(
        &[
            ("a.py", "def f(xs):\n    return sum(x * x for x in xs)\n"),
            ("b.py", "def g(xs):\n    return sum(x * x for x in xs)\n"),
        ],
        &opts,
    );
    let detector = StructuralDetector::strict(opts.jaccard_weight);
    let mut first_stats = IncrementalDetectionStats::new();
    let first = prepare(&units, None, &opts, None, &mut first_stats);
    let (scored, _) = score(&units, &first, &detector, opts.threshold, &mut first_stats);
    let components = components(&first, &[], opts.threshold, &mut first_stats);
    let state = finish_state(
        first,
        &scored,
        &components,
        IncrementalConnected::default(),
        None,
    );

    let mut second_stats = IncrementalDetectionStats::new();
    let second = prepare(&units, None, &opts, Some(state), &mut second_stats);
    let _ = score(
        &units,
        &second,
        &detector,
        opts.threshold,
        &mut second_stats,
    );
    assert!(second_stats.state_hit);
    assert_eq!(second_stats.units_reused, units.len());
    assert_eq!(second_stats.buckets_rebuilt, 0);
    assert_eq!(second_stats.scores_evaluated, 0);
    assert_eq!(second_stats.scores_reused, second.candidates.len());
}

#[test]
fn deleting_a_same_unit_branch_removes_its_cached_witness() {
    let opts = DetectOptions {
        threshold: 0.70,
        min_lines: 3,
        min_tokens: 12,
        shape_candidates: true,
        connected_witnesses: true,
        ..DetectOptions::default()
    };
    let repeated = r#"
int set_option(const char *name, const char *value) {
  if (!strcmp(name, "progress")) {
    if (!strcmp(value, "true")) options.progress = 1;
    else if (!strcmp(value, "false")) options.progress = 0;
    else return -1;
    return 0;
  }
  if (!strcmp(name, "deepen-relative")) {
    if (!strcmp(value, "true")) options.deepen_relative = 1;
    else if (!strcmp(value, "false")) options.deepen_relative = 0;
    else return -1;
    return 0;
  }
  return 1;
}
"#;
    let single = r#"
int set_option(const char *name, const char *value) {
  if (!strcmp(name, "progress")) {
    if (!strcmp(value, "true")) options.progress = 1;
    else if (!strcmp(value, "false")) options.progress = 0;
    else return -1;
    return 0;
  }
  return 1;
}
"#;

    let first_units = features_in_lang(&[("options.c", repeated)], Lang::C, &opts);
    let mut first_stats = IncrementalDetectionStats::new();
    let first = prepare(&first_units, None, &opts, None, &mut first_stats);
    let first_connected = connected(&first_units, &first, &[], &[], &opts, &mut first_stats);
    assert!(
        !first_connected.same_unit_accepted.is_empty(),
        "fixture must seed a same-unit accepted edge"
    );
    let state = finish_state(first, &[], &[], first_connected, None);

    let second_units = features_in_lang(&[("options.c", single)], Lang::C, &opts);
    let mut second_stats = IncrementalDetectionStats::new();
    let second = prepare(&second_units, None, &opts, Some(state), &mut second_stats);
    let second_connected = connected(&second_units, &second, &[], &[], &opts, &mut second_stats);
    assert!(second_connected.same_unit_accepted.is_empty());
    assert!(second_stats.connected_evaluations_evaluated > 0);
}

#[test]
fn overlapping_channels_share_one_candidate_budget() {
    let opts = DetectOptions {
        shape_candidates: true,
        min_lines: 1,
        min_tokens: 1,
        block_units: false,
        ..Default::default()
    };
    let units = features(
        &[
            ("a.py", "def f(x):\n    return (x * x + 7) // 3\n"),
            ("b.py", "def g(x):\n    return (x * x + 7) // 3\n"),
        ],
        &opts,
    );
    assert_eq!(units.len(), 2);
    assert_eq!(structural_candidates(&units, &opts), vec![(0, 1)]);
    assert!(crate::ensure_candidate_budget(&units, &opts, 1).is_ok());
    assert!(crate::ensure_candidate_budget(&units, &opts, 0).is_err());
}

#[test]
fn equal_span_candidates_are_unreportable_but_cross_file_and_nested_pairs_survive() {
    let opts = DetectOptions {
        shape_candidates: true,
        min_lines: 1,
        min_tokens: 1,
        block_units: false,
        ..Default::default()
    };
    let mut units = features(
        &[
            ("a.py", "def f(x):\n    return (x * x + 7) // 3\n"),
            ("b.py", "def g(x):\n    return (x * x + 7) // 3\n"),
            ("c.py", "def h(x):\n    return (x * x + 7) // 3\n"),
        ],
        &opts,
    );
    units[2].path = units[0].path.clone();
    assert!(crate::locations::is_nested(&units[0], &units[2]));
    assert!(
        crate::orchestration::connected_pricing::evaluate_connected_candidate(
            &units,
            &[None; 3],
            &[0, 2],
            0,
            2,
            false,
            &opts
        )
        .is_empty()
    );
    let mut stats = IncrementalDetectionStats::new();
    let first = prepare(&units, None, &opts, None, &mut stats);
    assert_eq!(first.candidates, vec![(0, 1), (1, 2)]);
    assert_eq!(first.candidates, structural_candidates(&units, &opts));
    let detector = StructuralDetector::strict(opts.jaccard_weight);
    let (scored, accepted) = score(&units, &first, &detector, opts.threshold, &mut stats);
    let groups = components(&first, &accepted, opts.threshold, &mut stats);
    let state = finish_state(
        first,
        &scored,
        &groups,
        IncrementalConnected::default(),
        None,
    );
    // A source movement makes the old twin a strict container, potentially a connected seed.
    units[2].start_line = 0;
    let second = prepare(&units, None, &opts, Some(state), &mut stats);
    assert_eq!(second.candidates, vec![(0, 1), (0, 2), (1, 2)]);
    assert_eq!(second.candidates, structural_candidates(&units, &opts));
}

/// The retired schema-8 rule: one count per pair per shared bucket, adjusted
/// only for buckets whose membership changed.
#[derive(Default)]
struct PairCounts {
    buckets: BTreeMap<BucketKey, Vec<(UnitKey, usize)>>,
    counts: BTreeMap<UnitPairKey, usize>,
}

impl PairCounts {
    fn update(&mut self, prepared: &PreparedDetection, spans: &[usize]) -> Vec<(usize, usize)> {
        let next = prepared
            .buckets
            .iter()
            .map(|bucket| {
                let members = bucket.members.iter().map(|&member| member as usize);
                let members = members.map(|index| (prepared.unit_keys[index], spans[index]));
                (bucket.key, members.collect::<Vec<_>>())
            })
            .collect::<BTreeMap<_, _>>();
        let previous = std::mem::replace(&mut self.buckets, next.clone());
        for (key, members) in &previous {
            if next.get(key) != Some(members) {
                for pair in counted_pairs(*key, members) {
                    *self.counts.get_mut(&pair).unwrap() -= 1;
                }
            }
        }
        for (key, members) in &next {
            if previous.get(key) != Some(members) {
                for pair in counted_pairs(*key, members) {
                    *self.counts.entry(pair).or_default() += 1;
                }
            }
        }
        let index = |key| prepared.unit_keys.iter().position(|unit| *unit == key);
        let mut pairs = self
            .counts
            .iter()
            .filter(|(_, &count)| count > 0)
            .map(|(pair, _)| (index(pair.left).unwrap(), index(pair.right).unwrap()))
            .map(|(left, right)| (left.min(right), left.max(right)))
            .collect::<Vec<_>>();
        pairs.sort_unstable();
        pairs
    }
}

fn counted_pairs(key: BucketKey, members: &[(UnitKey, usize)]) -> Vec<UnitPairKey> {
    if matches!(key, BucketKey::Anchor(_)) && members.len() > crate::candidates::anchor_max_df() {
        return Vec::new();
    }
    crate::lsh::bucket_pairs(members)
        .filter(|(left, right)| left.1 != right.1)
        .map(|(left, right)| UnitPairKey::new(left.0, right.0))
        .collect()
}

#[test]
fn random_edits_match_the_old_pair_counting_rule() {
    let opts = DetectOptions {
        shape_candidates: true,
        min_lines: 1,
        min_tokens: 1,
        bands: 4,
        ..Default::default()
    };
    let template = features(&[("t.py", "def f(x):\n    return x + 1\n")], &opts).remove(0);
    let template = rmp_serde::to_vec(&template).unwrap();
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let mut random = |bound: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % bound
    };
    // Small alphabets force pairs to share several buckets, equal spans, and
    // anchors that cross the frequency ceiling in both directions.
    let mut make = |id: u64| {
        let mut unit: UnitFeat = rmp_serde::from_slice(&template).unwrap();
        unit.name = Some(format!("unit{id}"));
        unit.path = format!("{}.py", random(6));
        unit.start_line = 1 + random(3) as u32;
        unit.end_line = 10;
        unit.value = vec![id];
        unit.minhash = (0..4).map(|_| random(5)).collect();
        unit.shape_minhash = (0..4).map(|_| random(5)).collect();
        unit.anchors = (0..12)
            .filter(|_| random(3) == 0)
            .map(|hash| nose_normalize::Anchor {
                hash,
                weight: 1_000,
                line_start: 0,
                line_end: 0,
                source_is_local: false,
            })
            .collect();
        (unit, random(4), random(1 << 32) as usize)
    };

    let mut units = Vec::<UnitFeat>::new();
    let mut state = None;
    let mut oracle = PairCounts::default();
    let (mut appeared, mut vanished) = (0, 0);
    let mut before = BTreeSet::new();
    for step in 0..300 {
        let (unit, action, position) = make(step);
        match action {
            _ if units.len() < 4 => units.push(unit),
            0 if units.len() < 24 => units.insert(position % (units.len() + 1), unit),
            0 | 1 => drop(units.remove(position % units.len())),
            2 => {
                let index = position % units.len();
                units[index] = unit;
            }
            _ => {
                let index = position % units.len();
                units.rotate_left(index);
            }
        }
        let mut stats = IncrementalDetectionStats::new();
        let prepared = prepare(&units, None, &opts, state.take(), &mut stats);
        assert_eq!(stats.state_hit, step > 0);
        let clean = structural_candidates(&units, &opts);
        assert_eq!(prepared.candidates, clean, "clean rule at step {step}");
        let spans = crate::candidates::source_span_groups(&units);
        let counted = oracle.update(&prepared, &spans);
        assert_eq!(prepared.candidates, counted, "counting rule at step {step}");

        let pairs = counted
            .iter()
            .map(|&(left, right)| (prepared.unit_keys[left], prepared.unit_keys[right]))
            .map(|(left, right)| UnitPairKey::new(left, right))
            .collect::<BTreeSet<_>>();
        appeared += pairs.difference(&before).count();
        vanished += before.difference(&pairs).count();
        before = pairs;
        let scored = prepared
            .candidates
            .iter()
            .map(|&(left, right)| ScoredCandidate {
                left,
                right,
                ordinary_score: None,
            })
            .collect::<Vec<_>>();
        let connected = IncrementalConnected::default();
        state = Some(finish_state(prepared, &scored, &[], connected, None));
    }
    assert!(appeared > 100 && vanished > 100);
}
