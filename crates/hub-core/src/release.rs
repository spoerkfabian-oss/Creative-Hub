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
    /// Size in bytes (`None` if GitHub gave none).
    pub size: Option<u64>,
}

/// The version a release tag names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseVersion {
    /// Build number (`build-<n>`, `v<semver>-build.<n>`); compared when present.
    pub build: Option<u64>,
    /// Version without the `v` and without `-build.<n>`, e.g. `1.2.0` or `1.2.0-rc.1`.
    pub semver: Option<String>,
}

impl ReleaseVersion {
    /// Text for the card: "build 42", "v1.2.0 (build 42)" or "v1.2.0".
    pub fn label(&self) -> String {
        match (&self.semver, self.build) {
            (Some(v), Some(b)) => format!("v{v} (build {b})"),
            (Some(v), None) => format!("v{v}"),
            (None, Some(b)) => format!("build {b}"),
            (None, None) => "unknown version".to_owned(),
        }
    }
}

/// Reads a tag: `build-<n>`, `v<semver>` or `v<semver>-build.<n>`; anything else is `None`.
/// The version may have two or three numeric parts and a `-<prerelease>` (`v1.2`,
/// `v1.2.0-rc.1`); a trailing `-build.<n>` is taken as the build number.
pub fn parse_tag(tag: &str) -> Option<ReleaseVersion> {
    if let Some(n) = tag.strip_prefix("build-") {
        return Some(ReleaseVersion {
            build: Some(parse_number(n)?),
            semver: None,
        });
    }
    let rest = tag.strip_prefix('v')?;
    let (semver, build) = match rest.split_once("-build.") {
        Some((v, n)) => (v, Some(parse_number(n)?)),
        None => (rest, None),
    };
    is_version(semver).then(|| ReleaseVersion {
        build,
        semver: Some(semver.to_owned()),
    })
}

/// A plain decimal number (ASCII digits only, no sign, no spaces).
fn parse_number(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// `MAJOR.MINOR[.PATCH]` with numeric parts, optionally followed by `-<prerelease>`
/// (dot-separated, non-empty identifiers of ASCII letters, digits and `-`).
fn is_version(text: &str) -> bool {
    let (core, pre) = match text.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (text, None),
    };
    let parts: Vec<&str> = core.split('.').collect();
    let core_ok = matches!(parts.len(), 2 | 3) && parts.iter().all(|p| parse_number(p).is_some());
    let pre_ok = pre.is_none_or(|pre| {
        pre.split('.')
            .all(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
    });
    core_ok && pre_ok
}

/// A SHA-256 in hex (64 hex digits, any case), lowercased.
fn normalize_sha256(hex: &str) -> Option<String> {
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| hex.to_ascii_lowercase())
}

/// The newest release of an app.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    /// Version from the tag.
    pub version: ReleaseVersion,
    /// What is new, in plain lines (empty = the release does not say).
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
    /// The tag is not one of the known forms (`build-<n>`, `v<version>…`).
    #[error("the release tag {0:?} is not understood")]
    BadTag(String),
}

/// Reads the JSON of `GET /repos/<owner>/<repo>/releases/latest`; assets without a name or
/// download URL are left out.
pub fn parse_release(json: &str) -> Result<Release, ReleaseError> {
    let value: serde_json::Value = serde_json::from_str(json).map_err(|_| ReleaseError::BadJson)?;
    read_release(&value)
}

/// Reads the JSON of `GET /repos/<owner>/<repo>/releases`: the published releases with a build
/// number, newest first. Entries that cannot be read are left out.
pub fn parse_releases(json: &str) -> Result<Vec<Release>, ReleaseError> {
    let list: Vec<serde_json::Value> =
        serde_json::from_str(json).map_err(|_| ReleaseError::BadJson)?;
    let mut releases: Vec<Release> = list
        .iter()
        .filter(|r| r["draft"] != true && r["prerelease"] != true)
        .filter_map(|r| read_release(r).ok())
        .filter(|r| r.version.build.is_some())
        .collect();
    releases.sort_by_key(|r| std::cmp::Reverse(r.version.build));
    Ok(releases)
}

