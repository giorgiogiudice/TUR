// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! What node keys and site keys have in common: an Ed25519 key pair and the
//! file its seed is kept in.
//!
//! The two are different types outside this module, so that a site is never
//! taken for a node.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;

use ring::signature::{ED25519, Ed25519KeyPair, KeyPair, UnparsedPublicKey};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use zeroize::Zeroize;

use crate::SCHEMA_VERSION;
use crate::codes::{NetworkCode, NetworkError};
use crate::encoding::{base32_decode, base32_encode, hex_decode_array, hex_encode};
use crate::files::{FILE_MODE, create_private_directory, place};

/// The most that is read of a key file. A valid one is far smaller.
const KEY_FILE_LIMIT: u64 = 4096;

/// An Ed25519 public key, of a node or of a site. Its text form is 52
/// characters of lowercase base32.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct PublicKey([u8; 32]);

impl PublicKey {
    pub(crate) fn from_bytes(bytes: [u8; 32]) -> PublicKey {
        PublicKey(bytes)
    }

    pub(crate) fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    pub(crate) fn from_text(text: &str) -> Option<PublicKey> {
        let bytes = base32_decode(text)?;
        <[u8; 32]>::try_from(bytes).ok().map(PublicKey)
    }

    /// Whether `signature` is the signature of `message` by this key.
    pub(crate) fn verifies(&self, message: &[u8], signature: &[u8; 64]) -> bool {
        UnparsedPublicKey::new(&ED25519, self.0)
            .verify(message, signature)
            .is_ok()
    }
}

impl fmt::Display for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&base32_encode(&self.0))
    }
}

impl fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PublicKey({self})")
    }
}

impl Serialize for PublicKey {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for PublicKey {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<PublicKey, D::Error> {
        let text = String::deserialize(deserializer)?;
        PublicKey::from_text(&text).ok_or_else(|| serde::de::Error::custom("not a public key"))
    }
}

/// An Ed25519 key pair. Cleared from memory on drop.
pub(crate) struct SigningKey {
    seed: [u8; 32],
    public: PublicKey,
}

impl SigningKey {
    /// The key pair with this seed. Never panics: every 32 bytes are a seed.
    pub(crate) fn from_seed(seed: [u8; 32]) -> SigningKey {
        let mut public = [0u8; 32];
        public.copy_from_slice(key_pair(&seed).public_key().as_ref());
        SigningKey {
            seed,
            public: PublicKey(public),
        }
    }

    pub(crate) fn public(&self) -> &PublicKey {
        &self.public
    }

    pub(crate) fn sign(&self, message: &[u8]) -> [u8; 64] {
        let mut signature = [0u8; 64];
        signature.copy_from_slice(key_pair(&self.seed).sign(message).as_ref());
        signature
    }

