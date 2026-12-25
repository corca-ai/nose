//! Pipeline orchestrator: units → Stage 1 candidates → Stage 2 verify/rank → Stage 3 witness,
//! clustered into ranked near-duplicate families with orthogonal evidence fields.
//!
//! Honesty (epic #435): a family carries a relation tier + score, a span witness, and the
//! orthogonal evidence the user filters on (commonness, removable, files). It never asserts
//! "same meaning" or "worth removing".

use crate::fingerprint::{self, Fingerprint};
use crate::unit::{self, Unit, UnitKind};
use crate::verify::{CorpusModel, Row};
use crate::witness::{self, Span};
use rayon::prelude::*;
use std::time::Instant;

fn time_stage<T>(label: &str, f: impl FnOnce() -> T) -> T {
    let on = std::env::var_os("NOSE_TIME").is_some();
    let start = on.then(Instant::now);
    let out = f();
    if let Some(start) = start {
        eprintln!(
            "  [time] {label:<12} {:>7.1}ms",
            start.elapsed().as_secs_f64() * 1e3
        );
    }
    out
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Member {
    pub path: String,
    pub start_line: u32,
    pub end_line: u32,
    pub kind: UnitKind,
    pub heading: Option<String>,
}

/// A duplicated span together with the two files it was found in (the representative pair).
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct WitnessRef {
    pub a_path: String,
    pub b_path: String,
    #[serde(flatten)]
    pub span: Span,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Family {
    /// Relation tier: `exact | near-high | near-med | near-low | partial`.
    pub tier: String,
    /// Mean pairwise relation score in 0..=1.
    pub score: f64,
    pub members: Vec<Member>,
    pub files: usize,
    /// Estimated removable lines if single-sourced: (members-1) * lines of the shortest member.
    /// No larger member can share more than that with it.
    pub removable: u32,
    /// Orthogonal evidence: mean DF-fraction of the shared content (high ⇒ ubiquitous boilerplate).
    pub commonness: f64,
    /// Whether all members have the same text, code, and link targets. Only the spelling of
    /// their markup may differ.
    pub exact: bool,
    /// A large, multi-file cluster: a repeated section *skeleton* (a template), not a per-instance
    /// clone. Reported separately so a templated-doc blob does not masquerade as one clone family.
    pub template: bool,
    /// Representative duplicated span (from the highest-scoring member pair), with its files.
    pub witness: Option<WitnessRef>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct PreparedDocument {
    units: Vec<Unit>,
    fingerprints: Vec<Fingerprint>,
}

impl PreparedDocument {
    pub fn new(path: &str, source: &str) -> Self {
        let units = unit::split_units(path, source);
        let fingerprints = units.iter().map(Fingerprint::of).collect();
        Self {
            units,
            fingerprints,
        }
    }

    pub fn rebind(&mut self, path: &str) {
        for unit in &mut self.units {
            unit.path = path.to_owned();
        }
    }
}

pub struct Options {
    /// Minimum normalized prose words for a unit to participate (suppresses trivial fragments).
    pub min_words: usize,
    /// Relation acceptance threshold on the TF-IDF/containment score.
    pub threshold: f64,
    /// Edges below this score do not *merge* clusters (they avoid weak transitive chaining into
    /// mega-families); they still corroborate a family formed by stronger edges.
    pub cluster_threshold: f64,
    /// A pair must share at least this many char-gram shingles to be accepted — a match-substance
    /// floor that drops thin overlaps without requiring identical lines (so reworded near-dups,
    /// which have no identical line but share many grams, are preserved).
    pub min_shared_grams: usize,
    /// A containment-rescued (small-in-large) pair must have a contiguous span witness of at least
    /// this many lines — proof of a real shared block, not scattered-vocabulary coincidence.
    pub min_containment_witness: u32,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            min_words: 8,
            threshold: 0.5,
            cluster_threshold: 0.7,
            min_shared_grams: 24,
            min_containment_witness: 2,
        }
    }
}

/// A cluster this large and spread this wide is treated as a repeated template skeleton.
const TEMPLATE_MIN_MEMBERS: usize = 8;
const TEMPLATE_MIN_FILES: usize = 4;

struct UnionFind {
    parent: Vec<usize>,
}
impl UnionFind {
    fn new(n: usize) -> Self {
        UnionFind {
            parent: (0..n).collect(),
        }
    }
    fn find(&mut self, x: usize) -> usize {
        let mut r = x;
        while self.parent[r] != r {
            r = self.parent[r];
        }
        let mut c = x;
        while self.parent[c] != r {
            let n = self.parent[c];
            self.parent[c] = r;
            c = n;
        }
        r
    }
    fn union(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.parent[ra.max(rb)] = ra.min(rb);
        }
    }
}