/// One release of GitHub's answer.
fn read_release(value: &serde_json::Value) -> Result<Release, ReleaseError> {
    let tag = value
        .get("tag_name")
        .and_then(|t| t.as_str())
        .ok_or(ReleaseError::BadJson)?;
    let version = parse_tag(tag).ok_or_else(|| ReleaseError::BadTag(tag.to_owned()))?;
    let notes = value
        .get("body")
        .and_then(|b| b.as_str())
        .map(news)
        .unwrap_or_default();
    let assets = match value.get("assets") {
        None | Some(serde_json::Value::Null) => Vec::new(),
        Some(serde_json::Value::Array(list)) => list.iter().filter_map(parse_asset).collect(),
        Some(_) => return Err(ReleaseError::BadJson),
    };
    Ok(Release {
        version,
        notes,
        assets,
    })
}

/// Most lines of news that are kept.
const MAX_NEWS_LINES: usize = 6;

/// Most characters of one line of news.
const MAX_NEWS_CHARS: usize = 240;

/// Starts of lines that tell the user nothing, most of them added by git and GitHub.
const NO_NEWS: [&str; 7] = [
    "Merge pull request ",
    "Merge branch ",
    "Co-Authored-By:",
    "Claude-Session:",
    "Built from ",
    // SysMon's releases always carry the same text.
    "For 64-bit Zorin OS",
    "---",
];

/// The part of a release's text that says what is new, without Markdown signs. A heading such
/// as "Downloads" ends it.
fn news(body: &str) -> String {
    let mut lines = Vec::new();
    for line in body.lines().map(str::trim) {
        let heading = line.starts_with('#');
        let text = line.trim_start_matches('#').trim_start();
        let end = ["downloads", "tests", "checksums", "installation"];
        if heading && end.contains(&text.to_lowercase().as_str()) {
            break;
        }
        // What the workflows write when there is no text.
        let only_build = text.strip_prefix("Build ").and_then(parse_number);
        if text.is_empty()
            || only_build.is_some()
            || NO_NEWS.iter().any(|start| text.starts_with(start))
        {
            continue;
        }
        if lines.len() == MAX_NEWS_LINES {
            lines.push("…".to_owned());
            break;
        }
        let text = text.replace("**", "").replace('`', "");
        let (point, text) = match text.strip_prefix("- ").or(text.strip_prefix("* ")) {
            Some(rest) => ("• ", rest),
            None => ("", text.as_str()),
        };
        let mut line = format!("{point}{}", without_commit_type(text));
        if let Some((end, _)) = line.char_indices().nth(MAX_NEWS_CHARS) {
            line.truncate(end);
            line.push('…');
        }
        lines.push(line);
    }
    lines.join("\n")
}

/// `text` without the start that commit messages have (`feat(core): `), in case the release
/// text is one.
fn without_commit_type(text: &str) -> &str {
    let Some((start, rest)) = text.split_once(": ") else {
        return text;
    };
    let kind = start.split('(').next().unwrap_or(start);
    match kind.trim_end_matches('!') {
        "feat" | "fix" | "perf" | "refactor" | "docs" | "test" | "chore" | "build" | "ci" => rest,
        _ => text,
    }
}

/// One entry of a release's `assets` list (`None` if name or URL is missing).
fn parse_asset(value: &serde_json::Value) -> Option<Asset> {
    let name = value.get("name")?.as_str()?.to_owned();
    let url = value.get("browser_download_url")?.as_str()?.to_owned();
    let sha256 = value
        .get("digest")
        .and_then(|d| d.as_str())
        .and_then(|d| d.strip_prefix("sha256:"))
        .and_then(normalize_sha256);
    let size = value.get("size").and_then(serde_json::Value::as_u64);
    Some(Asset {
        name,
        url,
        sha256,
        size,
    })
}

