use sci_resolve::{
    benchmark::{self, Baseline, Case, Label, Prediction, PredictionEvidence},
    http::{Fetch, Response},
    resolver::Options,
};
use std::cell::Cell;

fn case(id: &str, subject: &str, relation: &str, object: &str, label: &str) -> Case {
    let excerpt = "explicit source relation";
    let value = serde_json::json!({
        "id": id, "seed": subject, "subject": subject, "relation": relation,
        "object": object, "label": label, "subject_level": "software_release",
        "object_level": "software_project", "review_status": "agent_adjudicated",
        "rationale": "Synthetic test judgment, not corpus evidence.",
        "evidence": [{"source": "https://example.org/metadata", "field": "relation",
            "excerpt": excerpt, "excerpt_sha256": benchmark::excerpt_sha256(excerpt),
            "captured_at": "2026-12-14T06:51:17.528459+00:00", "license": "CC0-1.0"}]
    });
    benchmark::parse_cases(&value.to_string())
        .unwrap()
        .remove(0)
}
fn prediction(c: &Case) -> Prediction {
    Prediction {
        seed: Some(c.seed.clone()),
        subject: c.subject.clone(),
        relation: c.relation.clone(),
        object: c.object.clone(),
        confidence: None,
        evidence: c
            .evidence
            .iter()
            .map(|e| PredictionEvidence {
                source: e.source.clone(),
                field: e.field.clone(),
                excerpt_sha256: e.excerpt_sha256.clone(),
            })
            .collect(),
    }
}
fn options() -> Options {
    Options {
        depth: 0,
        max_nodes: 12,
        reverse: false,
    }
}

#[test]
fn exact_positive_and_evidence_are_deduplicated() {
    let c = case(
        "p",
        "doi:10.1234/v1",
        "version_of",
        "doi:10.1234/concept",
        "positive",
    );
    let p = prediction(&c);
    let r = benchmark::evaluate_predictions(&[c], &[p.clone(), p]).unwrap();
    assert_eq!(r.recovered_positive_edges, 1);
    assert_eq!(r.retrieval.returned_edges, 1);
    assert_eq!(r.known_edge_recall, Some(1.0));
    assert_eq!(r.precision_adjudicated, Some(1.0));
    assert_eq!(r.retrieval.evidence_supported_predictions, 1);
    assert_eq!(r.retrieval.evidence_precision_adjudicated, Some(1.0));
    assert_eq!(r.retrieval.false_merge_rate_adjudicated, None);
    assert_eq!(
        r.retrieval.high_confidence_false_merge_rate_adjudicated,
        None
    );
}

#[test]
fn empty_predictions_are_abstention_not_perfect_precision() {
    let c = case(
        "p",
        "doi:10.1234/v1",
        "version_of",
        "doi:10.1234/concept",
        "positive",
    );
    let r = benchmark::evaluate_predictions(&[c], &[]).unwrap();
    assert_eq!(r.abstentions, 1);
    assert_eq!(r.known_edge_recall, Some(0.0));
    assert_eq!(r.precision_adjudicated, None);
    assert_eq!(r.retrieval.false_merge_rate_adjudicated, None);
    assert_eq!(r.retrieval.evidence_precision_adjudicated, None);
}

#[test]
fn unlisted_and_unknown_relations_are_not_false() {
    let c = case(
        "p",
        "github:a/b",
        "described_by",
        "doi:10.1234/paper",
        "positive",
    );
    let mut p = prediction(&c);
    p.relation = "preferred_citation".into();
    let r = benchmark::evaluate_predictions(&[c.clone()], &[p]).unwrap();
    assert_eq!(r.unknown_predictions, 1);
    assert_eq!(r.retrieval.contradicted_predictions, 0);
    assert_eq!(r.recovered_positive_edges, 0);
    assert_eq!(r.precision_adjudicated, None);
    assert_eq!(r.retrieval.evidence_unreviewed_predictions, 1);
    let mut unknown = c;
    unknown.label = Label::Unknown;
    let mut p = prediction(&unknown);
    p.confidence = Some(0.99);
    let r = benchmark::evaluate_predictions(&[unknown], &[p]).unwrap();
    assert_eq!(r.unknown_predictions, 1);
    assert_eq!(r.known_edge_recall, None);
    assert_eq!(r.false_merges, 0);
}