/// An accepted pair.
pub(crate) struct Accepted {
    score: f64,
    /// The pair rests only on one line that the first unit, the smaller, shares with the second.
    passage: Option<(usize, usize)>,
}

/// Joins each unit whose main line is in others with those others. Only units without a
/// family take part, and none in two such families: sections that quote different passages of
/// one large section have nothing in common with each other.
fn join_passages(uf: &mut UnionFind, fps: &[Fingerprint], mut passages: Vec<(usize, usize)>) {
    let mut sizes = vec![0u32; fps.len()];
    for unit in 0..fps.len() {
        sizes[uf.find(unit)] += 1;
    }
    let mut taken: Vec<bool> = (0..fps.len()).map(|u| sizes[uf.find(u)] > 1).collect();
    passages.sort_unstable_by_key(|&(small, large)| {
        (std::cmp::Reverse(fps[small].shingles.len()), small, large)
    });
    for family in passages.chunk_by(|a, b| a.0 == b.0) {
        let small = family[0].0;
        if taken[small] {
            continue;
        }
        for &(_, large) in family {
            if !taken[large] {
                uf.union(small, large);
                taken[large] = true;
                taken[small] = true;
            }
        }
    }
}

/// Stage-2 acceptance for one candidate pair: returns the relation score if the pair clears the
/// threshold, the match-substance floor, and (for size-disparate containment matches) the
/// contiguous-witness gate — `None` otherwise. Shared by `detect` and the synthetic recall
/// benchmark so they can never drift apart.
pub(crate) fn accept_pair(
    units: &[Unit],
    fps: &[Fingerprint],
    row: &Row<'_>,
    i: usize,
    j: usize,
    opts: &Options,
) -> Option<Accepted> {
    let stats = row.stats(j);
    let cos = stats.cosine;
    let cont = stats.containment;
    // TF-IDF is the primary relation score; containment rescues small-in-large.
    let rel = if cont >= 0.8 && cont > cos { cont } else { cos };
    if rel < opts.threshold || stats.shared < opts.min_shared_grams {
        return None;
    }
    // Genuine SMALL-IN-LARGE (a real size disparity) only: a small unit's grams are "contained"
    // in a large one even by mere common-morpheme coincidence between unrelated docs. Require a
    // real CONTIGUOUS shared block (line witness) before trusting it. Same-size high-overlap pairs
    // are left to the score above, so reworded near-dups are unaffected.
    let (la, lb) = (fps[i].shingles.len(), fps[j].shingles.len());
    let small_in_large = la.min(lb) * 2 < la.max(lb) && cont >= 0.8 && cont > cos;
    if small_in_large {
        let (small, large) = if la < lb { (i, j) } else { (j, i) };
        let has_block = witness::witness(&units[i], &units[j])
            .is_some_and(|w| w.matched_lines >= opts.min_containment_witness);
        if !has_block {
            let has_line = witness::shares_main_line(&units[small], &units[large]);
            return has_line.then_some(Accepted {
                score: rel,
                passage: Some((small, large)),
            });
        }
    }
    Some(Accepted {
        score: rel,
        passage: None,
    })
}

/// Run the full pipeline over `(path, source)` documents.
pub fn detect(docs: &[(String, String)], opts: &Options) -> Vec<Family> {
    let prepared = docs
        .par_iter()
        .map(|(path, source)| PreparedDocument::new(path, source))
        .collect::<Vec<_>>();
    detect_prepared(&prepared, opts)
}

