//! The newest releases from GitHub's API.

use std::time::Duration;

use hub_core::release::{parse_release, Release};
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
        let response = self
            .agent
            .get(format!(
                "https://api.github.com/repos/{repo}/releases/latest"
            ))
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
        let body = if (200..300).contains(&status) {
            response
                .into_body()
                .read_to_string()
                .map_err(|e| FetchError::Offline(e.to_string()))?
        } else {
            String::new()
        };
        answer(status, remaining.as_deref(), &body)
    }
}

/// What an HTTP answer means, from its status, its `x-ratelimit-remaining` header and its body.
/// A 403 is the request limit only when no requests remain; otherwise GitHub refused for
/// another reason.
fn answer(
    status: u16,
    ratelimit_remaining: Option<&str>,
    body: &str,
) -> Result<Release, FetchError> {
    match status {
        200..=299 => Ok(parse_release(body)?),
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
    use hub_core::release::ReleaseError;

    use super::*;

    #[test]
    fn statuses_map_to_plain_errors() {
        assert_eq!(answer(404, None, ""), Err(FetchError::NoRelease));
        assert_eq!(answer(429, None, ""), Err(FetchError::RateLimited));
        assert!(matches!(answer(500, None, ""), Err(FetchError::Offline(_))));
        assert!(matches!(answer(301, None, ""), Err(FetchError::Offline(_))));
    }

    #[test]
    fn a_403_is_the_rate_limit_only_when_no_requests_remain() {
        assert_eq!(answer(403, Some("0"), ""), Err(FetchError::RateLimited));
        let refused = Err(FetchError::Offline(
            "GitHub answered with status 403".to_owned(),
        ));
        assert_eq!(answer(403, Some("59"), ""), refused);
        assert_eq!(answer(403, None, ""), refused);
    }

    #[test]
    fn a_damaged_body_is_a_bad_answer() {
        assert_eq!(
            answer(200, Some("59"), "not json"),
            Err(FetchError::BadAnswer(ReleaseError::BadJson))
        );
    }
}