    /// Lets something be derived from the seed, for which a decision record
    /// is needed (ADR-0032). The seed itself goes nowhere.
    pub(crate) fn with_seed<T>(&self, derive: impl FnOnce(&[u8; 32]) -> T) -> T {
        derive(&self.seed)
    }
}

impl Drop for SigningKey {
    fn drop(&mut self) {
        self.seed.zeroize();
    }
}

fn key_pair(seed: &[u8; 32]) -> Ed25519KeyPair {
    // The one reason for this call to fail is a seed of another length.
    Ed25519KeyPair::from_seed_unchecked(seed).expect("a seed of 32 bytes is accepted")
}

/// The `kind` of a key file, and the codes for what can be wrong with one.
pub(crate) struct KeyKind {
    pub(crate) kind: &'static str,
    pub(crate) missing: NetworkCode,
    pub(crate) exists: NetworkCode,
    pub(crate) permissions: NetworkCode,
    pub(crate) format: NetworkCode,
    pub(crate) seed: NetworkCode,
    /// Whether such a file may say that its key is that of a sealed site.
    pub(crate) can_be_sealed: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyFile {
    schema_version: u32,
    kind: String,
    seed: String,
    /// The key is that of a sealed site. Left out if it is not.
    #[serde(default, skip_serializing_if = "is_false")]
    sealed: bool,
}

/// The form `skip_serializing_if` asks for.
fn is_false(value: &bool) -> bool {
    !*value
}

impl Drop for KeyFile {
    fn drop(&mut self) {
        self.seed.zeroize();
    }
}

/// Writes a key to a new file with mode 0600. A key is never replaced. `sealed`
/// says that it is the key of a sealed site.
pub(crate) fn write_new_key(
    path: &Path,
    key: &SigningKey,
    sealed: bool,
    kind: &KeyKind,
) -> Result<(), NetworkError> {
    if let Some(directory) = path.parent() {
        create_private_directory(directory)?;
    }
    let document = KeyFile {
        schema_version: SCHEMA_VERSION,
        kind: kind.kind.to_owned(),
        seed: hex_encode(&key.seed),
        sealed,
    };
    let mut text = serde_json::to_string(&document).map_err(|error| {
        NetworkError::new(
            NetworkCode::StateUnwritable,
            format!("cannot write the key as JSON{}", place(&error)),
        )
    })?;
    text.push('\n');
    let result = write_key_text(path, &text, kind);
    text.zeroize();
    result
}

fn write_key_text(path: &Path, text: &str, kind: &KeyKind) -> Result<(), NetworkError> {
    let opened = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(FILE_MODE)
        .open(path);
    let mut file = match opened {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            return Err(NetworkError::new(
                kind.exists,
                format!("{} exists", path.display()),
            ));
        }
        Err(error) => return Err(key_unwritable(path, &error)),
    };
    let written = file
        .write_all(text.as_bytes())
        .and_then(|()| file.sync_all());
    if let Err(error) = written {
        // The file was created a moment ago and holds part of a key at most.
        let _ = fs::remove_file(path);
        return Err(key_unwritable(path, &error));
    }
    Ok(())
}

fn key_unwritable(path: &Path, error: &io::Error) -> NetworkError {
    NetworkError::new(
        NetworkCode::StateUnwritable,
        format!("cannot write {}: {error}", path.display()),
    )
}

/// Reads a key from its file, and whether it is that of a sealed site. A file
/// that others can open is refused.
pub(crate) fn load_key(path: &Path, kind: &KeyKind) -> Result<(SigningKey, bool), NetworkError> {
    let mut text = read_key_text(path, kind)?;
    let result = parse_key(&text, path, kind);
    text.zeroize();
    result
}

fn read_key_text(path: &Path, kind: &KeyKind) -> Result<String, NetworkError> {
    let unreadable = |error: &io::Error| {
        NetworkError::new(
            NetworkCode::StateUnreadable,
            format!("cannot read {}: {error}", path.display()),
        )
    };
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(NetworkError::new(
                kind.missing,
                format!("{} does not exist", path.display()),
            ));
        }
        Err(error) => return Err(unreadable(&error)),
    };
    // Asked of the open file, so it is about what is read below.
    let metadata = file.metadata().map_err(|error| unreadable(&error))?;
    if metadata.mode() & 0o077 != 0 {
        return Err(NetworkError::new(
            kind.permissions,
            format!(
                "{} has mode {:03o}, expected {FILE_MODE:03o}",
                path.display(),
                metadata.mode() & 0o777
            ),
        ));
    }
    let mut text = String::new();
    file.take(KEY_FILE_LIMIT)
        .read_to_string(&mut text)
        .map_err(|error| unreadable(&error))?;
    Ok(text)
}

fn parse_key(text: &str, path: &Path, kind: &KeyKind) -> Result<(SigningKey, bool), NetworkError> {
    // The parser's own message can quote the text, so only the place is told.
    let document: KeyFile = serde_json::from_str(text).map_err(|error| {
        NetworkError::new(
            kind.format,
            format!("{} is not a key file{}", path.display(), place(&error)),
        )
    })?;
    if document.schema_version != SCHEMA_VERSION || document.kind != kind.kind {
        return Err(NetworkError::new(
            kind.format,
            format!("{} has another version or kind", path.display()),
        ));
    }
    if document.sealed && !kind.can_be_sealed {
        return Err(NetworkError::new(
            kind.format,
            format!("{} says that it is for a sealed site", path.display()),
        ));
    }
    let mut seed: [u8; 32] = hex_decode_array(&document.seed).ok_or_else(|| {
        NetworkError::new(
            kind.seed,
            format!("the seed in {} is not usable", path.display()),
        )
    })?;
    let key = SigningKey::from_seed(seed);
    seed.zeroize();
    Ok((key, document.sealed))
}
