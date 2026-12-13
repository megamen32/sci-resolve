use std::{
    cell::RefCell,
    process::Command,
    time::{Duration, Instant},
};
pub struct Response {
    pub status: u16,
    pub body: String,
}
pub trait Fetch {
    fn get(&self, url: &str, accept: &str) -> Result<Response, String>;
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
