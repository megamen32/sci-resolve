use crate::{
    http::Fetch,
    id::Id,
    model::{claim, Batch, Claim, Relation, Strength},
    providers::{doi_endpoint, request},
};
use serde_json::Value;
pub fn parse(id: &Id, endpoint: &str, body: &str) -> Result<Vec<Claim>, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let m = v.get("message").ok_or("missing Crossref message")?;
    if m["DOI"].as_str().and_then(Id::doi).as_ref() != Some(id) {
        return Err("Crossref returned a different DOI".into());
    }
    let claims = m["relation"]
        .as_object()
        .into_iter()
        .flatten()
        .flat_map(|(key, values)| {
            let rel = match key.as_str() {
                "is-preprint-of" => Relation::PublishedAs,
                "has-preprint" => Relation::Other("has_preprint".into()),
                "is-version-of" => Relation::VersionOf,
                "has-version" => Relation::HasVersion,
                "is-identical-to" => Relation::SameAs,
                "is-supplement-to" => Relation::IsSupplementTo,
                "is-supplemented-by" => Relation::IsSupplementedBy,
                _ => Relation::Other(key.clone()),
            };
            values
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(move |v| {
                    let raw = v["id"].as_str()?;
                    let object = Id::parse(raw)?;
                    (&object != id).then(|| {
                        claim(
                            id,
                            rel.clone(),
                            object,
                            "crossref",
                            endpoint,
                            &format!("message.relation.{key}"),
                            &v.to_string(),
                            Strength::Declared,
                        )
                    })
                })
        });
    Ok(claims.collect())
}
pub fn fetch<F: Fetch>(http: &F, id: &Id, doi: &str) -> Batch {
    let endpoint = doi_endpoint("https://api.crossref.org/works/", doi);
    request(
        http,
        id,
        "crossref",
        &endpoint,
        "application/json",
        |body| parse(id, &endpoint, body),
    )
}
