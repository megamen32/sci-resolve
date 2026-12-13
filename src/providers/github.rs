use crate::{
    http::Fetch,
    id::Id,
    model::{claim, Batch, Claim, Relation, Strength},
    providers::{combine, request},
};
use serde_json::Value;

pub fn metadata(id: &Id, endpoint: &str, body: &str) -> Result<Vec<Claim>, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let canonical = v["full_name"]
        .as_str()
        .and_then(Id::github)
        .ok_or("missing GitHub full_name")?;
    let rename = (canonical != *id).then(|| {
        claim(
            id,
            Relation::SameAs,
            canonical.clone(),
            "github",
            endpoint,
            "full_name",
            v["full_name"].as_str().unwrap_or_default(),
            Strength::Declared,
        )
    });
    let fields = [
        ("/parent/html_url", Relation::ForkOf),
        ("/homepage", Relation::LandingPage),
    ];
    Ok(rename
        .into_iter()
        .chain(fields.into_iter().filter_map(|(field, rel)| {
            let raw = v.pointer(field)?.as_str()?;
            let object = Id::parse(raw)?;
            (object != canonical).then(|| {
                claim(
                    &canonical,
                    rel,
                    object,
                    "github",
                    endpoint,
                    field,
                    raw,
                    Strength::Declared,
                )
            })
        }))
        .collect())
}

pub fn citation(id: &Id, endpoint: &str, body: &str) -> Result<Vec<Claim>, String> {
    let v: serde_yaml::Value = serde_yaml::from_str(body).map_err(|e| e.to_string())?;
    let mut fields = vec![
        (
            "doi".to_string(),
            v.get("doi").and_then(|x| x.as_str()),
            Relation::DeclaredIdentifier,
        ),
        (
            "preferred-citation.doi".to_string(),
            v.get("preferred-citation")
                .and_then(|x| x.get("doi"))
                .and_then(|x| x.as_str()),
            Relation::PreferredCitation,
        ),
        (
            "repository-code".to_string(),
            v.get("repository-code").and_then(|x| x.as_str()),
            Relation::DeclaredIdentifier,
        ),
    ];
    if let Some(items) = v.get("identifiers").and_then(|x| x.as_sequence()) {
        fields.extend(items.iter().enumerate().filter_map(|(i, x)| {
            let kind = x.get("type")?.as_str()?;
            matches!(kind, "doi" | "url").then(|| {
                (
                    format!("identifiers[{i}].value"),
                    x.get("value").and_then(|x| x.as_str()),
                    Relation::DeclaredIdentifier,
                )
            })
        }));
    }
    Ok(fields
        .into_iter()
        .filter_map(|(field, raw, relation)| {
            let raw = raw?;
            let object = Id::parse(raw)?;
            (&object != id).then(|| {
                claim(
                    id,
                    relation,
                    object,
                    "github_cff",
                    endpoint,
                    &field,
                    raw,
                    Strength::Declared,
                )
            })
        })
        .collect())
}
pub fn fetch<F: Fetch>(http: &F, id: &Id, repo: &str) -> Batch {
    let base = format!("https://api.github.com/repos/{repo}");
    let cff = format!("{base}/contents/CITATION.cff");
    combine([
        request(
            http,
            id,
            "github",
            &base,
            "application/vnd.github+json",
            |body| metadata(id, &base, body),
        ),
        request(
            http,
            id,
            "github_cff",
            &cff,
            "application/vnd.github.raw+json",
            |body| citation(id, &cff, body),
        ),
    ])
}