/// The SHA-256 of `asset_name` in a checksum list (`<hex>  [*]name` lines), lowercase.
pub fn sha256_from_sums(sums: &str, asset_name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let line = line.trim_end();
        let (hex, rest) = line.split_once(' ')?;
        let name = rest.strip_prefix(' ').or_else(|| rest.strip_prefix('*'))?;
        if name == asset_name {
            normalize_sha256(hex)
        } else {
            None
        }
    })
}

/// The checksum a download must have: GitHub's digest first, else the checksum list.
pub fn expected_sha256(asset: &Asset, sums: Option<&str>) -> Option<String> {
    asset
        .sha256
        .clone()
        .or_else(|| sums.and_then(|s| sha256_from_sums(s, &asset.name)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::AssetPattern;

    const MUSITON: &str = include_str!("../tests/fixtures/musiton-build-42.json");
    const NO_DIGEST: &str = include_str!("../tests/fixtures/no-digest.json");
    const BAD_TAG: &str = include_str!("../tests/fixtures/bad-tag.json");
    const BROKEN: &str = include_str!("../tests/fixtures/broken.json");
    const UNGINE_V: &str = include_str!("../tests/fixtures/ungine-v-tag.json");
    const UNGINE_SUMS: &str = include_str!("../tests/fixtures/ungine-SHA256SUMS.txt");
    const UNGINE_BUILD: &str = include_str!("../tests/fixtures/ungine-build.json");
    const SOUNDIFY: &str = include_str!("../tests/fixtures/soundify-build.json");

    const HEX: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn version(build: Option<u64>, semver: Option<&str>) -> ReleaseVersion {
        ReleaseVersion {
            build,
            semver: semver.map(str::to_owned),
        }
    }

    #[test]
    fn tag_forms() {
        assert_eq!(parse_tag("build-42"), Some(version(Some(42), None)));
        assert_eq!(parse_tag("v1.2.0"), Some(version(None, Some("1.2.0"))));
        assert_eq!(
            parse_tag("v1.3.0-build.57"),
            Some(version(Some(57), Some("1.3.0")))
        );
        assert_eq!(parse_tag("v1.2"), Some(version(None, Some("1.2"))));
        assert_eq!(
            parse_tag("v1.2.0-rc.1"),
            Some(version(None, Some("1.2.0-rc.1")))
        );
        assert_eq!(
            parse_tag("v1.2-beta-2"),
            Some(version(None, Some("1.2-beta-2")))
        );
        assert_eq!(
            parse_tag("v1.2.0-rc.1-build.9"),
            Some(version(Some(9), Some("1.2.0-rc.1")))
        );
    }

    #[test]
    fn bad_tags_are_none() {
        for tag in [
            "",
            "nightly",
            "build-",
            "build-x",
            "build--1",
            "build-4 2",
            "v",
            "v1",
            "1.2.0",
            "v1.2.0.1",
            "v1.x.0",
            "v1.2.0-",
            "v1.2.0-rc..1",
            "v1.2.0-rc_1",
            "v1.2.0 rc",
            "v1.2.0-build.",
            "v1.2.0-build.x",
            "build-99999999999999999999999",
        ] {
            assert_eq!(parse_tag(tag), None, "{tag:?}");
        }
    }

    #[test]
    fn labels() {
        assert_eq!(version(Some(42), None).label(), "build 42");
        assert_eq!(
            version(Some(42), Some("1.2.0")).label(),
            "v1.2.0 (build 42)"
        );
        assert_eq!(version(None, Some("1.2.0")).label(), "v1.2.0");
    }

    #[test]
    fn musiton_release() {
        let r = parse_release(MUSITON).unwrap();
        assert_eq!(r.version, version(Some(42), None));
        assert_eq!(r.notes, "Faster mixer and new reverb presets.\n• details");
        assert_eq!(r.assets.len(), 5);
        let setup = r.asset("Musiton-setup.exe").unwrap();
        assert_eq!(
            setup.url,
            "https://github.com/spoerkfabian-oss/Musiton/releases/download/build-42/Musiton-setup.exe"
        );
        let sha = setup.sha256.as_deref().unwrap();
        assert_eq!(sha.len(), 64);
        assert_eq!(sha, sha.to_ascii_lowercase());
        assert!(r.assets.iter().all(|a| a.sha256.is_some()));
        assert_eq!(r.sums_file(), None);
    }

    #[test]
    fn missing_or_null_digest_is_none() {
        let r = parse_release(NO_DIGEST).unwrap();
        assert_eq!(r.assets.len(), 2);
        assert!(r.assets.iter().all(|a| a.sha256.is_none()));
    }

    #[test]
    fn digest_of_other_algorithm_or_bad_length_is_none() {
        for digest in [
            format!("sha512:{HEX}"),
            "sha256:abc".to_owned(),
            HEX.to_owned(),
        ] {
            let json = format!(
                r#"{{"tag_name":"build-1","assets":[{{"name":"a","browser_download_url":"u","digest":"{digest}"}}]}}"#
            );
            assert_eq!(parse_release(&json).unwrap().assets[0].sha256, None);
        }
    }

    #[test]
    fn bad_tag_and_broken_json() {
        assert_eq!(
            parse_release(BAD_TAG),
            Err(ReleaseError::BadTag("nightly".to_owned()))
        );
        assert_eq!(parse_release(BROKEN), Err(ReleaseError::BadJson));
        assert_eq!(parse_release(""), Err(ReleaseError::BadJson));
        assert_eq!(parse_release("[]"), Err(ReleaseError::BadJson));
        assert_eq!(
            parse_release(r#"{"assets":[]}"#),
            Err(ReleaseError::BadJson)
        );
        assert_eq!(
            parse_release(r#"{"tag_name":"build-1","assets":{}}"#),
            Err(ReleaseError::BadJson)
        );
    }

    #[test]
    fn assets_without_name_or_url_are_skipped() {
        let r = parse_release(
            r#"{"tag_name":"build-1","assets":[{"name":"a"},{"browser_download_url":"u"},7,{"name":"b","browser_download_url":"u"}]}"#,
        )
        .unwrap();
        assert_eq!(r.assets.len(), 1);
        assert_eq!(r.assets[0].name, "b");
    }

    #[test]
    fn news_are_plain_lines() {
        let body = "Merge pull request #5 from x/y\n\nfeat(app)!: **Pitch** per `note`\n- Slides\n\
                    Note: ends in time\n\nCo-Authored-By: X\n## Downloads\nnot this";
        let plain = "Pitch per note\n• Slides\nNote: ends in time";
        assert_eq!(news(body), plain);
        assert_eq!(news("Merge pull request #5 from x/y"), "");
        assert_eq!(news("Build 7"), "");
        assert_eq!(news("Build the piano roll"), "Build the piano roll");
        // Long texts are cut, also between characters of several bytes.
        assert_eq!(news(&"ü\n".repeat(50)).lines().count(), MAX_NEWS_LINES + 1);
        assert_eq!(news(&"ü".repeat(999)).chars().count(), MAX_NEWS_CHARS + 1);
    }

    #[test]
    fn notes_skip_empty_lines() {
        let r = parse_release(r#"{"tag_name":"build-1","body":"\r\n  \n  First line \r\nSecond"}"#)
            .unwrap();
        assert_eq!(r.notes, "First line\nSecond");
        let r = parse_release(r#"{"tag_name":"build-1","body":" \n "}"#).unwrap();
        assert_eq!(r.notes, "");
    }

    #[test]
    fn a_list_holds_the_published_builds_newest_first() {
        let list = parse_releases(include_str!("../tests/fixtures/musiton-releases.json"));
        let builds = |r: &Release| r.version.build;
        let list: Vec<_> = list.unwrap().iter().filter_map(builds).collect();
        assert_eq!(list, [42, 41, 40]);
        assert_eq!(parse_releases("{}"), Err(ReleaseError::BadJson));
        assert_eq!(parse_releases("[7]"), Ok(Vec::new()));
    }

    #[test]
    fn bad_tag_message() {
        assert_eq!(
            ReleaseError::BadTag("nightly".to_owned()).to_string(),
            "the release tag \"nightly\" is not understood"
        );
    }

    #[test]
    fn missing_body_and_assets_are_empty() {
        let r = parse_release(r#"{"tag_name":"build-3"}"#).unwrap();
        assert_eq!(r.notes, "");
        assert!(r.assets.is_empty());
        let r = parse_release(SOUNDIFY).unwrap();
        assert_eq!(r.version, version(Some(7), None));
        assert_eq!(r.notes, "");
        assert_eq!(r.assets.len(), 3);
    }

    #[test]
    fn ungine_releases() {
        let r = parse_release(UNGINE_V).unwrap();
        assert_eq!(r.version, version(None, Some("1.2.0")));
        assert_eq!(r.version.label(), "v1.2.0");
        assert_eq!(
            r.sums_file().map(|a| a.name.as_str()),
            Some("SHA256SUMS.txt")
        );
        let setup = r
            .find(&AssetPattern {
                prefix: "Ungine-",
                suffix: "-windows-x64.exe",
            })
            .unwrap();
        assert_eq!(setup.name, "Ungine-1.2.0-windows-x64.exe");
        assert_eq!(setup.sha256, None);
        let expected = expected_sha256(setup, Some(UNGINE_SUMS)).unwrap();
        assert_eq!(expected.len(), 64);
        assert_eq!(expected_sha256(setup, None), None);

        let r = parse_release(UNGINE_BUILD).unwrap();
        assert_eq!(r.version.label(), "v1.3.0 (build 57)");
    }

    #[test]
    fn sums_lines() {
        let upper = HEX.to_ascii_uppercase();
        let sums = format!("{HEX}  a.zip\r\n{upper} *b.exe\r\n{HEX}  c d.deb\n");
        assert_eq!(sha256_from_sums(&sums, "a.zip").as_deref(), Some(HEX));
        assert_eq!(sha256_from_sums(&sums, "b.exe").as_deref(), Some(HEX));
        assert_eq!(sha256_from_sums(&sums, "c d.deb").as_deref(), Some(HEX));
        assert_eq!(sha256_from_sums(&sums, "missing"), None);
        assert_eq!(sha256_from_sums(&sums, "a"), None);
        assert_eq!(sha256_from_sums("abc  a.zip\n", "a.zip"), None);
        assert_eq!(sha256_from_sums(&format!("{HEX}a  a.zip"), "a.zip"), None);
        let not_hex = "g".repeat(64);
        assert_eq!(
            sha256_from_sums(&format!("{not_hex}  a.zip"), "a.zip"),
            None
        );
        assert_eq!(sha256_from_sums("", "a.zip"), None);
    }

    #[test]
    fn digest_wins_over_sums() {
        let other = "f".repeat(64);
        let asset = Asset {
            name: "a.zip".to_owned(),
            url: "u".to_owned(),
            sha256: Some(HEX.to_owned()),
            size: Some(43_000_000),
        };
        let sums = format!("{other}  a.zip\n");
        assert_eq!(expected_sha256(&asset, Some(&sums)).as_deref(), Some(HEX));
        let asset = Asset {
            sha256: None,
            ..asset
        };
        assert_eq!(
            expected_sha256(&asset, Some(&sums)).as_deref(),
            Some(other.as_str())
        );
    }
}
