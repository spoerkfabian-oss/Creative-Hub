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
    /// All builds of `repo` that are still offered, newest first.
    fn all(&self, repo: &str) -> Result<Vec<Release>, FetchError>;
}

/// A source with fixed answers, for tests and the demo.
#[derive(Debug, Clone, Default)]
pub struct MockSource {
    answers: HashMap<String, Result<String, FetchError>>,
    lists: HashMap<String, String>,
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

    /// Answers the question for all builds of `repo` with this JSON.
    pub fn with_list(mut self, repo: &str, json: &str) -> Self {
        self.lists.insert(repo.to_owned(), json.to_owned());
        self
    }

    /// Answers `repo` with this error.
    pub fn with_error(mut self, repo: &str, error: FetchError) -> Self {
        self.answers.insert(repo.to_owned(), Err(error));
        self
    }

    /// Stored answers for all apps and the hub itself (from `tests/fixtures/`): Musiton `build-42`, Ungine
    /// `v1.2.0` (no build number), Ambiton `build-12`, Soundify `build-7`, Vaultiton `build-12`; Timesaver,
    /// Knowlify and SysMon answer "no release yet".
    pub fn demo() -> Self {
        Self::new()
            .with_json(
                "spoerkfabian-oss/Musiton",
                include_str!("../tests/fixtures/musiton-build-42.json"),
            )
            .with_list(
                "spoerkfabian-oss/Musiton",
                include_str!("../tests/fixtures/musiton-releases.json"),
            )
            .with_json(
                "spoerkfabian-oss/Ungine",
                include_str!("../tests/fixtures/ungine-v-tag.json"),
            )
            .with_json(
                "spoerkfabian-oss/Ambiton",
                include_str!("../tests/fixtures/ambiton-build.json"),
            )
            .with_json(
                "spoerkfabian-oss/Soundify",
                include_str!("../tests/fixtures/soundify-build.json"),
            )
            .with_json(
                "spoerkfabian-oss/Vaultiton",
                include_str!("../tests/fixtures/vaultiton-build.json"),
            )
            .with_json(
                "spoerkfabian-oss/Creative-Hub",
                include_str!("../tests/fixtures/creative-hub-build.json"),
            )
            .with_error("spoerkfabian-oss/Timesaver", FetchError::NoRelease)
            .with_error("spoerkfabian-oss/Knowlify", FetchError::NoRelease)
            .with_error("spoerkfabian-oss/SysMon", FetchError::NoRelease)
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

    fn all(&self, repo: &str) -> Result<Vec<Release>, FetchError> {
        match self.lists.get(repo) {
            Some(json) => Ok(crate::release::parse_releases(json)?),
            None => self.latest(repo).map(|r| vec![r]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{app, catalog, AppId};

    fn build_of(source: &MockSource, id: AppId) -> Result<Option<u64>, FetchError> {
        source
            .latest(app(id).unwrap().repo)
            .map(|r| r.version.build)
    }

    #[test]
    fn demo_answers_every_app() {
        let demo = MockSource::demo();
        assert_eq!(build_of(&demo, AppId::Musiton), Ok(Some(42)));
        assert_eq!(build_of(&demo, AppId::Ungine), Ok(None));
        assert_eq!(build_of(&demo, AppId::Ambiton), Ok(Some(12)));
        assert_eq!(build_of(&demo, AppId::Soundify), Ok(Some(7)));
        assert_eq!(build_of(&demo, AppId::Vaultiton), Ok(Some(12)));
        assert_eq!(
            build_of(&demo, AppId::Timesaver),
            Err(FetchError::NoRelease)
        );
        for a in catalog() {
            assert!(demo.answers.contains_key(a.repo), "{}", a.name);
        }
    }

    #[test]
    fn mock_answers() {
        let source = MockSource::new()
            .with_json("a/b", include_str!("../tests/fixtures/broken.json"))
            .with_json("a/c", include_str!("../tests/fixtures/bad-tag.json"))
            .with_error("a/d", FetchError::RateLimited)
            .with_error("a/e", FetchError::Offline("no network".to_owned()));
        assert_eq!(
            source.latest("a/b"),
            Err(FetchError::BadAnswer(ReleaseError::BadJson))
        );
        assert_eq!(
            source.latest("a/c"),
            Err(FetchError::BadAnswer(ReleaseError::BadTag(
                "nightly".to_owned()
            )))
        );
        assert_eq!(source.latest("a/d"), Err(FetchError::RateLimited));
        assert_eq!(
            source.latest("a/e"),
            Err(FetchError::Offline("no network".to_owned()))
        );
        assert_eq!(source.latest("a/unknown"), Err(FetchError::NoRelease));
    }
}
