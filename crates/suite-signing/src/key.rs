//! Keys: always a pair of Ed25519 and ML-DSA-65.

use ed25519_dalek as ed;
use ml_dsa::{EncodedVerifyingKey, MlDsa65};
use sha2::{Digest, Sha256};
#[cfg(feature = "sign")]
use zeroize::{Zeroize, Zeroizing};

use crate::{from_hex, to_hex};

/// Keeps signatures of releases apart from anything else that is ever signed with these keys.
const PURPOSE: &[u8] = b"creative-suite-release";

const ED_KEY: usize = 32;
const ED_SIGNATURE: usize = 64;

/// A key could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("this is not a key of the suite")]
pub struct KeyError;

/// The public half, which every program of the suite carries inside.
#[derive(Debug, Clone)]
pub struct PublicKey {
    id: String,
    classic: ed::VerifyingKey,
    quantum: ml_dsa::VerifyingKey<MlDsa65>,
}

impl PublicKey {
    /// Reads what [`PublicKey::to_text`] has written.
    pub fn parse(text: &str) -> Result<Self, KeyError> {
        let bytes = from_hex(text.trim()).ok_or(KeyError)?;
        let (classic, quantum) = bytes.split_first_chunk::<ED_KEY>().ok_or(KeyError)?;
        let classic = ed::VerifyingKey::from_bytes(classic).map_err(|_| KeyError)?;
        // Weak keys accept signatures that nobody has made.
        if classic.is_weak() {
            return Err(KeyError);
        }
        let quantum = EncodedVerifyingKey::<MlDsa65>::try_from(quantum).map_err(|_| KeyError)?;
        Ok(Self {
            id: id(&bytes),
            classic,
            quantum: ml_dsa::VerifyingKey::decode(&quantum),
        })
    }

    /// Both keys as one line of hex.
    pub fn to_text(&self) -> String {
        to_hex(self.classic.as_bytes()) + &to_hex(&self.quantum.encode())
    }

    /// Short name of the key, made from its content.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Whether `signature` (hex) holds a right signature of **both** kinds for `text`.
    pub(crate) fn has_signed(&self, text: &[u8], signature: &str) -> bool {
        let check = || {
            let bytes = from_hex(signature)?;
            let (classic, quantum) = bytes.split_first_chunk::<ED_SIGNATURE>()?;
            let quantum = ml_dsa::Signature::<MlDsa65>::try_from(quantum).ok()?;
            let classic = ed::Signature::from_bytes(classic);
            self.classic
                .verify_strict(&with_purpose(text), &classic)
                .ok()?;
            Some(self.quantum.verify_with_context(text, PURPOSE, &quantum))
        };
        check().unwrap_or(false)
    }
}

/// The first 16 hex digits of the SHA-256 of both public keys.
fn id(key: &[u8]) -> String {
    to_hex(&Sha256::digest(key)[..8])
}

/// Ed25519 has no place for the purpose, so it stands in front of the text.
fn with_purpose(text: &[u8]) -> Vec<u8> {
    [PURPOSE, b"\0", text].concat()
}

/// The secret half. It never leaves the owner's device unprotected.
#[cfg(feature = "sign")]
pub struct SecretKey {
    classic: ed::SigningKey,
    quantum: ml_dsa::SigningKey<MlDsa65>,
}

#[cfg(feature = "sign")]
impl SecretKey {
    /// Length of [`SecretKey::from_seed`]'s seed.
    pub const SEED: usize = 64;

    /// A new key from the random numbers of the system, with the seed to store.
    pub fn generate() -> Result<(Zeroizing<[u8; Self::SEED]>, Self), getrandom::Error> {
        let mut seed = Zeroizing::new([0; Self::SEED]);
        getrandom::fill(seed.as_mut_slice())?;
        let key = Self::from_seed(&seed);
        Ok((seed, key))
    }

    /// The key that belongs to a seed: 32 random bytes for each of the two kinds.
    pub fn from_seed(seed: &[u8; Self::SEED]) -> Self {
        let mut classic = Zeroizing::new([0; 32]);
        let mut quantum = ml_dsa::Seed::default();
        classic.copy_from_slice(&seed[..32]);
        quantum.copy_from_slice(&seed[32..]);
        let key = Self {
            classic: ed::SigningKey::from_bytes(&classic),
            quantum: ml_dsa::SigningKey::from_seed(&quantum),
        };
        quantum.as_mut_slice().zeroize();
        key
    }

    /// The public half.
    pub fn public(&self) -> PublicKey {
        let classic = self.classic.verifying_key();
        let quantum = self.quantum.expanded_key().verifying_key();
        let bytes = [classic.as_bytes().as_slice(), &quantum.encode()].concat();
        PublicKey {
            id: id(&bytes),
            classic,
            quantum,
        }
    }

    /// Both signatures of `text` in hex.
    pub(crate) fn sign(&self, text: &[u8]) -> String {
        use ed25519_dalek::Signer;
        let classic = self.classic.sign(&with_purpose(text));
        let quantum = self.quantum.expanded_key();
        let quantum = quantum
            .sign_deterministic(text, PURPOSE)
            .expect("only fails for a purpose above 255 bytes");
        to_hex(&classic.to_bytes()) + &to_hex(&quantum.encode())
    }
}
