use percent_encoding::percent_decode_str;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::{fmt, sync::OnceLock};
use url::Url;

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Id {
    Github(String),
    Doi(String),
    Arxiv(String),
}

fn doi_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)^10\.[0-9]{4,9}/[^\s]+$").unwrap())
}
fn arxiv_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(?:[0-9]{4}\.[0-9]{4,5}|[a-zA-Z][a-zA-Z0-9.-]*/[0-9]{7})(?:v[1-9][0-9]*)?$")
            .unwrap()
    })
}
fn repo_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$").unwrap())
}

impl Id {
    pub fn parse(raw: &str) -> Option<Self> {
        let s = raw.trim();
        let lower = s.to_ascii_lowercase();
        if let Some(v) = lower.strip_prefix("doi:") {
            return Self::doi(v);
        }
        if lower.starts_with("arxiv:") {
            return Self::arxiv(&s[6..]);
        }
        if lower.starts_with("github:") {
            return Self::github(&s[7..]);
        }
        if let Some(id) = Self::doi(s).or_else(|| Self::arxiv(s)) {
            return Some(id);
        }
        let url = Url::parse(s)
            .or_else(|_| Url::parse(&format!("https://{s}")))
            .ok()?;
        if !matches!(url.scheme(), "http" | "https")
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return None;
        }
        let path = percent_decode_str(url.path()).decode_utf8().ok()?;
        let path = path.trim_matches('/');
        match url.host_str()? {
            "github.com" | "www.github.com" => Self::github(path),
            "doi.org" | "dx.doi.org" => Self::doi(path),
            "arxiv.org" | "www.arxiv.org" | "export.arxiv.org" => {
                let v = path
                    .strip_prefix("abs/")
                    .or_else(|| path.strip_prefix("pdf/"))?;
                Self::arxiv(v.strip_suffix(".pdf").unwrap_or(v))
            }
            _ => None,
        }
    }
    pub fn github(s: &str) -> Option<Self> {
        let s = s.trim().trim_end_matches('/');
        let s = s.strip_suffix(".git").unwrap_or(s);
        if !repo_re().is_match(s) || s.split('/').any(|p| matches!(p, "." | "..")) {
            return None;
        }
        Some(Self::Github(s.to_ascii_lowercase()))
    }
    pub fn doi(s: &str) -> Option<Self> {
        let s = s.trim();
        doi_re()
            .is_match(s)
            .then(|| Self::Doi(s.to_ascii_lowercase()))
    }
    pub fn arxiv(s: &str) -> Option<Self> {
        let s = s.trim();
        arxiv_re().is_match(s).then(|| Self::Arxiv(s.to_string()))
    }
    pub fn arxiv_base(&self) -> Option<Self> {
        match self {
            Self::Arxiv(s) => {
                let base = s
                    .rsplit_once('v')
                    .filter(|(_, v)| !v.is_empty() && v.bytes().all(|c| c.is_ascii_digit()))
                    .map(|(b, _)| b)
                    .unwrap_or(s);
                Some(Self::Arxiv(base.to_string()))
            }
            _ => None,
        }
    }
}
impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Github(s) => write!(f, "https://github.com/{s}"),
            Self::Doi(s) => write!(f, "https://doi.org/{s}"),
            Self::Arxiv(s) => write!(f, "arXiv:{s}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalize() {
        assert_eq!(
            Id::parse("https://github.com/SamTools/SamTools.git"),
            Id::github("samtools/samtools")
        );
        assert_eq!(
            Id::parse("https://doi.org/10.48550/arXiv.1706.03762"),
            Id::doi("10.48550/arxiv.1706.03762")
        );
        assert_eq!(
            Id::parse("https://arxiv.org/pdf/hep-th/9901001v2.pdf"),
            Id::arxiv("hep-th/9901001v2")
        );
        assert_eq!(
            Id::arxiv("1706.03762v7").unwrap().arxiv_base(),
            Id::arxiv("1706.03762")
        );
        assert_ne!(Id::arxiv("1706.03762v7"), Id::arxiv("1706.03762"));
        assert!(Id::parse("https://github.com/a/b/commit/abc").is_none());
        assert!(Id::parse("https://github.com.evil.example/a/b").is_none());
        assert!(Id::parse("https://user:pass@github.com/a/b").is_none());
    }
}