pub fn detect_prepared(docs: &[PreparedDocument], opts: &Options) -> Vec<Family> {
    let mut units = Vec::new();
    let mut fps = Vec::new();
    for doc in docs {
        for (unit, fingerprint) in doc.units.iter().zip(&doc.fingerprints) {
            if unit.prose_words() >= opts.min_words {
                units.push(unit.clone());
                fps.push(fingerprint.clone());
            }
        }
    }
    if units.len() < 2 {
        return Vec::new();
    }
    let model = time_stage("md_model", || CorpusModel::fit(&fps));

    // Stage 1 → Stage 2: score every candidate pair, accept above threshold.
    let cands = time_stage("md_candidates", || {
        let mut pairs = fingerprint::candidate_pairs(&fps);
        // Frequency caps bound fuzzy search cost; they must not suppress exact
        // content. A star preserves every copy with only n-1 additional edges.
        let mut first = rustc_hash::FxHashMap::default();
        for (index, unit) in units.iter().enumerate() {
            let representative = first.entry(unit.norm.as_str()).or_insert(index);
            if *representative != index {
                pairs.push((*representative, index));
            }
        }
        pairs.sort_unstable();
        pairs.dedup();
        pairs
    });
    let accepted: Vec<(usize, usize, Accepted)> = time_stage("md_accept", || {
        let rows = cands
            .chunk_by(|a, b| a.0 == b.0)
            .flat_map(|row| row.chunks(256))
            .collect::<Vec<_>>();
        let accepted = rows.into_par_iter().flat_map_iter(|pairs| {
            let row = model.row(pairs[0].0);
            let accept = |&(i, j): &(usize, usize)| {
                accept_pair(&units, &fps, &row, i, j, opts).map(|pair| (i, j, pair))
            };
            pairs.iter().filter_map(accept).collect::<Vec<_>>()
        });
        accepted.collect()
    });
    if accepted.is_empty() {
        return Vec::new();
    }

    // Cluster on STRONG edges only (>= cluster_threshold): weak edges in
    // [threshold, cluster_threshold) corroborate but never chain a mega-family together.
    let mut uf = UnionFind::new(units.len());
    let mut passages = Vec::new();
    for (i, j, pair) in &accepted {
        if pair.score >= opts.cluster_threshold {
            match pair.passage {
                Some(passage) => passages.push(passage),
                None => uf.union(*i, *j),
            }
        }
    }
    join_passages(&mut uf, &fps, passages);
    let mut groups: std::collections::BTreeMap<usize, Vec<usize>> =
        std::collections::BTreeMap::new();
    for idx in 0..units.len() {
        let r = uf.find(idx);
        groups.entry(r).or_default().push(idx);
    }

    let mut pairs_by_root = vec![Vec::new(); units.len()];
    for pair in &accepted {
        let root = uf.find(pair.0);
        if root == uf.find(pair.1) {
            pairs_by_root[root].push((pair.0, pair.1, pair.2.score));
        }
    }
    let mut families: Vec<Family> = groups
        .iter()
        .filter_map(|(root, members)| {
            build_family(members, &units, &fps, &model, &pairs_by_root[*root])
        })
        .collect();

    // Rank: real per-instance families before templated blobs; then confidence-weighted
    // removable (so a low-cohesion blob can't top the list on raw size alone).
    families.sort_by(|a, b| {
        let key = |f: &Family| (f.removable as f64) * f.score;
        a.template
            .cmp(&b.template)
            .then(key(b).total_cmp(&key(a)))
            .then(b.members.len().cmp(&a.members.len()))
            .then(a.members[0].path.cmp(&b.members[0].path))
    });
    families
}

