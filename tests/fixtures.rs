use sci_resolve::{
    http::{Fetch, Response},
    id::Id,
    model::{Relation, Strength},
    providers::{arxiv, datacite, github},
    resolver::{resolve, Options},
};
const DOI: &str = "10.1234/example";
const DC: &str = r#"{"data":{"id":"10.1234/example","attributes":{"doi":"10.1234/example","url":"https://github.com/a/b","relatedIdentifiers":[{"relatedIdentifier":"10.1234/concept","relatedIdentifierType":"DOI","relationType":"IsVersionOf"},{"relatedIdentifier":"https://github.com/a/b","relatedIdentifierType":"URL","relationType":"IsSupplementTo"}]}}}"#;
const ATOM: &str = r#"<feed xmlns="http://www.w3.org/2005/Atom" xmlns:arxiv="http://arxiv.org/schemas/atom"><entry><id>http://arxiv.org/abs/1706.03762v7</id><arxiv:doi>10.1234/paper</arxiv:doi><arxiv:comment>Code: https://github.com/a/b.</arxiv:comment></entry></feed>"#;
#[test]
fn datacite_preserves_relation_and_direction() {
    let id = Id::doi(DOI).unwrap();
    let claims = datacite::parse(&id, "fixture", DC).unwrap();
    assert_eq!(claims.len(), 3);
    assert!(claims.iter().any(|c| c.subject == id
        && c.relation == Relation::VersionOf
        && c.object == Id::doi("10.1234/concept").unwrap()));
    assert!(!claims.iter().any(|c| c.relation == Relation::SameAs));
    assert!(datacite::parse(&Id::doi("10.1234/wrong").unwrap(), "fixture", DC).is_err());
}
#[test]
fn arxiv_version_and_mention_are_distinct() {
    let id = Id::arxiv("1706.03762").unwrap();
    let claims = arxiv::parse(&id, "fixture", ATOM).unwrap();
    assert_eq!(claims.len(), 3);
    assert!(claims
        .iter()
        .any(|c| c.relation == Relation::VersionOf && c.object == id));
    assert!(claims
        .iter()
        .any(|c| c.relation == Relation::Mentions && c.evidence.strength == Strength::Mention));
    assert!(arxiv::parse(&Id::arxiv("1706.03762v1").unwrap(), "fixture", ATOM).is_err());
}
#[test]
fn cff_preferred_citation_not_identity() {
    let id = Id::github("a/b").unwrap();
    let c = github::citation(
        &id,
        "fixture",
        "cff-version: 1.2.0\ndoi: 10.1234/software\npreferred-citation:\n  doi: 10.1234/paper\n",
    )
    .unwrap();
    assert_eq!(c.len(), 2);
    assert!(c.iter().any(|x| x.relation == Relation::PreferredCitation));
    assert!(!c.iter().any(|x| x.relation == Relation::SameAs));
}
#[test]
fn reverse_rejects_unrelated_candidates() {
    let record = serde_json::from_str::<serde_json::Value>(DC).unwrap()["data"].clone();
    let body = serde_json::json!({"data":[record]}).to_string();
    assert!(
        datacite::reverse(&Id::github("x/y").unwrap(), "fixture", &body)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        datacite::reverse(&Id::github("a/b").unwrap(), "fixture", &body)
            .unwrap()
            .len(),
        3
    );
}
struct Fake;
impl Fetch for Fake {
    fn get(&self, url: &str, _: &str) -> Result<Response, String> {
        let (status, body) = if url.contains("api.datacite.org/dois/10.1234/example") {
            (200, DC)
        } else if url.contains("api.github.com/repos/a/b") && !url.contains("/contents/") {
            (200, r#"{"full_name":"a/b"}"#)
        } else {
            (404, "")
        };
        Ok(Response {
            status,
            body: body.into(),
        })
    }
}
#[test]
fn bounded_graph_and_explicit_failures() {
    let graph = resolve(
        &Fake,
        Id::doi(DOI).unwrap(),
        Options {
            depth: 2,
            max_nodes: 1,
            reverse: false,
        },
    );
    assert!(graph.truncated);
    assert_eq!(graph.visited.len(), 1);
    assert_eq!(graph.claims.len(), 3);
    let graph = resolve(
        &Fake,
        Id::github("a/b").unwrap(),
        Options {
            depth: 0,
            max_nodes: 2,
            reverse: false,
        },
    );
    assert!(graph.observations.iter().any(|o| o.status == "http_404"));
}
