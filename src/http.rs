use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};
#[derive(Clone, Debug)]
pub struct Response {
    pub status: u16,
    pub body: String,
}
pub trait Fetch {
    fn get(&self, url: &str, accept: &str) -> Result<Response, String>;
}

/// Count attempted HTTP operations without confusing replay with network I/O.
pub struct Measured<'a, F> {
    inner: &'a F,
    calls: Cell<usize>,
}
impl<'a, F: Fetch> Measured<'a, F> {
    pub fn new(inner: &'a F) -> Self {
        Self {
            inner,
            calls: Cell::new(0),
        }
    }
    pub fn calls(&self) -> usize {
        self.calls.get()
    }
}
impl<F: Fetch> Fetch for Measured<'_, F> {
    fn get(&self, url: &str, accept: &str) -> Result<Response, String> {
        self.calls.set(self.calls.get() + 1);
        self.inner.get(url, accept)
    }
}

/// A minimal captured HTTP response, independent of benchmark labels.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fixture {
    pub url: String,
    pub accept: String,
    pub status: u16,
    pub body: String,
    pub body_sha256: String,
    pub captured_at: String,
    pub license: String,
}

pub fn sha256(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

/// Replay only captured inputs. Missing responses never fall back to the network.
pub struct Frozen {
    fixtures: BTreeMap<(String, String), Fixture>,
    manifest_sha256: String,
}
impl Frozen {
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self, String> {
        let text = std::fs::read_to_string(path.as_ref())
            .map_err(|e| format!("fixture file {}: {e}", path.as_ref().display()))?;
        Self::from_jsonl(&text)
    }

    pub fn from_jsonl(text: &str) -> Result<Self, String> {
        let mut fixtures = BTreeMap::new();
        for (i, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let fixture: Fixture =
                serde_json::from_str(line).map_err(|e| format!("fixture line {}: {e}", i + 1))?;
            if sha256(&fixture.body) != fixture.body_sha256 {
                return Err(format!("fixture line {}: body SHA-256 mismatch", i + 1));
            }
            if !(100..600).contains(&fixture.status)
                || fixture.url.is_empty()
                || fixture.accept.is_empty()
                || fixture.captured_at.is_empty()
                || fixture.license.is_empty()
            {
                return Err(format!(
                    "fixture line {}: incomplete capture metadata",
                    i + 1
                ));
            }
            let key = (fixture.url.clone(), fixture.accept.clone());
            if fixtures.insert(key, fixture).is_some() {
                return Err(format!("fixture line {}: duplicate URL and Accept", i + 1));
            }
        }
        if fixtures.is_empty() {
            return Err("fixture file is empty".into());
        }
        Ok(Self {
            fixtures,
            manifest_sha256: sha256(text),
        })
    }

    pub fn fixtures(&self) -> impl Iterator<Item = &Fixture> {
        self.fixtures.values()
    }

    pub fn manifest_sha256(&self) -> &str {
        &self.manifest_sha256
    }
}
impl Fetch for Frozen {
    fn get(&self, url: &str, accept: &str) -> Result<Response, String> {
        let fixture = self
            .fixtures
            .get(&(url.to_string(), accept.to_string()))
            .ok_or_else(|| format!("missing frozen fixture: {url} (Accept: {accept})"))?;
        Ok(Response {
            status: fixture.status,
            body: fixture.body.clone(),
        })
    }
}

/// Small transport boundary. No shell, no user credentials, fixed provider URLs.
/// curl is a runtime dependency; parsing and graph logic are pure Rust.
#[derive(Default)]
pub struct Curl {
    last_arxiv: RefCell<Option<Instant>>,
    use_github_cli: bool,
}
impl Curl {
    pub fn new(use_github_cli: bool) -> Self {
        Self {
            use_github_cli,
            ..Self::default()
        }
    }
}
fn github_cli(endpoint: &str, accept: &str) -> Result<Response, String> {
    let output = Command::new("gh")
        .args([
            "api",
            "--hostname",
            "github.com",
            "--method",
            "GET",
            "--include",
            "-H",
            &format!("Accept: {accept}"),
            endpoint,
        ])
        .env("GH_PAGER", "cat")
        .env("NO_COLOR", "1")
        .output()
        .map_err(|e| format!("gh: {e}"))?;
    let text = String::from_utf8(output.stdout).map_err(|e| e.to_string())?;
    parse_gh_response(&text)
}
fn parse_gh_response(text: &str) -> Result<Response, String> {
    let (headers, body) = text
        .split_once("\r\n\r\n")
        .or_else(|| text.split_once("\n\n"))
        .ok_or("gh returned no HTTP headers")?;
    let status = headers
        .lines()
        .next()
        .filter(|s| s.starts_with("HTTP/"))
        .and_then(|s| s.split_whitespace().nth(1))
        .ok_or("gh returned no HTTP status")?
        .parse::<u16>()
        .map_err(|e| e.to_string())?;
    if body.len() > 4194304 {
        return Err("GitHub response exceeds size limit".into());
    }
    Ok(Response {
        status,
        body: body.to_string(),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gh_http_response() {
        let r =
            parse_gh_response("HTTP/2.0 404 Not Found\r\nContent-Type: application/json\r\n\r\n{}")
                .unwrap();
        assert_eq!(r.status, 404);
        assert_eq!(r.body, "{}");
        assert!(parse_gh_response("not a response").is_err());
    }

    #[test]
    fn replay_validates_integrity_and_never_invents_missing_responses() {
        let body = r#"{"full_name":"a/b"}"#;
        let fixture = serde_json::json!({
            "url":"https://api.github.com/repos/a/b", "accept":"application/json",
            "status":200, "body":body, "body_sha256":sha256(body),
            "captured_at":"2026-12-14T00:00:00Z", "license":"NOASSERTION"
        });
        let serialized = fixture.to_string();
        let replay = Frozen::from_jsonl(&serialized).unwrap();
        assert_eq!(
            replay
                .get("https://api.github.com/repos/a/b", "application/json")
                .unwrap()
                .body,
            body
        );
        assert!(replay
            .get("https://api.github.com/repos/a/b", "text/plain")
            .unwrap_err()
            .contains("missing frozen fixture"));
        assert!(replay
            .get("https://api.github.com/repos/a/c", "application/json")
            .is_err());
        let mut tampered = fixture;
        tampered["body"] = serde_json::json!("changed");
        assert!(Frozen::from_jsonl(&tampered.to_string()).is_err());
        assert!(Frozen::from_jsonl(&format!("{serialized}\n{serialized}")).is_err());
    }

    #[test]
    fn drift_ignores_irrelevant_fields_and_relation_order() {
        let selector = serde_json::json!({
            "format":"json", "pointer":"/data/attributes/relatedIdentifiers",
            "match":{"relationType":"IsVersionOf", "relatedIdentifier":"10.1234/concept"}
        });
        let a = r#"{"data":{"attributes":{"title":"old","relatedIdentifiers":[{"relationType":"IsVersionOf","relatedIdentifier":"10.1234/concept","relatedIdentifierType":"DOI"}]}}}"#;
        let b = r#"{"data":{"attributes":{"title":"new","relatedIdentifiers":[{"relationType":"Cites","relatedIdentifier":"10.1234/other","relatedIdentifierType":"DOI"},{"relatedIdentifierType":"DOI","relatedIdentifier":"10.1234/concept","relationType":"IsVersionOf","resourceTypeGeneral":"Software"}]}}}"#;
        assert_eq!(
            selected_excerpts(a, &selector).unwrap(),
            selected_excerpts(b, &selector).unwrap()
        );
        let changed = b.replace("10.1234/concept", "10.1234/different");
        assert!(selected_excerpts(&changed, &selector).unwrap().is_empty());
        assert!(selected_excerpts("{}", &selector).is_err());
    }

    #[test]
    fn html_drift_requires_the_named_field_not_an_unrelated_link() {
        let joss = serde_json::json!({"format":"html", "link_text":"Software repository", "extract":"href"});
        let page = r#"<a href="https://github.com/wrong/repo">Paper review</a><a class="btn" href="https://github.com/right/repo"><img src="icon"/> Software repository </a>"#;
        assert_eq!(
            selected_excerpts(page, &joss).unwrap(),
            ["https://github.com/right/repo"]
        );
        let bioc = serde_json::json!({"format":"html", "table_field":"URL", "extract":"href", "host":"github.com"});
        let page = r#"<a href="https://github.com/wrong/repo">Other link</a><table><tr><td class="field">URL</td><td><a href="https://example.org">website</a><a href="https://github.com/right/repo">repo</a></td></tr></table>"#;
        assert_eq!(
            selected_excerpts(page, &bioc).unwrap(),
            ["https://github.com/right/repo"]
        );
    }

    #[test]
    fn a_network_failure_is_unavailable_not_metadata_drift() {
        struct Offline;
        impl Fetch for Offline {
            fn get(&self, _: &str, _: &str) -> Result<Response, String> {
                Err("timeout".into())
            }
        }
        let excerpt = "https://github.com/a/b";
        let case: crate::benchmark::Case = serde_json::from_value(serde_json::json!({
            "id":"paper", "seed":excerpt, "subject":excerpt, "relation":"described_by",
            "object":"doi:10.1234/paper", "label":"positive", "subject_level":"repository", "object_level":"paper",
            "review_status":"agent_adjudicated", "rationale":"test source", "evidence":[{
                "source":"https://joss.theoj.org/papers/10.1234/paper", "field":"Software repository",
                "excerpt":excerpt, "excerpt_sha256":sha256(excerpt), "captured_at":"2026-12-14T00:00:00Z", "license":"CC-BY-4.0",
                "selector":{"format":"html","link_text":"Software repository","extract":"href"}
            }]
        })).unwrap();
        let report = drift_evidence(&Offline, &[case]);
        assert_eq!(report[0].status, "unavailable");
        assert_eq!(report[0].detail.as_deref(), Some("timeout"));
    }

    #[test]
    fn drift_rejects_a_different_record_and_http200_challenge_pages() {
        assert!(verify_source_identity(
            "https://api.datacite.org/dois/10.1234/expected",
            r#"{"data":{"attributes":{"doi":"10.1234/wrong","relatedIdentifiers":[]}}}"#
        )
        .is_err());
        assert!(verify_source_identity(
            "https://api.datacite.org/dois/10.1234/expected",
            r#"{"data":{"attributes":{"doi":"10.1234/expected","relatedIdentifiers":[]}}}"#
        )
        .is_ok());
        assert!(verify_source_identity(
            "https://joss.theoj.org/papers/10.21105/joss.09261",
            "<html><title>Please verify you are human</title></html>"
        )
        .is_err());
        assert!(verify_source_identity(
            "https://joss.theoj.org/papers/10.21105/joss.09261",
            r#"<meta content="10.21105/joss.09261" name="citation_doi">"#
        )
        .is_ok());
        assert!(verify_source_identity(
            "https://bioconductor.org/packages/limma/",
            "<html><title>Login required</title></html>"
        )
        .is_err());
        assert!(verify_source_identity(
            "https://bioconductor.org/packages/limma/",
            "<html><title>Bioconductor - limma</title></html>"
        )
        .is_ok());
    }
}
impl Fetch for Curl {
    fn get(&self, url: &str, accept: &str) -> Result<Response, String> {
        if self.use_github_cli {
            if let Some(endpoint) = url.strip_prefix("https://api.github.com") {
                if endpoint.starts_with("/repos/") {
                    return github_cli(endpoint, accept);
                }
            }
        }
        if url.starts_with("https://export.arxiv.org/") {
            if let Some(t) = *self.last_arxiv.borrow() {
                if let Some(delay) = Duration::from_secs(3).checked_sub(t.elapsed()) {
                    std::thread::sleep(delay);
                }
            }
            *self.last_arxiv.borrow_mut() = Some(Instant::now());
        }
        let output = Command::new("curl")
            .args([
                "--disable",
                "--silent",
                "--show-error",
                "--location",
                "--max-redirs",
                "3",
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--connect-timeout",
                "8",
                "--max-time",
                "25",
                "--max-filesize",
                "4194304",
                "--user-agent",
                "sci-resolve/0.1.0",
                "--header",
                &format!("Accept: {accept}"),
                "--write-out",
                "\n%{http_code}",
                "--",
                url,
            ])
            .output()
            .map_err(|e| format!("curl: {e}"))?;
        if !output.status.success() {
            return Err(format!(
                "curl exit {:?}: {}",
                output.status.code(),
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        let text = String::from_utf8(output.stdout).map_err(|e| e.to_string())?;
        let (body, status) = text.rsplit_once('\n').ok_or("missing HTTP status")?;
        Ok(Response {
            status: status.parse::<u16>().map_err(|e| e.to_string())?,
            body: body.to_string(),
        })
    }
}

#[derive(Debug, Serialize)]
pub struct DriftResult {
    pub case_id: String,
    pub source: String,
    pub field: String,
    /// unchanged, changed, or unavailable; an outage is not evidence drift.
    pub status: String,
    pub expected_sha256: String,
    pub comparison_kind: String,
    pub expected_projection_sha256: Option<String>,
    pub observed_excerpts: Vec<String>,
    pub observed_projection_sha256: Vec<String>,
    pub detail: Option<String>,
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    regex::Regex::new(&format!(
        r#"(?is)\b{}\s*=\s*["']([^"']+)["']"#,
        regex::escape(name)
    ))
    .ok()?
    .captures(tag)?
    .get(1)
    .map(|m| m.as_str().to_string())
}

/// A successful HTTP status alone does not establish that the expected record
/// was returned: a challenge page or another DOI must not count as drift.
fn verify_source_identity(source: &str, body: &str) -> Result<(), String> {
    if let Some(doi) = source.strip_prefix("https://api.datacite.org/dois/") {
        let expected = percent_encoding::percent_decode_str(doi)
            .decode_utf8()
            .map_err(|e| e.to_string())?;
        let document: serde_json::Value =
            serde_json::from_str(body).map_err(|e| format!("invalid source JSON: {e}"))?;
        let actual = document
            .pointer("/data/attributes/doi")
            .or_else(|| document.pointer("/data/id"))
            .and_then(|v| v.as_str())
            .and_then(crate::id::Id::doi);
        if actual.is_none() || actual != crate::id::Id::doi(&expected) {
            return Err("source returned a different or missing DataCite DOI".into());
        }
    } else if let Some(doi) = source.strip_prefix("https://joss.theoj.org/papers/") {
        let metas = regex::Regex::new(r"(?is)<meta\b[^>]*>").unwrap();
        let actual = metas.find_iter(body).find_map(|tag| {
            (attribute(tag.as_str(), "name").as_deref() == Some("citation_doi"))
                .then(|| attribute(tag.as_str(), "content"))
                .flatten()
        });
        if actual.as_deref().and_then(crate::id::Id::doi) != crate::id::Id::doi(doi)
            || actual.is_none()
        {
            return Err(
                "source returned no matching JOSS citation_doi (page/schema unavailable)".into(),
            );
        }
    } else if let Some(path) = source.strip_prefix("https://bioconductor.org/packages/") {
        let name = path
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .trim_end_matches(".html");
        let title = regex::Regex::new(r"(?is)<title\b[^>]*>(.*?)</title\s*>").unwrap();
        let title = title.captures(body).map(|c| text_content(&c[1]));
        if title.as_deref() != Some(format!("Bioconductor - {name}").as_str()) {
            return Err(
                "source returned no matching Bioconductor package title (page/schema unavailable)"
                    .into(),
            );
        }
    }
    Ok(())
}

fn text_content(html: &str) -> String {
    regex::Regex::new(r"(?s)<[^>]*>")
        .unwrap()
        .replace_all(html, " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn links(html: &str) -> Vec<(String, String)> {
    let anchors = regex::Regex::new(r"(?is)<a\b([^>]*)>(.*?)</a\s*>").unwrap();
    let href = regex::Regex::new(r#"(?is)\bhref\s*=\s*["']([^"']+)["']"#).unwrap();
    anchors
        .captures_iter(html)
        .filter_map(|a| {
            let value = href.captures(&a[1])?.get(1)?.as_str();
            Some((value.replace("&amp;", "&"), text_content(&a[2])))
        })
        .collect()
}

fn relation_excerpt(value: &serde_json::Value) -> Result<String, String> {
    let object = value
        .as_object()
        .ok_or("selected relation is not an object")?;
    let mut fields = serde_json::Map::new();
    for key in ["relatedIdentifier", "relatedIdentifierType", "relationType"] {
        let v = object
            .get(key)
            .ok_or_else(|| format!("selected relation lacks {key}"))?;
        fields.insert(key.into(), v.clone());
    }
    Ok(serde_json::Value::Object(fields).to_string())
}

/// Extract only the evidence-bearing field. Array order and unrelated metadata
/// are deliberately ignored; these selectors do not constitute new providers.
fn selected_excerpts(body: &str, selector: &serde_json::Value) -> Result<Vec<String>, String> {
    match selector["format"].as_str() {
        Some("json") => {
            let document: serde_json::Value =
                serde_json::from_str(body).map_err(|e| format!("invalid source JSON: {e}"))?;
            let pointer = selector["pointer"].as_str().ok_or("missing JSON pointer")?;
            let array = document
                .pointer(pointer)
                .and_then(|v| v.as_array())
                .ok_or("source no longer has the selected array")?;
            let matched = selector["match"]
                .as_object()
                .ok_or("missing JSON match selector")?;
            array
                .iter()
                .filter(|v| {
                    matched
                        .iter()
                        .all(|(k, expected)| v.get(k) == Some(expected))
                })
                .map(relation_excerpt)
                .collect()
        }
        Some("html") => {
            if let Some(label) = selector["link_text"].as_str() {
                return Ok(links(body)
                    .into_iter()
                    .filter(|(_, text)| text == label)
                    .map(|(href, _)| href)
                    .collect());
            }
            if let Some(field) = selector["table_field"].as_str() {
                let rows = regex::Regex::new(r"(?is)<tr\b[^>]*>(.*?)</tr\s*>").unwrap();
                let cells = regex::Regex::new(r"(?is)<t[dh]\b[^>]*>(.*?)</t[dh]\s*>").unwrap();
                let mut values = Vec::new();
                for row in rows.captures_iter(body) {
                    let mut cs = cells.captures_iter(row.get(1).unwrap().as_str());
                    if cs.next().map(|c| text_content(&c[1])).as_deref() != Some(field) {
                        continue;
                    }
                    if let Some(cell) = cs.next() {
                        values.extend(links(&cell[1]).into_iter().map(|(href, _)| href).filter(
                            |href| {
                                selector["host"]
                                    .as_str()
                                    .map(|host| {
                                        url::Url::parse(href)
                                            .ok()
                                            .and_then(|u| u.host_str().map(str::to_string))
                                            .as_deref()
                                            == Some(host)
                                    })
                                    .unwrap_or(true)
                            },
                        ));
                    }
                }
                return Ok(values);
            }
            Err("unsupported HTML selector".into())
        }
        _ => Err("missing or unsupported evidence selector".into()),
    }
}

/// Re-check captured gold evidence without changing gold labels or snapshots.
pub fn drift_evidence<F: Fetch>(http: &F, cases: &[crate::benchmark::Case]) -> Vec<DriftResult> {
    let mut cache: BTreeMap<(String, String), Result<Response, String>> = BTreeMap::new();
    let mut results = Vec::new();
    for case in cases {
        for evidence in &case.evidence {
            let mut result = DriftResult {
                case_id: case.id.clone(),
                source: evidence.source.clone(),
                field: evidence.field.clone(),
                status: "unavailable".into(),
                expected_sha256: evidence.excerpt_sha256.clone(),
                comparison_kind: "unavailable".into(),
                expected_projection_sha256: None,
                observed_excerpts: vec![],
                observed_projection_sha256: vec![],
                detail: None,
            };
            let Some(selector) = evidence.selector.as_ref() else {
                result.detail = Some("no drift selector for this evidence".into());
                results.push(result);
                continue;
            };
            let accept = if selector["format"] == "json" {
                "application/vnd.api+json"
            } else {
                "text/html"
            };
            result.comparison_kind = if selector["format"] == "json" {
                "relation_identifier_type_and_direction"
            } else {
                "named_link"
            }
            .into();
            let key = (evidence.source.clone(), accept.to_string());
            let response = cache
                .entry(key)
                .or_insert_with(|| http.get(&evidence.source, accept));
            let observed = match response {
                Ok(response) if (200..300).contains(&response.status) => {
                    verify_source_identity(&evidence.source, &response.body)
                        .and_then(|_| selected_excerpts(&response.body, selector))
                }
                Ok(response) => Err(format!("HTTP {}", response.status)),
                Err(error) => Err(error.clone()),
            };
            match observed {
                Ok(mut excerpts) => {
                    excerpts.sort();
                    excerpts.dedup();
                    let expected = if selector["format"] == "json" {
                        serde_json::from_str(&evidence.excerpt)
                            .map_err(|e| e.to_string())
                            .and_then(|v| relation_excerpt(&v))
                    } else {
                        Ok(evidence.excerpt.clone())
                    };
                    match expected {
                        Ok(expected) => {
                            result.expected_projection_sha256 = Some(sha256(&expected));
                            result.status = if excerpts.contains(&expected) {
                                "unchanged"
                            } else {
                                "changed"
                            }
                            .into();
                            result.observed_excerpts = excerpts;
                            result.observed_projection_sha256 =
                                result.observed_excerpts.iter().map(|s| sha256(s)).collect();
                        }
                        Err(error) => {
                            result.detail = Some(format!("invalid captured excerpt: {error}"))
                        }
                    }
                }
                Err(error) => result.detail = Some(error),
            }
            results.push(result);
        }
    }
    results
}
