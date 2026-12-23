//! A GitHub release as the hub needs it.

/// One downloadable file of a release.
#[derive(Debug, Clone, PartialEq)]
pub struct Asset {
    /// File name.
    pub name: String,
    /// Download URL.
    pub url: String,
    /// SHA-256 in lowercase hex, from GitHub's `digest` field (`None` if GitHub gave none).
    pub sha256: Option<String>,
}

/// The version a release tag names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseVersion {
    /// Build number (`build-<n>`, `v<semver>-build.<n>`); compared when present.
    pub build: Option<u64>,
    /// Version without the `v` (`v<semver>…`).
    pub semver: Option<String>,
}

impl ReleaseVersion {
    /// Text for the card: "build 42", "v1.2.0 (build 42)" or "v1.2.0".
    pub fn label(&self) -> String {
        String::new()
    }
}

/// Reads a tag: `build-<n>`, `v<semver>` or `v<semver>-build.<n>`; anything else is `None`.
pub fn parse_tag(tag: &str) -> Option<ReleaseVersion> {
    let _ = tag;
    None
}

/// The newest release of an app.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    /// Version from the tag.
    pub version: ReleaseVersion,
    /// First line of the release notes.
    pub notes: String,
    /// Files.
    pub assets: Vec<Asset>,
}

impl Release {
    /// The asset called exactly `name`.
    pub fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }

    /// The first asset whose name matches `pattern`.
    pub fn find(&self, pattern: &crate::catalog::AssetPattern) -> Option<&Asset> {
        self.assets.iter().find(|a| pattern.matches(&a.name))
    }

    /// The checksum list, `SHA256SUMS` or `SHA256SUMS.txt`.
    pub fn sums_file(&self) -> Option<&Asset> {
        self.asset("SHA256SUMS")
            .or_else(|| self.asset("SHA256SUMS.txt"))
    }
}

/// Why a release answer could not be read.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ReleaseError {
    /// Not JSON, or a required field is missing.
    #[error("the release information could not be read")]
    BadJson,
    /// The tag carries no build number.
    #[error("the release tag {0:?} has no build number")]
    BadTag(String),
}

/// Reads the JSON of `GET /repos/<owner>/<repo>/releases/latest`.
pub fn parse_release(json: &str) -> Result<Release, ReleaseError> {
    let _ = json;
    Err(ReleaseError::BadJson)
}

/// The SHA-256 of `asset_name` in a checksum list (`<hex>  [*]name` lines), lowercase.
pub fn sha256_from_sums(sums: &str, asset_name: &str) -> Option<String> {
    let _ = (sums, asset_name);
    None
}

/// The checksum a download must have: GitHub's digest first, else the checksum list.
pub fn expected_sha256(asset: &Asset, sums: Option<&str>) -> Option<String> {
    let _ = (asset, sums);
    None
}
