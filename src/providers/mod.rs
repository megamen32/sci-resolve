pub mod arxiv;
pub mod crossref;
pub mod datacite;
pub mod github;
use crate::{
    http::Fetch,
    id::Id,
    model::{Batch, Claim, Observation},
};

pub fn request<F: Fetch>(
    http: &F,
    id: &Id,
    provider: &str,
    url: &str,
    accept: &str,
    parse: impl FnOnce(&str) -> Result<Vec<Claim>, String>,
) -> Batch {
    let (claims, status, detail) = match http.get(url, accept) {
        Ok(r) if (200..300).contains(&r.status) => match parse(&r.body) {
            Ok(claims) => (claims, "ok".into(), None),
            Err(e) => (vec![], "parse_error".into(), Some(e)),
        },
        Ok(r) => (vec![], format!("http_{}", r.status), None),
        Err(e) => (vec![], "transport_error".into(), Some(e)),
    };
    Batch {
        claims,
        observations: vec![Observation {
            subject: id.clone(),
            provider: provider.into(),
            endpoint: url.into(),
            status,
            detail,
        }],
    }
}
pub fn combine(batches: impl IntoIterator<Item = Batch>) -> Batch {
    batches.into_iter().fold(Batch::default(), |mut acc, b| {
        acc.claims.extend(b.claims);
        acc.observations.extend(b.observations);
        acc
    })
}
pub fn doi_endpoint(base: &str, doi: &str) -> String {
    let mut url = url::Url::parse(base).expect("constant API base");
    url.path_segments_mut()
        .expect("hierarchical URL")
        .pop_if_empty()
        .extend(doi.split('/'));
    url.to_string()
}
