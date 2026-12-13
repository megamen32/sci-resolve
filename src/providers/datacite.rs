use crate::{
    http::Fetch,
    id::Id,
    model::{claim, Batch, Claim, Relation, Strength},
    providers::{doi_endpoint, request},
};
use serde_json::Value;

pub fn relation(s: &str) -> Relation {
    match s {
        "IsIdenticalTo" => Relation::SameAs,
        "IsVersionOf" => Relation::VersionOf,
        "HasVersion" => Relation::HasVersion,
        "IsNewVersionOf" => Relation::NewVersionOf,
        "IsPreviousVersionOf" => Relation::PreviousVersionOf,
        "IsSupplementTo" => Relation::IsSupplementTo,
        "IsSupplementedBy" => Relation::IsSupplementedBy,
        "IsDescribedBy" => Relation::DescribedBy,
        "Describes" => Relation::Describes,
        "Cites" => Relation::Cites,
        "IsCitedBy" => Relation::IsCitedBy,
        "References" => Relation::References,
        "IsReferencedBy" => Relation::IsReferencedBy,
        other => Relation::Other(other.into()),
    }
}
fn record(v: &Value, endpoint: &str) -> Result<Vec<Claim>, String> {
    let a = v.get("attributes").ok_or("missing DataCite attributes")?;
    let subject = a["doi"]
        .as_str()
        .or_else(|| v["id"].as_str())
        .and_then(Id::doi)
        .ok_or("missing DataCite DOI")?;
    let landing = a["url"]
        .as_str()
        .and_then(|raw| Id::parse(raw).map(|id| (raw, id)))
        .filter(|(_, id)| id != &subject)
        .map(|(raw, object)| {
            claim(
                &subject,
                Relation::LandingPage,
                object,
                "datacite",
                endpoint,
                "attributes.url",
                raw,
                Strength::Declared,
            )
        });
    let related = a["relatedIdentifiers"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(i, r)| {
            let raw = r["relatedIdentifier"].as_str()?;
            let rel = r["relationType"].as_str()?;
            let kind = r["relatedIdentifierType"].as_str()?;
            let object = match kind {
                "DOI" => Id::doi(raw).or_else(|| Id::parse(raw)),
                "arXiv" => Id::arxiv(raw).or_else(|| Id::parse(raw)),
                "URL" => Id::parse(raw),
                _ => None,
            }?;
            (object != subject).then(|| {
                claim(
                    &subject,
                    relation(rel),
                    object,
                    "datacite",
                    endpoint,
                    &format!("attributes.relatedIdentifiers[{i}]"),
                    &r.to_string(),
                    Strength::Declared,
                )
            })
        });
    Ok(landing.into_iter().chain(related).collect())
}
pub fn parse(id: &Id, endpoint: &str, body: &str) -> Result<Vec<Claim>, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let d = v.get("data").ok_or("missing DataCite data")?;
    let found = d["attributes"]["doi"]
        .as_str()
        .or_else(|| d["id"].as_str())
        .and_then(Id::doi);
    if found.as_ref() != Some(id) {
        return Err("DataCite returned a different DOI".into());
    }
    record(d, endpoint)
}
pub fn reverse(id: &Id, endpoint: &str, body: &str) -> Result<Vec<Claim>, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let records = v["data"]
        .as_array()
        .ok_or("missing DataCite search results")?;
    // Search results are only candidates; require an explicit exact normalized edge.
    Ok(records
        .iter()
        .filter_map(|r| record(r, endpoint).ok())
        .flat_map(|claims| {
            if claims.iter().any(|c| &c.object == id) {
                claims
            } else {
                vec![]
            }
        })
        .collect())
}
pub fn fetch<F: Fetch>(http: &F, id: &Id, doi: &str) -> Batch {
    let endpoint = doi_endpoint("https://api.datacite.org/dois/", doi);
    request(
        http,
        id,
        "datacite",
        &endpoint,
        "application/vnd.api+json",
        |body| parse(id, &endpoint, body),
    )
}
pub fn reverse_fetch<F: Fetch>(http: &F, id: &Id) -> Batch {
    let mut url = url::Url::parse("https://api.datacite.org/dois").unwrap();
    let value = id.to_string();
    let query = format!("relatedIdentifiers.relatedIdentifier:\"{value}\" OR url:\"{value}\"");
    url.query_pairs_mut()
        .append_pair("query", &query)
        .append_pair("page[size]", "25");
    let endpoint = url.to_string();
    request(
        http,
        id,
        "datacite_reverse",
        &endpoint,
        "application/vnd.api+json",
        |body| reverse(id, &endpoint, body),
    )
}
