// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The identity of a node: an Ed25519 key pair.
//!
//! The public key is the node's identifier, [`NodeId`]. The secret key,
//! [`NodeSecret`], stays in one file on the computer and in memory. It is
//! never printed, never serialised except into that file, and cleared from
//! memory when it is dropped.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::str::FromStr;

use ring::signature::{ED25519, Ed25519KeyPair, KeyPair, UnparsedPublicKey};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use zeroize::Zeroize;

use crate::SCHEMA_VERSION;
use crate::codes::{NetworkCode, NetworkError};
use crate::encoding::{base32_decode, base32_encode, hex_decode_array, hex_encode};
use crate::files::{FILE_MODE, create_private_directory, place};

/// The name of the key file in the state directory.
pub const KEY_FILE: &str = "node-key.json";

/// The `kind` of the key file.
pub const KEY_KIND: &str = "tur-network-node-key";

/// The most that is read of a key file. A valid one is far smaller.
const KEY_FILE_LIMIT: u64 = 4096;

/// The identifier of a node: its Ed25519 public key.
///
/// Its text form is 52 characters of lowercase base32, and there is exactly
/// one for each key.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId([u8; 32]);

impl NodeId {
    /// The identifier with these public-key bytes.
    pub const fn from_bytes(bytes: [u8; 32]) -> NodeId {
        NodeId(bytes)
    }

    /// The public-key bytes.
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// The first eight characters as `xxxx-xxxx`, for people to recognise a
    /// node by. Too short to identify one: it is never compared by a program.
    pub fn fingerprint(&self) -> String {
        let text = self.to_string();
        format!("{}-{}", &text[..4], &text[4..8])
    }
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&base32_encode(&self.0))
    }
}

impl fmt::Debug for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "NodeId({self})")
    }
}

impl FromStr for NodeId {
    type Err = NetworkError;

    fn from_str(text: &str) -> Result<NodeId, NetworkError> {
        base32_decode(text)
            .and_then(|bytes| <[u8; 32]>::try_from(bytes).ok())
            .map(NodeId)
            .ok_or_else(|| {
                NetworkError::new(
                    NetworkCode::NodeIdInvalid,
                    "a node identifier is 52 lowercase base32 characters",
                )
            })
    }
}

impl Serialize for NodeId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for NodeId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<NodeId, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse::<NodeId>().map_err(serde::de::Error::custom)
    }
}

/// The secret key of this node.
///
/// It cannot be cloned or serialised, and its debug form shows nothing.
pub struct NodeSecret {
    seed: [u8; 32],
    node: NodeId,
}

impl NodeSecret {
    /// The key pair with this seed. The seed must come from the random
    /// generator of the operating system.
    ///
    /// # Panics
    ///
    /// Never: every 32 bytes are an Ed25519 seed.
    pub fn from_seed(seed: [u8; 32]) -> NodeSecret {
        let mut public = [0u8; 32];
        public.copy_from_slice(key_pair(&seed).public_key().as_ref());
        NodeSecret {
            seed,
            node: NodeId(public),
        }
    }

    /// The identifier of the node with this key.
    pub fn node_id(&self) -> NodeId {
        self.node
    }

    /// The Ed25519 signature of a message.
    ///
    /// # Panics
    ///
    /// Never: every 32 bytes are an Ed25519 seed.
    pub fn sign(&self, message: &[u8]) -> [u8; 64] {
        let mut signature = [0u8; 64];
        signature.copy_from_slice(key_pair(&self.seed).sign(message).as_ref());
        signature
    }
}

impl Drop for NodeSecret {
    fn drop(&mut self) {
        self.seed.zeroize();
    }
}

impl fmt::Debug for NodeSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("NodeSecret(..)")
    }
}

fn key_pair(seed: &[u8; 32]) -> Ed25519KeyPair {
    // The one reason for this call to fail is a seed of another length.
    Ed25519KeyPair::from_seed_unchecked(seed).expect("a seed of 32 bytes is accepted")
}

