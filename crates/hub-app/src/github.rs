//! The newest releases from GitHub's API.

use std::time::Duration;

use hub_core::release::{parse_release, parse_releases, Release};
use hub_core::source::{FetchError, ReleaseSource};

/// How long one request may take in all.
const TIMEOUT: Duration = Duration::from_secs(10);

/// Asks `api.github.com` for the newest release.
#[derive(Debug)]
pub struct GithubSource {
    /// One agent for all requests, so connections are reused.
    agent: ureq::Agent,
}

impl Default for GithubSource {
    fn default() -> Self {
        let agent = ureq::Agent::config_builder()
            // Also after a redirect: the answer holds the checksums of the downloads.
            .https_only(true)
            .timeout_global(Some(TIMEOUT))
            .http_status_as_error(false)
            .user_agent("creative-hub")
            .build()
            .into();
        GithubSource { agent }
    }
}

impl ReleaseSource for GithubSource {
    fn latest(&self, repo: &str) -> Result<Release, FetchError> {
        Ok(parse_release(&self.ask(repo, "releases/latest")?)?)
    }

    fn all(&self, repo: &str) -> Result<Vec<Release>, FetchError> {
        Ok(parse_releases(&self.ask(repo, "releases?per_page=30")?)?)
    }
}

impl GithubSource {
    /// The body of GitHub's answer to `question` about `repo`.
    fn ask(&self, repo: &str, question: &str) -> Result<String, FetchError> {
        let response = self
            .agent
            .get(format!("https://api.github.com/repos/{repo}/{question}"))
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .call()
            .map_err(|e| FetchError::Offline(e.to_string()))?;
        let status = response.status().as_u16();
        let remaining = response
            .headers()
            .get("x-ratelimit-remaining")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        check(status, remaining.as_deref())?;
        response
            .into_body()
            .read_to_string()
            .map_err(|e| FetchError::Offline(e.to_string()))
    }
}

/// What an HTTP answer means, from its status and its `x-ratelimit-remaining` header.
/// A 403 is the request limit only when no requests remain; otherwise GitHub refused for
/// another reason.
fn check(status: u16, ratelimit_remaining: Option<&str>) -> Result<(), FetchError> {
    match status {
        200..=299 => Ok(()),
        404 => Err(FetchError::NoRelease),
        429 => Err(FetchError::RateLimited),
        403 if ratelimit_remaining.map(str::trim) == Some("0") => Err(FetchError::RateLimited),
        _ => Err(FetchError::Offline(format!(
            "GitHub answered with status {status}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_asked_without_encryption() {
        let source = GithubSource::default();
        let asked = source.agent.get("http://localhost:1/").call();
        assert!(matches!(asked, Err(ureq::Error::RequireHttpsOnly(_))));
    }

    #[test]
    fn statuses_map_to_plain_errors() {
        assert_eq!(check(200, Some("0")), Ok(()));
        assert_eq!(check(404, None), Err(FetchError::NoRelease));
        assert_eq!(check(429, None), Err(FetchError::RateLimited));
        assert!(matches!(check(500, None), Err(FetchError::Offline(_))));
        assert!(matches!(check(301, None), Err(FetchError::Offline(_))));
    }

    #[test]
    fn a_403_is_the_rate_limit_only_when_no_requests_remain() {
        assert_eq!(check(403, Some("0")), Err(FetchError::RateLimited));
        let refused = Err(FetchError::Offline(
            "GitHub answered with status 403".to_owned(),
        ));
        assert_eq!(check(403, Some("59")), refused);
        assert_eq!(check(403, None), refused);
    }
}
