use crate::{
    http::Fetch,
    id::Id,
    model::{claim, Batch, Claim, Relation, Strength},
    providers::request,
};
use regex::Regex;
use roxmltree::Document;
use std::sync::OnceLock;
const ATOM: &str = "http://www.w3.org/2005/Atom";
const ARXIV: &str = "http://arxiv.org/schemas/atom";
fn github_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"https?://github\.com/[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+").unwrap())
}
pub fn parse(id: &Id, endpoint: &str, body: &str) -> Result<Vec<Claim>, String> {
    let doc = Document::parse(body).map_err(|e| e.to_string())?;
    let entry = doc
        .descendants()
        .find(|n| n.has_tag_name((ATOM, "entry")))
        .ok_or("no arXiv entry")?;
    let raw = entry
        .children()
        .find(|n| n.has_tag_name((ATOM, "id")))
        .and_then(|n| n.text())
        .ok_or("missing arXiv entry id")?;
    let actual = Id::parse(raw).ok_or("invalid arXiv entry id or API error")?;
    let base = actual.arxiv_base().ok_or("not an arXiv entry")?;
    if id.arxiv_base().as_ref() != Some(&base) || (id != &base && id != &actual) {
        return Err("arXiv returned a different work/version".into());
    }
    let version = (actual != base).then(|| {
        claim(
            &actual,
            Relation::VersionOf,
            base,
            "arxiv",
            endpoint,
            "entry.id",
            raw,
            Strength::Declared,
        )
    });
    let doi = entry
        .children()
        .filter(|n| n.has_tag_name((ARXIV, "doi")))
        .filter_map(|n| {
            let raw = n.text()?.trim();
            let object = Id::parse(raw)?;
            Some(claim(
                &actual,
                Relation::PublishedAs,
                object,
                "arxiv",
                endpoint,
                "entry.arxiv:doi",
                raw,
                Strength::Declared,
            ))
        });
    let mentions = entry
        .children()
        .filter(|n| n.has_tag_name((ARXIV, "comment")) || n.has_tag_name((ATOM, "summary")))
        .flat_map(|n| {
            let field = n.tag_name().name();
            let actual = &actual;
            github_re()
                .find_iter(n.text().unwrap_or_default())
                .filter_map(move |m| {
                    let raw = m.as_str().trim_end_matches('.');
                    Id::parse(raw).map(|object| {
                        claim(
                            &actual,
                            Relation::Mentions,
                            object,
                            "arxiv",
                            endpoint,
                            field,
                            raw,
                            Strength::Mention,
                        )
                    })
                })
                .collect::<Vec<_>>()
        });
    Ok(version.into_iter().chain(doi).chain(mentions).collect())
}
pub fn fetch<F: Fetch>(http: &F, id: &Id, arxiv: &str) -> Batch {
    let mut url = url::Url::parse("https://export.arxiv.org/api/query").unwrap();
    url.query_pairs_mut()
        .append_pair("id_list", arxiv)
        .append_pair("max_results", "1");
    let endpoint = url.to_string();
    request(
        http,
        id,
        "arxiv",
        &endpoint,
        "application/atom+xml",
        |body| parse(id, &endpoint, body),
    )
}
