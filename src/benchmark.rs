//! Adjudicated edge evaluation. Gold labels never create resolver predictions.
use crate::{
    http::{Fetch, Response},
    id::Id,
    model::{Batch, EvidenceGraph, Relation},
    providers::{crossref, datacite, github},
    resolver::{resolve, resolve_with_lookup, Options},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    str::FromStr,
};

pub const GOLD_RELATIONS: [&str; 8] = [
    "same_project_as",
    "repository_of",
    "distribution_of",
    "version_of",
    "archived_as",
    "described_by",
    "published_version_of",
    "fork_of",
];

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Label {
    Positive,
    Negative,
    Ambiguous,
    Unknown,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub source: String,
    pub field: String,
    pub excerpt: String,
    pub excerpt_sha256: String,
    pub captured_at: String,
    pub license: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selector: Option<serde_json::Value>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub id: String,
    pub seed: String,
    pub subject: String,
    pub relation: String,
    pub object: String,
    pub label: Label,
    pub subject_level: String,
    pub object_level: String,
    pub evidence: Vec<Evidence>,
    pub review_status: String,
    pub rationale: String,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct PredictionEvidence {
    pub source: String,
    pub field: String,
    pub excerpt_sha256: String,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Prediction {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<String>,
    pub subject: String,
    pub relation: String,
    pub object: String,
    #[serde(default)]
    pub evidence: Vec<PredictionEvidence>,
    #[serde(default)]
    pub confidence: Option<f64>,
}
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Baseline {
    Federation,
    Datacite,
    Github,
    Crossref,
}
impl FromStr for Baseline {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "federation" => Ok(Self::Federation),
            "datacite" => Ok(Self::Datacite),
            "github" => Ok(Self::Github),
            "crossref" => Ok(Self::Crossref),
            _ => Err(format!("unknown baseline: {s}")),
        }
    }
}
#[derive(Clone, Debug, Default, Serialize)]
pub struct RelationMetrics {
    pub known_positive_edges: usize,
    pub recovered_positive_edges: usize,
    pub adjudicated_predictions: usize,
    pub correct_predictions: usize,
    pub contradicted_predictions: usize,
    pub unknown_predictions: usize,
    pub precision_adjudicated: Option<f64>,
    pub known_edge_recall: Option<f64>,
}
#[derive(Clone, Debug, Default, Serialize)]
pub struct Metrics {
    pub known_positive_edges: usize,
    pub recovered_positive_edges: usize,
    pub returned_edges: usize,
    pub adjudicated_predictions: usize,
    pub correct_predictions: usize,
    pub contradicted_predictions: usize,
    pub false_merges: usize,
    pub adjudicated_identity_claims: usize,
    pub unknown_identity_claims: usize,
    pub false_merge_rate_adjudicated: Option<f64>,
    pub unknown_predictions: usize,
    pub ambiguous_predictions: usize,
    pub precision_adjudicated: Option<f64>,
    pub known_edge_recall: Option<f64>,
    pub prediction_adjudication_coverage: Option<f64>,
    pub evidence_supported_predictions: usize,
    pub evidence_unsupported_predictions: usize,
    pub evidence_unreviewed_predictions: usize,
    pub evidence_precision_adjudicated: Option<f64>,
    pub evidence_adjudication_coverage: Option<f64>,
    pub unsupported_claim_rate: Option<f64>,
    pub high_confidence_threshold: f64,
    pub high_confidence_identity_claims: usize,
    pub high_confidence_adjudicated_identity_claims: usize,
    pub high_confidence_false_merges: usize,
    pub high_confidence_unknown_identity_claims: usize,
    pub high_confidence_false_merge_rate_adjudicated: Option<f64>,
    pub high_confidence_identity_adjudication_coverage: Option<f64>,
    pub per_relation: BTreeMap<String, RelationMetrics>,
}
#[derive(Debug, Serialize)]
pub struct CaseResult {
    pub id: String,
    pub seed: String,
    pub label: Label,
    pub outcome: String,
    pub recovered: bool,
    pub pair_predictions: usize,
    pub unsupported_seed: bool,
    pub errors: Vec<String>,
}
#[derive(Debug, Serialize)]
pub struct RunResult {
    pub seed: String,
    pub elapsed_ms: u128,
    pub api_calls: usize,
    pub unsupported_seed: bool,
    pub errors: Vec<String>,
    pub truncated: bool,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub schema_version: &'static str,
    pub baseline: Option<Baseline>,
    pub evaluation_scope: &'static str,
    pub known_positive_edges: usize,
    pub recovered_positive_edges: usize,
    pub false_merges: usize,
    pub abstentions: usize,
    pub unknown_predictions: usize,
    pub precision_adjudicated: Option<f64>,
    pub known_edge_recall: Option<f64>,
    pub abstention_rate: Option<f64>,
    pub unsupported_seeds: usize,
    pub errored_cases: usize,
    pub errored_runs: usize,
    pub total_api_calls: usize,
    pub incomplete: bool,
    pub total_cases: usize,
    pub unique_seeds: usize,
    pub covered_cases: usize,
    pub coverage: Option<f64>,
    pub depth: Option<usize>,
    pub mean_api_calls: Option<f64>,
    pub mean_latency_ms: Option<f64>,
    pub closed_candidate: Metrics,
    pub retrieval: Metrics,
    pub cases: Vec<CaseResult>,
    pub runs: Vec<RunResult>,
    pub predictions: Vec<Prediction>,
    pub note: &'static str,
}