#[test]
fn negative_counterevidence_cannot_support_a_false_claim() {
    let c = case(
        "n",
        "doi:10.1234/v1",
        "same_project_as",
        "doi:10.1234/v2",
        "negative",
    );
    let r = benchmark::evaluate_predictions(&[c.clone()], &[prediction(&c)]).unwrap();
    assert_eq!(r.false_merges, 1);
    assert_eq!(r.retrieval.false_merge_rate_adjudicated, Some(1.0));
    assert_eq!(r.retrieval.evidence_supported_predictions, 0);
    assert_eq!(r.retrieval.evidence_unsupported_predictions, 1);
    assert_eq!(r.precision_adjudicated, Some(0.0));
}

#[test]
fn legacy_identity_false_merges_and_unknown_confidence_are_reported_separately() {
    let c = case(
        "n",
        "doi:10.1234/v1",
        "same_project_as",
        "doi:10.1234/v2",
        "negative",
    );
    let mut bad = prediction(&c);
    bad.relation = "same_as".into();
    bad.confidence = Some(0.95);
    std::mem::swap(&mut bad.subject, &mut bad.object);
    let mut unknown = bad.clone();
    unknown.object = "doi:10.1234/other".into();
    let r = benchmark::evaluate_predictions(&[c], &[bad, unknown]).unwrap();
    assert_eq!(r.false_merges, 1);
    assert_eq!(r.retrieval.unknown_identity_claims, 1);
    assert_eq!(r.retrieval.high_confidence_false_merges, 1);
    assert_eq!(r.retrieval.high_confidence_unknown_identity_claims, 1);
    assert_eq!(
        r.retrieval.high_confidence_false_merge_rate_adjudicated,
        Some(1.0)
    );
    assert_eq!(
        r.retrieval.high_confidence_identity_adjudication_coverage,
        Some(0.5)
    );
    assert_eq!(r.closed_candidate.returned_edges, 1);
    assert_eq!(r.retrieval.returned_edges, 2);
}

#[test]
fn only_same_project_as_is_symmetric() {
    for (relation, expected) in [
        ("same_project_as", 1),
        ("version_of", 0),
        ("repository_of", 0),
    ] {
        let c = case("p", "doi:10.1234/a", relation, "doi:10.1234/b", "positive");
        let mut p = prediction(&c);
        std::mem::swap(&mut p.subject, &mut p.object);
        assert_eq!(
            benchmark::evaluate_predictions(&[c], &[p])
                .unwrap()
                .recovered_positive_edges,
            expected
        );
    }
}

#[test]
fn different_evidence_is_unreviewed_and_missing_evidence_is_unsupported() {
    let c = case(
        "p",
        "doi:10.1234/v1",
        "version_of",
        "doi:10.1234/concept",
        "positive",
    );
    let mut p = prediction(&c);
    p.evidence[0].field = "different_field".into();
    let r = benchmark::evaluate_predictions(&[c.clone()], &[p.clone()]).unwrap();
    assert_eq!(r.recovered_positive_edges, 1);
    assert_eq!(r.retrieval.evidence_unreviewed_predictions, 1);
    assert_eq!(r.retrieval.evidence_precision_adjudicated, None);
    p.evidence.clear();
    let r = benchmark::evaluate_predictions(&[c], &[p]).unwrap();
    assert_eq!(r.retrieval.evidence_unsupported_predictions, 1);
    assert_eq!(r.retrieval.unsupported_claim_rate, Some(1.0));
}

#[test]
fn schema_rejects_stale_hash_duplicate_id_conflicting_labels_and_same_as_gold() {
    let c = case(
        "p",
        "doi:10.1234/v1",
        "version_of",
        "doi:10.1234/concept",
        "positive",
    );
    let encoded = serde_json::to_string(&c).unwrap();
    assert!(benchmark::parse_cases(&format!("{encoded}\n{encoded}")).is_err());
    let mut other = c.clone();
    other.id = "another".into();
    other.label = Label::Negative;
    other.subject = "https://doi.org/10.1234/V1".into();
    assert!(benchmark::parse_cases(&format!(
        "{encoded}\n{}",
        serde_json::to_string(&other).unwrap()
    ))
    .is_err());
    for change in ["hash", "relation", "review", "date", "id"] {
        let mut other = c.clone();
        match change {
            "hash" => other.evidence[0].excerpt.push('!'),
            "relation" => other.relation = "same_as".into(),
            "review" => other.review_status = "human_reviewed".into(),
            "date" => other.evidence[0].captured_at = "2026-02-31T12:00:00Z".into(),
            "id" => other.subject = "not an identifier".into(),
            _ => unreachable!(),
        }
        assert!(
            benchmark::parse_cases(&serde_json::to_string(&other).unwrap()).is_err(),
            "{change}"
        );
    }
}

