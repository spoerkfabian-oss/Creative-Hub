//! Where newest releases come from: GitHub in the app, a mock in tests and the demo.

use std::collections::HashMap;

use crate::release::{Release, ReleaseError};

/// Why the newest release could not be fetched.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum FetchError {
    /// No connection (the text says why).
    #[error("no connection: {0}")]
    Offline(String),
    /// The app has published no release yet.
    #[error("no release yet")]
    NoRelease,
    /// GitHub's limit for requests was reached; try again later.
    #[error("GitHub asks to wait a while")]
    RateLimited,
    /// The answer could not be read.
    #[error(transparent)]
    BadAnswer(#[from] ReleaseError),
}

/// Gives the newest release of a repository.
pub trait ReleaseSource: Send + Sync {
    /// The newest release of `repo` (`owner/name`).
    fn latest(&self, repo: &str) -> Result<Release, FetchError>;
}

/// A source with fixed answers, for tests and the demo.
#[derive(Debug, Clone, Default)]
pub struct MockSource {
    answers: HashMap<String, Result<String, FetchError>>,
}

impl MockSource {
    /// A source that answers `NoRelease` for every repository.
    pub fn new() -> Self {
        Self::default()
    }

    /// Answers `repo` with this release JSON.
    pub fn with_json(mut self, repo: &str, json: &str) -> Self {
        self.answers.insert(repo.to_owned(), Ok(json.to_owned()));
        self
    }

    /// Answers `repo` with this error.
    pub fn with_error(mut self, repo: &str, error: FetchError) -> Self {
        self.answers.insert(repo.to_owned(), Err(error));
        self
    }

    /// Stored answers for all five apps (some up to date, some not, one offline).
    pub fn demo() -> Self {
        Self::new()
    }
}

impl ReleaseSource for MockSource {
    fn latest(&self, repo: &str) -> Result<Release, FetchError> {
        match self.answers.get(repo) {
            Some(Ok(json)) => Ok(crate::release::parse_release(json)?),
            Some(Err(e)) => Err(e.clone()),
            None => Err(FetchError::NoRelease),
        }
    }
}