type Key = (String, String, String);
pub fn excerpt_sha256(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}
fn valid_hash(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}
fn nonempty(s: &str) -> bool {
    !s.trim().is_empty()
}
fn ratio(n: usize, d: usize) -> Option<f64> {
    (d > 0).then(|| n as f64 / d as f64)
}
fn identity(r: &str) -> bool {
    matches!(r, "same_project_as" | "same_as")
}
/// Normalization preserves version/tag granularity and generic registry name case.
pub fn normalize_id(raw: &str) -> Result<String, String> {
    if let Some(id) = Id::parse(raw) {
        return Ok(id.to_string());
    }
    let raw = raw.trim();
    if raw.chars().any(char::is_whitespace) {
        return Err(format!("invalid identifier: {raw}"));
    }
    if let Some((namespace, value)) = raw.split_once(':') {
        if !matches!(
            namespace.to_ascii_lowercase().as_str(),
            "http" | "https" | "doi" | "arxiv" | "github"
        ) && !namespace.is_empty()
            && namespace
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
            && !value.is_empty()
        {
            return Ok(format!("{}:{value}", namespace.to_ascii_lowercase()));
        }
    }
    // Non-repository URLs (including release URLs) stay distinct from repository IDs.
    let url = url::Url::parse(raw).map_err(|_| format!("invalid identifier: {raw}"))?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(format!("invalid identifier: {raw}"));
    }
    Ok(url.to_string())
}
fn key(s: &str, r: &str, o: &str) -> Key {
    let (mut s, mut o) = (s.to_string(), o.to_string());
    // Legacy same_as is symmetric only for prediction de-duplication, never a gold alias.
    if identity(r) && s > o {
        std::mem::swap(&mut s, &mut o);
    }
    (s, r.to_string(), o)
}
fn pair(s: &str, o: &str) -> (String, String) {
    if s <= o {
        (s.into(), o.into())
    } else {
        (o.into(), s.into())
    }
}
fn https_source(s: &str) -> bool {
    url::Url::parse(s).is_ok_and(|u| {
        u.scheme() == "https"
            && u.host_str().is_some()
            && u.username().is_empty()
            && u.password().is_none()
    })
}
fn date_valid(s: &str) -> bool {
    let date = s.split('T').next().unwrap_or(s);
    let parts: Vec<_> = date.split('-').collect();
    if parts.len() != 3 || parts[0].len() != 4 || parts[1].len() != 2 || parts[2].len() != 2 {
        return false;
    }
    let (Ok(y), Ok(m), Ok(d)) = (
        parts[0].parse::<u32>(),
        parts[1].parse::<u32>(),
        parts[2].parse::<u32>(),
    ) else {
        return false;
    };
    let days = match m {
        2 => {
            if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) {
                29
            } else {
                28
            }
        }
        4 | 6 | 9 | 11 => 30,
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        _ => 0,
    };
    if y < 1900 || d == 0 || d > days {
        return false;
    }
    if s == date {
        return true;
    }
    let re = regex::Regex::new(
        r"^T([0-9]{2}):([0-9]{2}):([0-9]{2})(?:\.[0-9]+)?(?:Z|[+-]([0-9]{2}):([0-9]{2}))$",
    )
    .unwrap();
    let Some(c) = re.captures(&s[date.len()..]) else {
        return false;
    };
    c[1].parse::<u32>().unwrap() <= 23
        && c[2].parse::<u32>().unwrap() <= 59
        && c[3].parse::<u32>().unwrap() <= 59
        && c.get(4)
            .is_none_or(|v| v.as_str().parse::<u32>().unwrap() <= 23)
        && c.get(5)
            .is_none_or(|v| v.as_str().parse::<u32>().unwrap() <= 59)
}
fn validate_cases(cases: &[Case]) -> Result<(), String> {
    if cases.is_empty() {
        return Err("gold corpus is empty".into());
    }
    let mut ids = BTreeSet::new();
    let mut labels = BTreeMap::new();
    for c in cases {
        if !nonempty(&c.id) || !ids.insert(&c.id) {
            return Err(format!("empty or duplicate case id: {}", c.id));
        }
        if !GOLD_RELATIONS.contains(&c.relation.as_str()) {
            return Err(format!(
                "{}: unsupported gold relation {}",
                c.id, c.relation
            ));
        }
        let s = normalize_id(&c.subject)?;
        let o = normalize_id(&c.object)?;
        normalize_id(&c.seed)?;
        let k = key(&s, &c.relation, &o);
        if labels
            .insert(k, c.label)
            .is_some_and(|label| label != c.label)
        {
            return Err(format!(
                "{}: conflicting labels for normalized triple",
                c.id
            ));
        }
        if c.review_status != "agent_adjudicated"
            || !nonempty(&c.rationale)
            || !nonempty(&c.subject_level)
            || !nonempty(&c.object_level)
        {
            return Err(format!(
                "{}: require agent_adjudicated, rationale and entity levels",
                c.id
            ));
        }
        if c.evidence.is_empty() {
            return Err(format!("{}: missing evidence", c.id));
        }
        for e in &c.evidence {
            if !https_source(&e.source)
                || !nonempty(&e.field)
                || !nonempty(&e.excerpt)
                || !nonempty(&e.license)
                || !date_valid(&e.captured_at)
                || !valid_hash(&e.excerpt_sha256)
                || excerpt_sha256(&e.excerpt) != e.excerpt_sha256
            {
                return Err(format!(
                    "{}: invalid evidence metadata or excerpt_sha256",
                    c.id
                ));
            }
        }
    }
    Ok(())
}
pub fn parse_cases(text: &str) -> Result<Vec<Case>, String> {
    let cases: Vec<Case> = parse_lines(text)?;
    validate_cases(&cases)?;
    Ok(cases)
}
fn parse_lines<T: serde::de::DeserializeOwned>(text: &str) -> Result<Vec<T>, String> {
    text.lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(i, line)| serde_json::from_str(line).map_err(|e| format!("line {}: {e}", i + 1)))
        .collect()
}
pub fn parse_predictions(text: &str) -> Result<Vec<Prediction>, String> {
    let p = parse_lines(text)?;
    normalize_predictions(&p)
}
fn normalize_predictions(predictions: &[Prediction]) -> Result<Vec<Prediction>, String> {
    // Deduplicate within each seed, combining citations and keeping the highest supplied confidence.
    let mut unique: BTreeMap<(Option<String>, Key), Prediction> = BTreeMap::new();
    for p in predictions {
        if p.seed.is_none() {
            return Err("prediction seed is required for comparable retrieval; supply the query seed for every row".into());
        }
        if !nonempty(&p.relation)
            || p.confidence
                .is_some_and(|c| !c.is_finite() || !(0.0..=1.0).contains(&c))
        {
            return Err("invalid prediction relation or confidence".into());
        }
        for e in &p.evidence {
            if !https_source(&e.source) || !nonempty(&e.field) || !valid_hash(&e.excerpt_sha256) {
                return Err("invalid prediction evidence".into());
            }
        }
        let mut p = p.clone();
        p.subject = normalize_id(&p.subject)?;
        p.object = normalize_id(&p.object)?;
        p.seed = p.seed.as_deref().map(normalize_id).transpose()?;
        let k = key(&p.subject, &p.relation, &p.object);
        p.subject = k.0.clone();
        p.object = k.2.clone();
        let entry = unique
            .entry((p.seed.clone(), k))
            .or_insert_with(|| p.clone());
        entry.evidence.extend(p.evidence);
        entry.evidence.sort();
        entry.evidence.dedup();
        entry.confidence = match (entry.confidence, p.confidence) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
    }
    Ok(unique.into_values().collect())
}
fn gold(cases: &[Case]) -> BTreeMap<Key, Vec<&Case>> {
    let mut result: BTreeMap<Key, Vec<&Case>> = BTreeMap::new();
    for c in cases {
        result
            .entry(key(
                &normalize_id(&c.subject).unwrap(),
                &c.relation,
                &normalize_id(&c.object).unwrap(),
            ))
            .or_default()
            .push(c);
    }
    result
}
fn judgment(p: &Prediction, gold: &BTreeMap<Key, Vec<&Case>>) -> Label {
    if let Some(c) = gold.get(&key(&p.subject, &p.relation, &p.object)) {
        return c[0].label;
    }
    // Legacy hard identity must remain observable. Only explicit negative identity gold licenses this judgment.
    if p.relation == "same_as"
        && gold
            .get(&key(&p.subject, "same_project_as", &p.object))
            .is_some_and(|c| c[0].label == Label::Negative)
    {
        return Label::Negative;
    }
    Label::Unknown
}
fn metrics(cases: &[Case], predictions: &[Prediction]) -> Metrics {
    let gold = gold(cases);
    // Corpus metrics use the union of distinct triples, never duplicate edges from repeated seeds/citations.
    let mut union: BTreeMap<Key, Prediction> = BTreeMap::new();
    for p in predictions {
        let entry = union
            .entry(key(&p.subject, &p.relation, &p.object))
            .or_insert_with(|| p.clone());
        entry.evidence.extend(p.evidence.clone());
        entry.evidence.sort();
        entry.evidence.dedup();
        entry.confidence = match (entry.confidence, p.confidence) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
    }
    let mut m = Metrics {
        high_confidence_threshold: 0.9,
        ..Metrics::default()
    };
    let returned_queries: BTreeSet<_> = predictions
        .iter()
        .map(|p| {
            (
                p.seed.clone().unwrap(),
                key(&p.subject, &p.relation, &p.object),
            )
        })
        .collect();
    let targets: BTreeSet<_> = cases
        .iter()
        .filter(|c| c.label == Label::Positive)
        .map(|c| {
            (
                normalize_id(&c.seed).unwrap(),
                key(
                    &normalize_id(&c.subject).unwrap(),
                    &c.relation,
                    &normalize_id(&c.object).unwrap(),
                ),
            )
        })
        .collect();
    for target in targets {
        m.known_positive_edges += 1;
        let relation = target.1 .1.clone();
        let rm = m.per_relation.entry(relation).or_default();
        rm.known_positive_edges += 1;
        if returned_queries.contains(&target) {
            m.recovered_positive_edges += 1;
            rm.recovered_positive_edges += 1;
        }
    }
    for (k, p) in union {
        m.returned_edges += 1;
        let label = judgment(&p, &gold);
        let adjudicated = matches!(label, Label::Positive | Label::Negative);
        let rm = m.per_relation.entry(p.relation.clone()).or_default();
        match label {
            Label::Positive => {
                m.correct_predictions += 1;
                rm.correct_predictions += 1;
            }
            Label::Negative => {
                m.contradicted_predictions += 1;
                rm.contradicted_predictions += 1;
            }
            Label::Unknown | Label::Ambiguous => {
                m.unknown_predictions += 1;
                rm.unknown_predictions += 1;
                if label == Label::Ambiguous {
                    m.ambiguous_predictions += 1;
                }
            }
        }
        if adjudicated {
            m.adjudicated_predictions += 1;
            rm.adjudicated_predictions += 1;
        }
        if identity(&p.relation) {
            if adjudicated {
                m.adjudicated_identity_claims += 1;
            } else {
                m.unknown_identity_claims += 1;
            }
            if label == Label::Negative {
                m.false_merges += 1;
            }
            if p.confidence
                .is_some_and(|c| c >= m.high_confidence_threshold)
            {
                m.high_confidence_identity_claims += 1;
                if adjudicated {
                    m.high_confidence_adjudicated_identity_claims += 1;
                } else {
                    m.high_confidence_unknown_identity_claims += 1;
                }
                if label == Label::Negative {
                    m.high_confidence_false_merges += 1;
                }
            }
        }
        // Negative gold is counterevidence and can never support the rejected assertion.
        let supporting = label == Label::Positive
            && gold.get(&k).is_some_and(|cs| {
                cs.iter().any(|c| {
                    c.evidence.iter().any(|e| {
                        p.evidence.iter().any(|pe| {
                            pe.source == e.source
                                && pe.field == e.field
                                && pe.excerpt_sha256 == e.excerpt_sha256
                        })
                    })
                })
            });
        if supporting {
            m.evidence_supported_predictions += 1;
        } else if p.evidence.is_empty() || label == Label::Negative {
            m.evidence_unsupported_predictions += 1;
        } else {
            m.evidence_unreviewed_predictions += 1;
        }
    }
    m.precision_adjudicated = ratio(m.correct_predictions, m.adjudicated_predictions);
    m.known_edge_recall = ratio(m.recovered_positive_edges, m.known_positive_edges);
    m.prediction_adjudication_coverage = ratio(m.adjudicated_predictions, m.returned_edges);
    m.false_merge_rate_adjudicated = ratio(m.false_merges, m.adjudicated_identity_claims);
    let reviewed = m.evidence_supported_predictions + m.evidence_unsupported_predictions;
    m.evidence_precision_adjudicated = ratio(m.evidence_supported_predictions, reviewed);
    m.evidence_adjudication_coverage = ratio(reviewed, m.returned_edges);
    m.unsupported_claim_rate = ratio(m.evidence_unsupported_predictions, m.returned_edges);
    m.high_confidence_false_merge_rate_adjudicated = ratio(
        m.high_confidence_false_merges,
        m.high_confidence_adjudicated_identity_claims,
    );
    m.high_confidence_identity_adjudication_coverage = ratio(
        m.high_confidence_adjudicated_identity_claims,
        m.high_confidence_identity_claims,
    );
    for rm in m.per_relation.values_mut() {
        rm.precision_adjudicated = ratio(rm.correct_predictions, rm.adjudicated_predictions);
        rm.known_edge_recall = ratio(rm.recovered_positive_edges, rm.known_positive_edges);
    }
    m
}
pub fn evaluate_predictions(cases: &[Case], predictions: &[Prediction]) -> Result<Report, String> {
    validate_cases(cases)?;
    let predictions = normalize_predictions(predictions)?;
    let pairs: BTreeSet<_> = cases
        .iter()
        .map(|c| {
            pair(
                &normalize_id(&c.subject).unwrap(),
                &normalize_id(&c.object).unwrap(),
            )
        })
        .collect();
    let candidate: Vec<_> = predictions
        .iter()
        .filter(|p| pairs.contains(&pair(&p.subject, &p.object)))
        .cloned()
        .collect();
    let closed_candidate = metrics(cases, &candidate);
    let retrieval = metrics(cases, &predictions);
    let mut results = Vec::new();
    for c in cases {
        let seed = normalize_id(&c.seed)?;
        let subject = normalize_id(&c.subject)?;
        let object = normalize_id(&c.object)?;
        let selected: Vec<_> = predictions
            .iter()
            .filter(|p| {
                p.seed.as_ref().is_none_or(|s| s == &seed)
                    && pair(&p.subject, &p.object) == pair(&subject, &object)
            })
            .collect();
        let recovered = c.label == Label::Positive
            && selected.iter().any(|p| {
                key(&p.subject, &p.relation, &p.object) == key(&subject, &c.relation, &object)
            });
        let contradicted = c.label == Label::Negative
            && selected.iter().any(|p| {
                key(&p.subject, &p.relation, &p.object) == key(&subject, &c.relation, &object)
                    || (p.relation == "same_as" && c.relation == "same_project_as")
            });
        let outcome = if recovered {
            "recovered"
        } else if contradicted {
            "contradicted"
        } else if selected.is_empty() {
            "abstained"
        } else {
            "unadjudicated_or_other_relation"
        };
        results.push(CaseResult {
            id: c.id.clone(),
            seed,
            label: c.label,
            outcome: outcome.into(),
            recovered,
            pair_predictions: selected.len(),
            unsupported_seed: false,
            errors: vec![],
        });
    }
    let abstentions = results.iter().filter(|c| c.outcome == "abstained").count();
    let covered_cases = results.len() - abstentions;
    let unique_seeds = cases
        .iter()
        .map(|c| normalize_id(&c.seed).unwrap())
        .collect::<BTreeSet<_>>()
        .len();
    Ok(Report {
        schema_version: "sci-resolve-benchmark/0.1", baseline: None,
        evaluation_scope: "seed_scoped_recall_unique_triple_precision",
        known_positive_edges: retrieval.known_positive_edges, recovered_positive_edges: retrieval.recovered_positive_edges,
        false_merges: retrieval.false_merges, abstentions, unknown_predictions: retrieval.unknown_predictions,
        precision_adjudicated: retrieval.precision_adjudicated, known_edge_recall: retrieval.known_edge_recall,
        abstention_rate: ratio(abstentions, cases.len()), unsupported_seeds: 0, errored_cases: 0,
        errored_runs: 0, total_api_calls: 0, incomplete: false,
        total_cases: cases.len(), unique_seeds, covered_cases, coverage: ratio(covered_cases, cases.len()),
        depth: None, mean_api_calls: None, mean_latency_ms: None,
        closed_candidate, retrieval, cases: results, runs: vec![], predictions,
        note: "Agent-adjudicated corpus, not human-reviewed. Recall counts unique (seed, triple) targets; precision counts unique asserted triples across seeds. Every imported prediction requires a seed. Closed-candidate metrics filter resolver output to corpus pairs; retrieval metrics score all returned edges. Unlisted relations are unknown, not false. Confidence is supplied only by imported predictions. No claim of universal recall or general precision.",
    })
}
struct Counting<'a, F> {
    inner: &'a F,
    calls: Cell<usize>,
}
impl<F: Fetch> Fetch for Counting<'_, F> {
    fn get(&self, url: &str, accept: &str) -> Result<Response, String> {
        self.calls.set(self.calls.get() + 1);
        self.inner.get(url, accept)
    }
}
fn supported(id: &Id, baseline: Baseline, options: Options) -> bool {
    match baseline {
        Baseline::Federation => true,
        Baseline::Github => matches!(id, Id::Github(_)),
        Baseline::Crossref => matches!(id, Id::Doi(_)),
        Baseline::Datacite => {
            matches!(id, Id::Doi(_)) || (matches!(id, Id::Github(_)) && options.reverse)
        }
    }
}
fn source_lookup<F: Fetch>(http: &F, id: &Id, baseline: Baseline, options: Options) -> Batch {
    match (baseline, id) {
        (Baseline::Github, Id::Github(repo)) => github::fetch(http, id, repo),
        (Baseline::Datacite, Id::Doi(doi)) => datacite::fetch(http, id, doi),
        (Baseline::Datacite, Id::Github(_)) if options.reverse => datacite::reverse_fetch(http, id),
        (Baseline::Crossref, Id::Doi(doi)) => crossref::fetch(http, id, doi),
        _ => Batch::default(),
    }
}
fn graph_predictions(graph: &EvidenceGraph) -> Vec<Prediction> {
    graph
        .claims
        .iter()
        .map(|c| {
            let relation = match &c.relation {
                Relation::Other(value) => value.clone(),
                r => serde_json::to_value(r)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_string(),
            };
            Prediction {
                seed: Some(graph.seed.to_string()),
                subject: c.subject.to_string(),
                relation,
                object: c.object.to_string(),
                confidence: None,
                evidence: vec![PredictionEvidence {
                    source: c.evidence.endpoint.clone(),
                    field: c.evidence.field.clone(),
                    excerpt_sha256: excerpt_sha256(&c.evidence.value),
                }],
            }
        })
        .collect()
}
pub fn run<F: Fetch>(http: &F, cases: &[Case], options: Options) -> Result<Report, String> {
    run_with_baseline(http, cases, options, Baseline::Federation)
}
pub fn run_with_baseline<F: Fetch>(
    http: &F,
    cases: &[Case],
    options: Options,
    baseline: Baseline,
) -> Result<Report, String> {
    validate_cases(cases)?;
    if options.max_nodes == 0 || options.max_nodes > 100 || options.depth > 5 {
        return Err("limits: max-nodes 1..100, depth 0..5".into());
    }
    let seeds: BTreeSet<_> = cases
        .iter()
        .map(|c| normalize_id(&c.seed).unwrap())
        .collect();
    let mut runs = Vec::new();
    let mut predictions = Vec::new();
    for seed in seeds {
        let start = std::time::Instant::now();
        let counter = Counting {
            inner: http,
            calls: Cell::new(0),
        };
        let id = Id::parse(&seed);
        let unsupported_seed = id
            .as_ref()
            .is_none_or(|id| !supported(id, baseline, options));
        let mut errors = Vec::new();
        let mut truncated = false;
        if let Some(id) = id.filter(|_| !unsupported_seed) {
            let graph = if baseline == Baseline::Federation {
                resolve(&counter, id, options)
            } else {
                resolve_with_lookup(id, options, |id| {
                    source_lookup(&counter, id, baseline, options)
                })
            };
            errors = graph
                .observations
                .iter()
                .filter(|o| o.status != "ok" && o.status != "http_404")
                .map(|o| {
                    format!(
                        "{} {}: {}{}",
                        o.provider,
                        o.endpoint,
                        o.status,
                        o.detail
                            .as_ref()
                            .map(|d| format!(" ({d})"))
                            .unwrap_or_default()
                    )
                })
                .collect();
            truncated = graph.truncated;
            predictions.extend(graph_predictions(&graph));
        }
        runs.push(RunResult {
            seed,
            elapsed_ms: start.elapsed().as_millis(),
            api_calls: counter.calls.get(),
            unsupported_seed,
            errors,
            truncated,
        });
    }
    let mut report = evaluate_predictions(cases, &predictions)?;
    report.baseline = Some(baseline);
    report.depth = Some(options.depth);
    for case in &mut report.cases {
        let run = runs.iter().find(|r| r.seed == case.seed).unwrap();
        case.unsupported_seed = run.unsupported_seed;
        case.errors = run.errors.clone();
        if case.outcome == "abstained" {
            if case.unsupported_seed {
                case.outcome = "unsupported_seed".into();
            } else if !case.errors.is_empty() {
                case.outcome = "error".into();
            }
        }
    }
    report.abstentions = report
        .cases
        .iter()
        .filter(|c| c.outcome == "abstained")
        .count();
    report.unsupported_seeds = runs.iter().filter(|r| r.unsupported_seed).count();
    report.errored_cases = report.cases.iter().filter(|c| !c.errors.is_empty()).count();
    report.errored_runs = runs.iter().filter(|r| !r.errors.is_empty()).count();
    report.total_api_calls = runs.iter().map(|r| r.api_calls).sum();
    report.incomplete = report.errored_runs > 0 || runs.iter().any(|r| r.truncated);
    report.abstention_rate = ratio(report.abstentions, report.total_cases);
    report.mean_api_calls = ratio(runs.iter().map(|r| r.api_calls).sum(), runs.len());
    report.mean_latency_ms = (!runs.is_empty())
        .then(|| runs.iter().map(|r| r.elapsed_ms as f64).sum::<f64>() / runs.len() as f64);
    report.runs = runs;
    Ok(report)
}
