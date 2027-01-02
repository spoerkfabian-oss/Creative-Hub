//! The text that is signed.

use std::fmt::Write;

use crate::{from_hex, to_hex};

/// First line of the text. A later form gets another number, which this version refuses.
const HEADER: &str = "creative-suite-release 1";

/// More files than any release of the suite has.
const MAX_FILES: usize = 200;

/// One file of a release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedFile {
    /// File name in the release.
    pub name: String,
    /// Size in bytes.
    pub size: u64,
    /// SHA-256 of the content.
    pub sha256: [u8; 32],
}

impl SignedFile {
    /// The checksum in lowercase hex.
    pub fn sha256_hex(&self) -> String {
        to_hex(&self.sha256)
    }
}

/// What the owner approves: these files are this build of this app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Statement {
    app: String,
    build: u64,
    files: Vec<SignedFile>,
}

/// Why something cannot be signed or read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StatementError {
    /// A name with other characters than letters, digits, `.`, `-` and `_`, with a dot first or
    /// last, or one that Windows keeps for devices.
    #[error("the name {0:?} is not allowed")]
    Name(String),
    /// Two files with names that Windows takes for the same.
    #[error("the file {0:?} is listed twice")]
    Twice(String),
    /// No files, or far too many.
    #[error("a release needs between 1 and {MAX_FILES} files")]
    Count,
    /// Not written by [`Statement::to_text`].
    #[error("the text is not in the known form")]
    Form,
}

impl Statement {
    /// Checks names and sorts the files.
    pub fn new(app: &str, build: u64, mut files: Vec<SignedFile>) -> Result<Self, StatementError> {
        let names = files.iter().map(|file| file.name.as_str());
        if let Some(bad) = names.chain([app]).find(|name| !is_name(name)) {
            return Err(StatementError::Name(bad.to_owned()));
        }
        if files.is_empty() || files.len() > MAX_FILES {
            return Err(StatementError::Count);
        }
        files.sort_by_cached_key(|file| file.name.to_ascii_lowercase());
        let twice = files
            .windows(2)
            .find(|pair| pair[0].name.eq_ignore_ascii_case(&pair[1].name));
        if let Some(pair) = twice {
            return Err(StatementError::Twice(pair[1].name.clone()));
        }
        Ok(Self {
            app: app.to_owned(),
            build,
            files,
        })
    }

    /// Key of the app, such as `creative-hub`.
    pub fn app(&self) -> &str {
        &self.app
    }

    /// Build number.
    pub fn build(&self) -> u64 {
        self.build
    }

    /// All files, by name.
    pub fn files(&self) -> &[SignedFile] {
        &self.files
    }

    /// The file called exactly `name`.
    pub fn file(&self, name: &str) -> Option<&SignedFile> {
        self.files.iter().find(|file| file.name == name)
    }

    /// The only spelling of this statement.
    pub fn to_text(&self) -> String {
        let mut text = format!("{HEADER}\napp {}\nbuild {}\n", self.app, self.build);
        for file in &self.files {
            // Writing to a string cannot fail.
            let _ = writeln!(
                text,
                "file {} {} {}",
                file.sha256_hex(),
                file.size,
                file.name
            );
        }
        text
    }

    /// Reads exactly what [`Statement::to_text`] writes and nothing else.
    pub fn parse(text: &str) -> Result<Self, StatementError> {
        let statement = Self::read(text).ok_or(StatementError::Form)??;
        if statement.to_text() == text {
            Ok(statement)
        } else {
            Err(StatementError::Form)
        }
    }

    fn read(text: &str) -> Option<Result<Self, StatementError>> {
        let mut lines = text.lines();
        if lines.next()? != HEADER {
            return None;
        }
        let app = lines.next()?.strip_prefix("app ")?;
        let build = lines.next()?.strip_prefix("build ")?.parse().ok()?;
        let files = lines
            .map(|line| {
                let mut parts = line.strip_prefix("file ")?.splitn(3, ' ');
                Some(SignedFile {
                    sha256: from_hex(parts.next()?)?.try_into().ok()?,
                    size: parts.next()?.parse().ok()?,
                    name: parts.next()?.to_owned(),
                })
            })
            .collect::<Option<_>>()?;
        Some(Self::new(app, build, files))
    }
}

/// Names that are safe as a file name on every system and cannot break the lines of the text.
fn is_name(name: &str) -> bool {
    // Windows drops a dot at the end, and takes these names for devices, whatever follows a dot.
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit());
    (1..=100).contains(&name.len())
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !device
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str) -> SignedFile {
        SignedFile {
            name: name.to_owned(),
            size: 7,
            sha256: [0xab; 32],
        }
    }

    /// Releases that are out must stay readable. Never change this text.
    #[test]
    fn the_form_stays_the_same() {
        let statement = Statement::new("creative-hub", 38, vec![file("b.zip"), file("A.deb")]);
        let hash = "ab".repeat(32);
        let expected = format!(
            "creative-suite-release 1\napp creative-hub\nbuild 38\n\
             file {hash} 7 A.deb\nfile {hash} 7 b.zip\n"
        );
        let statement = statement.unwrap();
        assert_eq!(statement.to_text(), expected);
        assert_eq!(Statement::parse(&expected), Ok(statement));
    }

    #[test]
    fn odd_names_are_refused() {
        for name in [
            "", ".", "..", "../a", "a/b", "a\\b", "a b", "a\nb", "ä", "C:", "a.exe.", "NUL",
            "con.txt", "Lpt1.zip", "COM0",
        ] {
            let result = Statement::new("app", 1, vec![file(name)]);
            assert_eq!(result, Err(StatementError::Name(name.to_owned())));
            assert!(Statement::new(name, 1, vec![file("a")]).is_err());
        }
        for name in ["COM", "COM10.zip", "null.txt", "a..b"] {
            assert!(Statement::new("app", 1, vec![file(name)]).is_ok());
        }
        let twice = Statement::new("app", 1, vec![file("a.EXE"), file("A.exe")]);
        assert!(matches!(twice, Err(StatementError::Twice(_))));
        assert_eq!(
            Statement::new("app", 1, Vec::new()),
            Err(StatementError::Count)
        );
    }

    #[test]
    fn there_is_only_one_spelling() {
        let text = Statement::new("app", 1, vec![file("a"), file("b")])
            .unwrap()
            .to_text();
        let (a, b) = (text.find("file ").unwrap(), text.rfind("file ").unwrap());
        let swapped = format!("{}{}{}", &text[..a], &text[b..], &text[a..b]);
        let others = [
            text.replace("build 1", "build 01"),
            text.replace("build 1", "build +1"),
            text.replace("ab", "AB"),
            text.replace('\n', "\r\n"),
            text.trim_end().to_owned(),
            format!("{text}\n"),
            format!("{text}note hello\n"),
            text.replace("release 1", "release 2"),
            swapped,
            String::new(),
        ];
        for other in others {
            assert_eq!(
                Statement::parse(&other),
                Err(StatementError::Form),
                "{other}"
            );
        }
    }
}