#[test]
fn identifier_normalization_preserves_versions_and_release_paths() {
    for (a, b) in [
        ("arxiv:1706.03762", "arxiv:1706.03762v7"),
        ("doi:10.5281/zenodo.60943", "doi:10.5281/zenodo.800648"),
        (
            "https://github.com/a/b",
            "https://github.com/a/b/releases/tag/v1",
        ),
    ] {
        assert_ne!(
            benchmark::normalize_id(a).unwrap(),
            benchmark::normalize_id(b).unwrap()
        );
    }
    assert_eq!(
        benchmark::normalize_id("GitHub:A/B").unwrap(),
        "https://github.com/a/b"
    );
    assert_eq!(
        benchmark::normalize_id("Bioconductor:DESeq2").unwrap(),
        "bioconductor:DESeq2"
    );
}

struct Fake {
    calls: Cell<usize>,
    failure: bool,
}
impl Fetch for Fake {
    fn get(&self, url: &str, _: &str) -> Result<Response, String> {
        self.calls.set(self.calls.get() + 1);
        if self.failure {
            return Err("fixture intentionally unavailable".into());
        }
        assert!(url.starts_with("https://api.datacite.org/dois/10.1234/v1"));
        Ok(Response { status: 200, body: serde_json::json!({"data": {"attributes": {
            "doi": "10.1234/v1", "url": "https://github.com/a/b", "relatedIdentifiers": [{
                "relationType": "IsVersionOf", "relatedIdentifier": "10.1234/concept", "relatedIdentifierType": "DOI"
            }]
        }}}).to_string() })
    }
}

#[test]
fn real_provider_parsing_and_single_source_baseline_use_metadata_not_gold() {
    let c = case(
        "p",
        "doi:10.1234/v1",
        "version_of",
        "doi:10.1234/concept",
        "positive",
    );
    let mut n = c.clone();
    n.id = "negative".into();
    n.relation = "same_project_as".into();
    n.label = Label::Negative;
    let http = Fake {
        calls: Cell::new(0),
        failure: false,
    };
    let r = benchmark::run_with_baseline(&http, &[c.clone(), n], options(), Baseline::Datacite)
        .unwrap();
    assert_eq!(r.recovered_positive_edges, 1);
    assert_eq!(http.calls.get(), 1, "one shared seed is fetched once");
    assert_eq!(r.closed_candidate.returned_edges, 1);
    assert_eq!(
        r.retrieval.returned_edges, 2,
        "unrelated landing-page prediction remains visible"
    );
    assert_eq!(r.unknown_predictions, 1);
    assert_eq!(r.mean_api_calls, Some(1.0));
    let mut wrong_gold = c;
    wrong_gold.object = "doi:10.1234/wrong".into();
    assert_eq!(
        benchmark::run_with_baseline(&http, &[wrong_gold], options(), Baseline::Datacite)
            .unwrap()
            .recovered_positive_edges,
        0
    );
}

#[test]
fn unsupported_seed_is_separate_from_transport_error_and_abstention() {
    let c = case(
        "p",
        "bioconductor:limma",
        "same_project_as",
        "doi:10.1234/package",
        "positive",
    );
    let http = Fake {
        calls: Cell::new(0),
        failure: false,
    };
    let r = benchmark::run(&http, &[c], options()).unwrap();
    assert_eq!(r.unsupported_seeds, 1);
    assert_eq!(r.errored_cases, 0);
    assert_eq!(r.abstentions, 0);
    assert_eq!(r.known_edge_recall, Some(0.0));
    assert_eq!(http.calls.get(), 0);
    let c = case(
        "p",
        "doi:10.1234/v1",
        "version_of",
        "doi:10.1234/concept",
        "positive",
    );
    let r = benchmark::run_with_baseline(&http, &[c], options(), Baseline::Github).unwrap();
    assert_eq!(r.unsupported_seeds, 1);
    assert_eq!(http.calls.get(), 0);
}

#[test]
fn failed_requests_do_not_become_successful_abstentions() {
    let c = case(
        "p",
        "doi:10.1234/v1",
        "version_of",
        "doi:10.1234/concept",
        "positive",
    );
    let http = Fake {
        calls: Cell::new(0),
        failure: true,
    };
    let r = benchmark::run(&http, &[c], options()).unwrap();
    assert_eq!(r.errored_cases, 1);
    assert_eq!(r.abstentions, 0);
    assert_eq!(r.cases[0].outcome, "error");
    assert!(!r.cases[0].errors.is_empty());
}