/// Whether `signature` is the signature of `message` by `node`.
pub fn verify(node: &NodeId, message: &[u8], signature: &[u8; 64]) -> bool {
    UnparsedPublicKey::new(&ED25519, node.0)
        .verify(message, signature)
        .is_ok()
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyFile {
    schema_version: u32,
    kind: String,
    seed: String,
}

impl Drop for KeyFile {
    fn drop(&mut self) {
        self.seed.zeroize();
    }
}

/// Writes the key to a new file that only its owner can open. The directory
/// is created, open to its owner only, if it is missing.
///
/// # Errors
///
/// [`NetworkCode::KeyExists`] if there is a file already: a key is never
/// replaced. [`NetworkCode::StateUnwritable`] if it cannot be written.
pub fn write_new(path: &Path, secret: &NodeSecret) -> Result<(), NetworkError> {
    if let Some(directory) = path.parent() {
        create_private_directory(directory)?;
    }
    let document = KeyFile {
        schema_version: SCHEMA_VERSION,
        kind: KEY_KIND.to_owned(),
        seed: hex_encode(&secret.seed),
    };
    let mut text = serde_json::to_string(&document).map_err(|error| {
        NetworkError::new(
            NetworkCode::StateUnwritable,
            format!("cannot write the key as JSON{}", place(&error)),
        )
    })?;
    text.push('\n');
    let result = write_key_text(path, &text);
    text.zeroize();
    result
}

fn write_key_text(path: &Path, text: &str) -> Result<(), NetworkError> {
    let opened = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(FILE_MODE)
        .open(path);
    let mut file = match opened {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            return Err(NetworkError::new(
                NetworkCode::KeyExists,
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

/// Reads the key from its file.
///
/// # Errors
///
/// * [`NetworkCode::KeyMissing`]: there is no file.
/// * [`NetworkCode::StateUnreadable`]: it cannot be read.
/// * [`NetworkCode::KeyPermissions`]: its group or other users have access.
/// * [`NetworkCode::KeyFormat`]: it is not a key file of this version.
/// * [`NetworkCode::KeySeed`]: the seed is not 64 hexadecimal digits.
pub fn load(path: &Path) -> Result<NodeSecret, NetworkError> {
    let mut text = read_key_text(path)?;
    let result = parse_key(&text, path);
    text.zeroize();
    result
}

fn read_key_text(path: &Path) -> Result<String, NetworkError> {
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
                NetworkCode::KeyMissing,
                format!("{} does not exist", path.display()),
            ));
        }
        Err(error) => return Err(unreadable(&error)),
    };
    // Asked of the open file, so it is about what is read below.
    let metadata = file.metadata().map_err(|error| unreadable(&error))?;
    if metadata.mode() & 0o077 != 0 {
        return Err(NetworkError::new(
            NetworkCode::KeyPermissions,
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

fn parse_key(text: &str, path: &Path) -> Result<NodeSecret, NetworkError> {
    // The parser's own message can quote the text, so only the place is told.
    let document: KeyFile = serde_json::from_str(text).map_err(|error| {
        NetworkError::new(
            NetworkCode::KeyFormat,
            format!("{} is not a key file{}", path.display(), place(&error)),
        )
    })?;
    if document.schema_version != SCHEMA_VERSION || document.kind != KEY_KIND {
        return Err(NetworkError::new(
            NetworkCode::KeyFormat,
            format!("{} has another version or kind", path.display()),
        ));
    }
    let mut seed: [u8; 32] = hex_decode_array(&document.seed).ok_or_else(|| {
        NetworkError::new(
            NetworkCode::KeySeed,
            format!("the seed in {} is not usable", path.display()),
        )
    })?;
    let secret = NodeSecret::from_seed(seed);
    seed.zeroize();
    Ok(secret)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::testing::{Scratch, secret};

    // RFC 8032 section 7.1, test 1.
    const SEED: &str = "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60";
    const PUBLIC: &str = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";
    const SIGNATURE: &str = "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555\
                             fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b";

    fn code_of(result: Result<NodeSecret, NetworkError>) -> NetworkCode {
        result.expect_err("the key file is refused").code
    }

    fn write_file(path: &Path, text: &str, mode: u32) {
        fs::write(path, text).expect("written");
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("mode set");
    }

    #[test]
    fn the_rfc_8032_vector_holds() {
        let seed: [u8; 32] = hex_decode_array(SEED).expect("the seed");
        let secret = NodeSecret::from_seed(seed);
        assert_eq!(hex_encode(secret.node_id().as_bytes()), PUBLIC);
        assert_eq!(hex_encode(&secret.sign(b"")), SIGNATURE);
        let signature: [u8; 64] = hex_decode_array(SIGNATURE).expect("the signature");
        assert!(verify(&secret.node_id(), b"", &signature));
    }

    #[test]
    fn a_signature_is_good_for_one_key_and_one_message() {
        let alice = secret(1);
        let bob = secret(2);
        let signature = alice.sign(b"a message");
        assert!(verify(&alice.node_id(), b"a message", &signature));
        assert!(!verify(&bob.node_id(), b"a message", &signature));
        assert!(!verify(&alice.node_id(), b"a massage", &signature));
        for index in [0usize, 31, 32, 63] {
            let mut changed = signature;
            changed[index] ^= 1;
            assert!(!verify(&alice.node_id(), b"a message", &changed), "{index}");
        }
    }

    #[test]
    fn an_identifier_has_one_text_form() {
        let node = secret(1).node_id();
        let text = node.to_string();
        assert_eq!(text.len(), 52);
        assert_eq!(text.parse::<NodeId>(), Ok(node));
        for wrong in [
            text.to_uppercase(),
            format!("{text}===="),
            text[..51].to_owned(),
            format!(" {text}"),
            String::new(),
        ] {
            let error = wrong.parse::<NodeId>().expect_err("another spelling");
            assert_eq!(error.code, NetworkCode::NodeIdInvalid, "{wrong:?}");
        }
        let json = serde_json::to_string(&node).expect("serialised");
        assert_eq!(json, format!("\"{text}\""));
        let read: NodeId = serde_json::from_str(&json).expect("parsed");
        assert_eq!(read, node);
        assert!(serde_json::from_str::<NodeId>("\"abc\"").is_err());

        let fingerprint = node.fingerprint();
        assert_eq!(fingerprint.len(), 9);
        assert_eq!(fingerprint.replace('-', ""), text[..8]);
    }

    #[test]
    fn the_debug_form_shows_no_secret() {
        assert_eq!(format!("{:?}", secret(7)), "NodeSecret(..)");
    }

    #[test]
    fn the_key_file_is_private_and_never_replaced() {
        let scratch = Scratch::new("identity-new");
        let directory = scratch.path().join("state");
        let path = directory.join(KEY_FILE);
        write_new(&path, &secret(3)).expect("written");

        let mode = |path: &Path| fs::metadata(path).expect("exists").mode() & 0o777;
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(&directory), 0o700);
        let read = load(&path).expect("read");
        assert_eq!(read.node_id(), secret(3).node_id());

        let error = write_new(&path, &secret(4)).expect_err("not replaced");
        assert_eq!(error.code, NetworkCode::KeyExists);
        let read = load(&path).expect("still readable");
        assert_eq!(read.node_id(), secret(3).node_id());
    }

    #[test]
    fn each_unusable_key_file_has_its_code() {
        let scratch = Scratch::new("identity-bad");
        let path = scratch.path().join(KEY_FILE);
        assert_eq!(code_of(load(&path)), NetworkCode::KeyMissing);

        let good = format!("{{\"schema_version\":1,\"kind\":\"{KEY_KIND}\",\"seed\":\"{SEED}\"}}");
        write_file(&path, &good, 0o600);
        assert!(load(&path).is_ok());
        for mode in [0o640, 0o604, 0o620, 0o601] {
            write_file(&path, &good, mode);
            assert_eq!(code_of(load(&path)), NetworkCode::KeyPermissions);
        }

        let cases = [
            (good.replace(":1,", ":2,"), NetworkCode::KeyFormat),
            (good.replace("node-key", "trust"), NetworkCode::KeyFormat),
            (good.replace('}', ",\"more\":1}"), NetworkCode::KeyFormat),
            ("not json".to_owned(), NetworkCode::KeyFormat),
            (good.replace("9d61", "9D61"), NetworkCode::KeySeed),
            (good.replace("9d61", ""), NetworkCode::KeySeed),
        ];
        for (text, expected) in cases {
            write_file(&path, &text, 0o600);
            let error = load(&path).expect_err("refused");
            assert_eq!(error.code, expected);
            assert!(!error.detail.contains("b19deffd"), "{}", error.detail);
        }
    }
}
