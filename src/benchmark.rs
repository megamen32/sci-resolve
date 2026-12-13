use crate::{
    http::Fetch,
    id::Id,
    model::{EvidenceGraph, Relation},
    resolver::{resolve, Options},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize)]
pub struct Expected {
    pub subject: String,
    pub relation: Relation,
    pub object: String,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Case {
    pub name: String,
    pub seed: String,
    #[serde(default)]
    pub expected: Vec<Expected>,
}
#[derive(Debug, Serialize)]
pub struct CaseResult {
    pub name: String,
    pub seed: Id,
    pub elapsed_ms: u128,
    pub expected_count: usize,
    pub matched_count: usize,
    pub missing: Vec<String>,
    pub graph: EvidenceGraph,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub cases: Vec<CaseResult>,
    pub expected_count: usize,
    pub matched_count: usize,
    pub known_edge_recall: Option<f64>,
    pub note: &'static str,
}
pub fn parse_cases(text: &str) -> Result<Vec<Case>, String> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(i, line)| serde_json::from_str(line).map_err(|e| format!("line {}: {e}", i + 1)))
        .collect()
}
pub fn run<F: Fetch>(http: &F, cases: &[Case], options: Options) -> Result<Report, String> {
    let results = cases
        .iter()
        .map(|case| {
            let seed =
                Id::parse(&case.seed).ok_or_else(|| format!("invalid seed: {}", case.seed))?;
            let start = std::time::Instant::now();
            let graph = resolve(http, seed.clone(), options);
            let missing = case
                .expected
                .iter()
                .map(|e| {
                    let subject = Id::parse(&e.subject)
                        .ok_or_else(|| format!("invalid expected subject: {}", e.subject))?;
                    let object = Id::parse(&e.object)
                        .ok_or_else(|| format!("invalid expected object: {}", e.object))?;
                    Ok((!graph.claims.iter().any(|c| {
                        c.subject == subject && c.object == object && c.relation == e.relation
                    }))
                    .then(|| format!("{subject} {:?} {object}", e.relation)))
                })
                .collect::<Result<Vec<_>, String>>()?
                .into_iter()
                .flatten()
                .collect::<Vec<_>>();
            Ok(CaseResult {
                name: case.name.clone(),
                seed,
                elapsed_ms: start.elapsed().as_millis(),
                expected_count: case.expected.len(),
                matched_count: case.expected.len() - missing.len(),
                missing,
                graph,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let expected_count = results.iter().map(|r| r.expected_count).sum();
    let matched_count = results.iter().map(|r| r.matched_count).sum();
    Ok(Report {
        cases: results,
        expected_count,
        matched_count,
        known_edge_recall: (expected_count > 0)
            .then(|| matched_count as f64 / expected_count as f64),
        note:
            "Open-world seeds are not a gold corpus. No precision or false-merge rate is claimed.",
    })
}