#[test]
fn imported_confidence_must_be_probability() {
    let c = case(
        "p",
        "doi:10.1234/v1",
        "version_of",
        "doi:10.1234/concept",
        "positive",
    );
    let mut p = prediction(&c);
    p.confidence = Some(1.1);
    assert!(benchmark::parse_predictions(&serde_json::to_string(&p).unwrap()).is_err());
    assert!(benchmark::evaluate_predictions(&[c], &[p]).is_err());
}

#[test]
fn a_true_edge_returned_for_the_wrong_seed_does_not_inflate_recall() {
    let c = case(
        "p",
        "doi:10.1234/v1",
        "version_of",
        "doi:10.1234/concept",
        "positive",
    );
    let mut p = prediction(&c);
    p.seed = Some("doi:10.1234/different_query".into());
    let r = benchmark::evaluate_predictions(&[c], &[p]).unwrap();
    assert_eq!(r.recovered_positive_edges, 0);
    assert_eq!(r.known_edge_recall, Some(0.0));
    assert!(!r.cases[0].recovered);
    assert_eq!(r.retrieval.correct_predictions, 1);
    assert_eq!(r.precision_adjudicated, Some(1.0));
}

#[test]
fn repeated_edge_at_different_query_seeds_has_separate_recall_targets() {
    let a = case(
        "p",
        "doi:10.1234/v1",
        "version_of",
        "doi:10.1234/concept",
        "positive",
    );
    let mut b = a.clone();
    b.id = "another_query".into();
    b.seed = b.object.clone();
    let r = benchmark::evaluate_predictions(&[a.clone(), b], &[prediction(&a)]).unwrap();
    assert_eq!(r.known_positive_edges, 2);
    assert_eq!(r.recovered_positive_edges, 1);
    assert_eq!(r.known_edge_recall, Some(0.5));
    assert_eq!(r.retrieval.returned_edges, 1);
    assert_eq!(r.precision_adjudicated, Some(1.0));
}

#[test]
fn imported_assertions_must_name_the_query_seed() {
    let c = case(
        "p",
        "doi:10.1234/v1",
        "version_of",
        "doi:10.1234/concept",
        "positive",
    );
    let mut p = prediction(&c);
    p.seed = None;
    assert!(benchmark::evaluate_predictions(&[c], &[p])
        .unwrap_err()
        .contains("seed is required"));
}

struct Partial;
impl Fetch for Partial {
    fn get(&self, url: &str, _: &str) -> Result<Response, String> {
        if url.contains("contents/CITATION.cff") {
            return Err("missing fixture".into());
        }
        if url.contains("api.github.com") {
            return Ok(Response {
                status: 200,
                body: r#"{"full_name":"a/b","parent":{"html_url":"https://github.com/x/y"}}"#
                    .into(),
            });
        }
        panic!("unexpected endpoint {url}");
    }
}
#[test]
fn partial_success_preserves_recovery_and_exposes_incomplete_execution() {
    let c = case("p", "github:a/b", "fork_of", "github:x/y", "positive");
    let r = benchmark::run_with_baseline(&Partial, &[c], options(), Baseline::Github).unwrap();
    assert_eq!(r.recovered_positive_edges, 1);
    assert_eq!(r.cases[0].outcome, "recovered");
    assert_eq!(r.errored_cases, 1);
    assert_eq!(r.errored_runs, 1);
    assert_eq!(r.total_api_calls, 2);
    assert!(r.incomplete);
}

#[test]
fn reverse_legacy_identity_assertions_count_once_without_positive_aliasing() {
    let c = case(
        "n",
        "doi:10.1234/v1",
        "same_project_as",
        "doi:10.1234/v2",
        "negative",
    );
    let mut a = prediction(&c);
    a.relation = "same_as".into();
    a.confidence = Some(0.95);
    let mut b = a.clone();
    std::mem::swap(&mut b.subject, &mut b.object);
    let r = benchmark::evaluate_predictions(&[c.clone()], &[a.clone(), b]).unwrap();
    assert_eq!(r.retrieval.returned_edges, 1);
    assert_eq!(r.false_merges, 1);
    assert_eq!(r.retrieval.high_confidence_adjudicated_identity_claims, 1);
    let mut positive = c;
    positive.label = Label::Positive;
    let r = benchmark::evaluate_predictions(&[positive], &[a]).unwrap();
    assert_eq!(r.recovered_positive_edges, 0);
    assert_eq!(r.unknown_predictions, 1);
}
