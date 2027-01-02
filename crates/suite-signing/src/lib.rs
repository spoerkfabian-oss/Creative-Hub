//! Signed releases of the creative suite.
//!
//! The owner's computer signs a small text that names the app, the build and every file with its
//! size and SHA-256. Programs check this text before they use a download, so whoever takes over
//! the GitHub account still cannot publish an update.
//!
//! Every signature consists of two: Ed25519, proven for many years, and ML-DSA-65 (FIPS 204),
//! which also withstands quantum computers. **Both** must be right, so an error in one of the two
//! is not enough to forge a release. The format is described in `docs/SIGNING.md`.

mod key;
mod statement;

#[cfg(feature = "sign")]
pub use key::SecretKey;
pub use key::{KeyError, PublicKey};
pub use statement::{SignedFile, Statement, StatementError};

/// Name of the file in a release that holds the signed text and its signatures.
pub const FILE_NAME: &str = "SIGNED-RELEASE.txt";

/// Larger files are refused unread. A release with 20 files and three signatures needs 25 KB.
pub const MAX_LEN: usize = 256 * 1024;

/// Separates the signed text from the signatures.
const SIGNATURES: &str = "signatures\n";

/// Why a release is not accepted.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SignatureError {
    /// The file is too long, cut off or not in the known form.
    #[error("the signature file of the release is damaged")]
    Damaged,
    /// None of the trusted keys has signed the text, or it was changed afterwards.
    #[error("the release is not signed by the owner of the suite")]
    NotTrusted,
    /// Correctly signed, but for another app or build.
    #[error("the signature belongs to another app or build")]
    OtherRelease,
}

/// Checks the content of [`FILE_NAME`] and returns what was signed. One of the `trusted` keys is
/// enough. `app` and `build` are what the caller wants to install: an old or foreign release that
/// was signed once must not pass for it.
pub fn verify(
    content: &[u8],
    trusted: &[PublicKey],
    app: &str,
    build: u64,
) -> Result<Statement, SignatureError> {
    if content.len() > MAX_LEN {
        return Err(SignatureError::Damaged);
    }
    let content = std::str::from_utf8(content).map_err(|_| SignatureError::Damaged)?;
    let (text, signatures) = split(content).ok_or(SignatureError::Damaged)?;
    let signed = signatures.split('\n').any(|line| {
        line.split_once(' ').is_some_and(|(id, signature)| {
            let mut keys = trusted.iter().filter(|key| key.id() == id);
            keys.any(|key| key.has_signed(text.as_bytes(), signature))
        })
    });
    if !signed {
        return Err(SignatureError::NotTrusted);
    }
    // Only read now: nothing in an unsigned text deserves any trust.
    let statement = Statement::parse(text).map_err(|_| SignatureError::Damaged)?;
    if statement.app() != app || statement.build() != build {
        return Err(SignatureError::OtherRelease);
    }
    Ok(statement)
}

/// The content of [`FILE_NAME`] for `statement`, signed with `key`.
#[cfg(feature = "sign")]
pub fn sign(statement: &Statement, key: &SecretKey) -> String {
    let text = statement.to_text();
    let signature = key.sign(text.as_bytes());
    format!("{text}{SIGNATURES}{} {signature}\n", key.public().id())
}

/// The signed text with its last line break, and the lines with the signatures.
fn split(content: &str) -> Option<(&str, &str)> {
    let at = content.find(&format!("\n{SIGNATURES}"))? + 1;
    let (text, rest) = content.split_at(at);
    Some((text, rest.strip_prefix(SIGNATURES)?))
}

/// Lowercase hex.
fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Only lowercase hex, so that every value has exactly one spelling.
fn from_hex(text: &str) -> Option<Vec<u8>> {
    let digit = |b: u8| match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    };
    let (pairs, []) = text.as_bytes().as_chunks::<2>() else {
        return None;
    };
    pairs
        .iter()
        .map(|[high, low]| Some(digit(*high)? << 4 | digit(*low)?))
        .collect()
}