/// Build one ranked family from a cluster of unit indices, or `None` if it is not a real
/// (≥2-member, ≥1-accepted-pair) family.
fn build_family(
    members: &[usize],
    units: &[Unit],
    fps: &[Fingerprint],
    model: &CorpusModel,
    inpairs: &[(usize, usize, f64)],
) -> Option<Family> {
    if members.len() < 2 {
        return None;
    }
    if inpairs.is_empty() {
        return None;
    }
    let score = inpairs.iter().map(|p| p.2).sum::<f64>() / inpairs.len() as f64;
    let commonness = inpairs
        .iter()
        .map(|&(i, j, _)| model.commonness(&fps[i], &fps[j]))
        .sum::<f64>()
        / inpairs.len() as f64;
    let exact = members
        .iter()
        .all(|&m| units[m].rendered == units[members[0]].rendered);
    let rep = inpairs.iter().max_by(|a, b| a.2.total_cmp(&b.2)).unwrap();
    let wit = witness::witness(&units[rep.0], &units[rep.1]).map(|span| WitnessRef {
        a_path: units[rep.0].path.clone(),
        b_path: units[rep.1].path.clone(),
        span,
    });

    let mut fam_members: Vec<Member> = members
        .iter()
        .map(|&m| Member {
            path: units[m].path.clone(),
            start_line: units[m].start_line,
            end_line: units[m].end_line,
            kind: units[m].kind,
            heading: units[m].heading.clone(),
        })
        .collect();
    fam_members
        .sort_by(|a, b| (a.path.as_str(), a.start_line).cmp(&(b.path.as_str(), b.start_line)));

    let files = fam_members
        .iter()
        .map(|m| m.path.as_str())
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    let shortest = fam_members
        .iter()
        .map(|m| m.end_line - m.start_line + 1)
        .min()
        .unwrap_or(0);
    let removable = (fam_members.len() as u32 - 1) * shortest;

    let mostly_containment = score < 0.5 || wit.is_none();
    let tier = if exact {
        "exact"
    } else if score >= 0.9 {
        "near-high"
    } else if score >= 0.7 {
        "near-med"
    } else if mostly_containment {
        "partial"
    } else {
        "near-low"
    };

    // A large cluster spread across many files is a repeated section skeleton (template), not a
    // per-instance clone — reported separately so it doesn't masquerade as one clone family.
    let template =
        !exact && fam_members.len() >= TEMPLATE_MIN_MEMBERS && files >= TEMPLATE_MIN_FILES;

    Some(Family {
        tier: tier.to_owned(),
        score,
        members: fam_members,
        files,
        removable,
        commonness,
        exact,
        template,
        witness: wit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_copies_survive_frequency_caps_issue_999() {
        let body = "Download the binary from the releases page and place it on your PATH. Then run the version command to confirm the installation succeeded correctly.";
        for copies in [2, 8, 9, 32] {
            let docs: Vec<_> = (0..copies).map(|i| doc(&format!("{i}.md"), body)).collect();
            let families = detect(&docs, &Options::default());
            assert_eq!(families.len(), 1, "copies={copies}");
            assert_eq!(families[0].members.len(), copies);
            assert!(families[0].exact);
        }
    }

    #[test]
    fn nospace_prose_uses_script_aware_admission_issue_1002() {
        for body in [
            "部署之前请仔细检查服务器配置文件并验证数据库连接是否正常。确认所有服务启动成功之后再开放外部网络访问。发生故障时保留日志并执行恢复步骤。",
            "デプロイ前にサーバーの設定ファイルを確認し、データベース接続を検証してください。すべてのサービスが正常に起動してから外部アクセスを許可します。障害発生時にはログを保存して復旧手順を実行してください。",
            "배포하기전에서버설정파일과데이터베이스연결상태를확인하고모든서비스가정상적으로시작하면외부접근을허용합니다",
            "ก่อนเริ่มใช้งานให้ตรวจสอบการตั้งค่าของระบบและบันทึกข้อมูลให้เรียบร้อยเพื่อให้สามารถกู้คืนได้เมื่อเกิดปัญหา",
        ] {
            let families = detect(&[doc("a.md", body), doc("b.md", body)], &Options::default());
            assert_eq!(families.len(), 1, "{body}");
        }
        assert!(detect(
            &[doc("a.md", "短文"), doc("b.md", "短文")],
            &Options::default()
        )
        .is_empty());
    }

    fn doc(p: &str, s: &str) -> (String, String) {
        (p.to_string(), s.to_string())
    }

    #[test]
    fn finds_exact_copy_family() {
        let body =
            "# Install\n\nDownload the binary from the releases page and place it on your PATH. \
                    Then run the version command to confirm the installation succeeded correctly.";
        let docs = vec![doc("a.md", body), doc("b.md", body), doc("c.md", body)];
        let fams = detect(&docs, &Options::default());
        assert_eq!(fams.len(), 1);
        let f = &fams[0];
        assert!(f.exact);
        assert_eq!(f.tier, "exact");
        assert_eq!(f.members.len(), 3);
        assert_eq!(f.files, 3);
        assert!(f.witness.is_some());
    }

    #[test]
    fn finds_near_dup_not_unrelated() {
        let a =
            "# Guide\n\nThe configuration loader reads the settings file at startup and validates \
                 every field before the server begins accepting incoming network connections.";
        let b = "# Guide\n\nThe configuration loader reads the settings file on startup and validates \
                 each field before the service starts accepting incoming network connections today.";
        let c = "# Other\n\nQuantum entanglement lets distant particles share correlated measurement \
                 outcomes instantaneously across arbitrarily large separating spatial distances now.";
        let fams = detect(
            &[doc("a.md", a), doc("b.md", b), doc("c.md", c)],
            &Options::default(),
        );
        assert_eq!(fams.len(), 1, "only a/b should form a family");
        assert_eq!(fams[0].members.len(), 2);
        assert!(!fams[0].exact);
        assert!(fams[0].score > 0.5);
    }

    #[test]
    fn deterministic_output() {
        let body = "# T\n\nA reasonably long paragraph of prose that should be detected as a clear \
                    duplicate when copied verbatim into several different documentation files here.";
        let docs = vec![doc("a.md", body), doc("b.md", body)];
        let a = detect(&docs, &Options::default());
        let b = detect(&docs, &Options::default());
        assert_eq!(
            serde_json::to_string(&a).unwrap(),
            serde_json::to_string(&b).unwrap()
        );
    }

    #[test]
    fn large_multifile_cluster_is_flagged_template() {
        // 8 near-identical (not byte-identical) sections across 8 files → a repeated skeleton.
        let docs: Vec<(String, String)> = (0..8)
            .map(|i| {
                doc(
                    &format!("f{i}.md"),
                    &format!(
                        "# Endpoint\n\nThe service validates the request payload and then writes the \
                         record to the primary datastore before returning a confirmation number {i}."
                    ),
                )
            })
            .collect();
        let fams = detect(&docs, &Options::default());
        assert_eq!(fams.len(), 1);
        assert!(
            fams[0].template,
            "8 members across 8 files should be a template"
        );
        assert!(!fams[0].exact);
    }

    #[test]
    fn thin_overlap_is_not_a_family() {
        // Two docs sharing only a short generic phrase (below the min-shared-grams floor).
        let a =
            "# A\n\nThis document explains the alpha subsystem and its asynchronous queue drains.";
        let b = "# B\n\nThis document explains the beta module and its synchronous retular cache loads.";
        let fams = detect(&[doc("a.md", a), doc("b.md", b)], &Options::default());
        assert!(
            fams.is_empty(),
            "thin shared phrase must not form a family: {fams:?}"
        );
    }

    #[test]
    fn genuine_small_in_large_still_detected() {
        // A real multi-line block pasted into a larger doc must still be found (P3 must not
        // break true small-in-large — only scattered-vocabulary containment is dropped).
        let block = "The configuration loader reads the settings file at startup.\n\
                     It validates every required field before continuing.\n\
                     Then the server begins accepting incoming network connections.";
        let small = format!("# Note\n\n{block}");
        let large = format!(
            "# Host\n\nAn unrelated introduction about entirely different matters here.\n\n\
             {block}\n\nAn unrelated conclusion about other separate topics here too."
        );
        let fams = detect(
            &[doc("small.md", &small), doc("large.md", &large)],
            &Options::default(),
        );
        assert_eq!(fams.len(), 1, "pasted block should be found: {fams:?}");
        assert!(fams[0].witness.is_some());
    }
}
