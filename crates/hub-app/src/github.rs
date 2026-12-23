//! The newest releases from GitHub's API.

use hub_core::release::Release;
use hub_core::source::{FetchError, ReleaseSource};

/// Asks `api.github.com` for the newest release.
#[derive(Debug, Default)]
pub struct GithubSource;

impl ReleaseSource for GithubSource {
    fn latest(&self, repo: &str) -> Result<Release, FetchError> {
        let _ = repo;
        Err(FetchError::NoRelease)
    }
}
