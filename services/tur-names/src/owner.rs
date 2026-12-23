// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Owner keys, and owners that consist of several keys.
//!
//! An owner key is an Ed25519 key pair that owns names. It is neither the key
//! of a node nor the key of a site: names, computers and sites change hands
//! separately.
//!
//! Its text form is the letter `o` and 64 characters of lowercase base32,
//! which are 40 bytes:
//!
//! | Bytes | Content |
//! |---|---|
//! | 1 | the signature scheme: 1 is Ed25519, and there is no other yet |
//! | 32 | the public key |
//! | 7 | the checksum: the first bytes of SHA-256 over `tur-names/owner-key/1`, a zero byte and the 33 bytes before |
//!
//! So a mistyped key is not a key, but for one case in 2^56.
//!
//! There is one rule for what a good signature is: that of `ring`'s Ed25519
//! verification, one signature at a time, by way of
//! [`tur_network::identity::verify`]. Whoever writes another implementation
//! has to accept and refuse exactly the same signatures. Libraries differ in
//! rare cases, and so does checking many signatures at once, and witnesses
//! that differ would not agree on a block.
//!
//! An [`OwnerSpec`] is one to eight such keys and the number of them that has
//! to sign. With 2 of 3 keys, one stolen or lost key is not the end of the
//! name. That is the protection against theft; recovery with a delay is a
//! protection against loss only.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use tur_network::encoding::{base32_decode, base32_encode, hex_decode_array, hex_encode};
use tur_network::files::{FILE_MODE, create_private_directory};
use tur_network::identity::{NodeId, NodeSecret, verify};

use crate::SCHEMA_VERSION;
use crate::codes::{NamesCode, NamesError};
use crate::ids::{Hasher, sha_256};
use crate::words::spoken;

/// The most keys one owner can have.
pub const MAX_OWNER_KEYS: usize = 8;

/// The `kind` of the file of an owner key.
pub const OWNER_KEY_KIND: &str = "tur-names-owner-key";

/// The number of the signature scheme Ed25519 in the text form of a key.
pub const ED25519: u8 = 1;

/// The bytes of the text form of a key.
const KEY_TEXT_BYTES: usize = 40;

/// The most that is read of a key file. A valid one is far smaller.
const KEY_FILE_LIMIT: u64 = 4096;

/// The public key of an owner, an administrator or somebody who can recover a
/// name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct OwnerKey([u8; 32]);

impl OwnerKey {
    /// The key with these bytes.
    pub const fn from_bytes(bytes: [u8; 32]) -> OwnerKey {
        OwnerKey(bytes)
    }

    /// The bytes of the public key.
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// The signature scheme and the key.
    fn tagged(&self) -> [u8; 33] {
        let mut bytes = [ED25519; 33];
        bytes[1..].copy_from_slice(&self.0);
        bytes
    }

    fn checksum(&self) -> [u8; 7] {
        let hash = sha_256(&[b"tur-names/owner-key/1\0", &self.tagged()]);
        let mut checksum = [0u8; 7];
        checksum.copy_from_slice(&hash[..7]);
        checksum
    }

    fn short_hash(&self) -> [u8; 5] {
        let hash = sha_256(&[b"tur-names/fingerprint/1\0", &self.tagged()]);
        let mut short = [0u8; 5];
        short.copy_from_slice(&hash[..5]);
        short
    }

    /// Eight characters, as `xxxx-xxxx`, for people to recognise a key by. It
    /// is too short to identify one: somebody with patience can make a key
    /// with the same eight characters. The whole key decides.
    pub fn fingerprint(&self) -> String {
        let text = base32_encode(&self.short_hash());
        format!("{}-{}", &text[..4], &text[4..8])
    }

    /// The first four of the five bytes of the fingerprint as words, for
    /// reading aloud.
    pub fn spoken(&self) -> String {
        spoken(&self.short_hash()[..4])
    }

    /// The whole key, its fingerprint and its words, as people see it.
    pub fn describe(&self) -> String {
        format!(
            "{self} (fingerprint {}, \"{}\")",
            self.fingerprint(),
            self.spoken()
        )
    }

    /// Puts the scheme and the key into a hash.
    pub(crate) fn put(&self, hasher: &mut Hasher) {
        hasher.tag(ED25519);
        hasher.fixed(&self.0);
    }

    /// Whether `signature` is the signature of `message` by this key.
    pub fn verifies(&self, message: &[u8], signature: &[u8; 64]) -> bool {
        verify(&NodeId::from_bytes(self.0), message, signature)
    }
}

impl fmt::Display for OwnerKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut bytes = [0u8; KEY_TEXT_BYTES];
        bytes[..33].copy_from_slice(&self.tagged());
        bytes[33..].copy_from_slice(&self.checksum());
        write!(f, "o{}", base32_encode(&bytes))
    }
}

impl fmt::Debug for OwnerKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "OwnerKey({self})")
    }
}

impl FromStr for OwnerKey {
    type Err = NamesError;

    fn from_str(text: &str) -> Result<OwnerKey, NamesError> {
        let invalid = |detail: String| NamesError::new(NamesCode::OwnerKeyInvalid, detail);
        let bytes = text
            .strip_prefix('o')
            .and_then(base32_decode)
            .and_then(|bytes| <[u8; KEY_TEXT_BYTES]>::try_from(bytes).ok())
            .ok_or_else(|| {
                invalid("an owner key is the letter o and 64 characters of a-z and 2-7".to_owned())
            })?;
        let mut public = [0u8; 32];
        public.copy_from_slice(&bytes[1..33]);
        let key = OwnerKey(public);
        // The checksum covers the scheme as it is meant to be, so another
        // scheme is looked at first.
        if bytes[0] != ED25519 {
            return Err(invalid(format!(
                "signature scheme {} is not known",
                bytes[0]
            )));
        }
        if bytes[33..] != key.checksum() {
            return Err(invalid("the checksum is wrong: a mistyped key".to_owned()));
        }
        Ok(key)
    }
}

impl Serialize for OwnerKey {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for OwnerKey {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<OwnerKey, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse::<OwnerKey>().map_err(serde::de::Error::custom)
    }
}

/// The secret key of an owner. Whoever has it can do what the owner can.
///
/// It cannot be cloned or serialised, and its debug form shows nothing.
pub struct OwnerSecret {
    // The Ed25519 key pair of the network core, which is cleared from memory
    // on drop. That it is called a node there has no meaning here.
    key: NodeSecret,
}

impl OwnerSecret {
    /// The key pair with this seed. The seed must come from the random
    /// generator of the operating system.
    pub fn from_seed(seed: [u8; 32]) -> OwnerSecret {
        OwnerSecret {
            key: NodeSecret::from_seed(seed),
        }
    }

    /// The public key.
    pub fn key(&self) -> OwnerKey {
        OwnerKey(*self.key.node_id().as_bytes())
    }

    /// Signs the exact bytes. Only [`crate::op`] does so, and it puts the
    /// purpose in front.
    pub(crate) fn sign(&self, message: &[u8]) -> [u8; 64] {
        self.key.sign(message)
    }
}

impl fmt::Debug for OwnerSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("OwnerSecret(..)")
    }
}

/// Who owns something: some keys, and how many of them have to sign.
///
/// The keys are different and in the order of their bytes, so that one owner
/// has one form. A value of this type is always valid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "SpecText")]
pub struct OwnerSpec {
    keys: Vec<OwnerKey>,
    threshold: u8,
}

/// An owner as it is written, before it is checked.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SpecText {
    keys: Vec<OwnerKey>,
    threshold: u8,
}

impl TryFrom<SpecText> for OwnerSpec {
    type Error = NamesError;

    fn try_from(text: SpecText) -> Result<OwnerSpec, NamesError> {
        let ordered = text.keys.is_sorted();
        let spec = OwnerSpec::new(text.keys, text.threshold)?;
        if ordered {
            Ok(spec)
        } else {
            Err(spec_invalid("the keys are not in order"))
        }
    }
}

fn spec_invalid(detail: &str) -> NamesError {
    NamesError::new(NamesCode::OwnerSpecInvalid, detail)
}

impl OwnerSpec {
    /// An owner with these keys, of which `threshold` have to sign. The order
    /// does not matter.
    ///
    /// # Errors
    ///
    /// [`NamesCode::OwnerSpecInvalid`] if there is no key, there are more
    /// than [`MAX_OWNER_KEYS`], one is there twice, or the number is zero or
    /// higher than the number of keys.
    pub fn new(mut keys: Vec<OwnerKey>, threshold: u8) -> Result<OwnerSpec, NamesError> {
        if keys.is_empty() || keys.len() > MAX_OWNER_KEYS {
            return Err(spec_invalid("an owner has one to eight keys"));
        }
        let count = keys.len();
        keys.sort_unstable();
        keys.dedup();
        if keys.len() != count {
            return Err(spec_invalid("a key is there twice"));
        }
        if threshold == 0 || usize::from(threshold) > count {
            return Err(spec_invalid(
                "the number of required signatures is from one to the number of keys",
            ));
        }
        Ok(OwnerSpec { keys, threshold })
    }

    /// The owner with this one key.
    pub fn single(key: OwnerKey) -> OwnerSpec {
        OwnerSpec {
            keys: vec![key],
            threshold: 1,
        }
    }

    /// The keys, in order.
    pub fn keys(&self) -> &[OwnerKey] {
        &self.keys
    }

    /// How many of the keys have to sign.
    pub fn threshold(&self) -> u8 {
        self.threshold
    }

    /// Puts the number of keys, the keys and the threshold into a hash.
    pub(crate) fn put(&self, hasher: &mut Hasher) {
        hasher.length(self.keys.len());
        for key in &self.keys {
            key.put(hasher);
        }
        hasher.tag(self.threshold);
    }

    /// Whether this key is one of them.
    pub fn contains(&self, key: &OwnerKey) -> bool {
        self.keys.contains(key)
    }

    /// Checks that these keys, all different, sign for this owner.
    ///
    /// # Errors
    ///
    /// [`NamesCode::NotAuthorised`] if one of them is not a key of the owner;
    /// [`NamesCode::ThresholdNotMet`] if there are too few.
    pub fn authorises(&self, signers: &[OwnerKey]) -> Result<(), NamesError> {
        if let Some(stranger) = signers.iter().find(|key| !self.contains(key)) {
            return Err(NamesError::new(
                NamesCode::NotAuthorised,
                format!("{stranger} has no say in this"),
            ));
        }
        if signers.len() < usize::from(self.threshold) {
            return Err(NamesError::new(
                NamesCode::ThresholdNotMet,
                format!("{} of {} signatures", signers.len(), self.threshold),
            ));
        }
        Ok(())
    }

    /// The owner in words, with every key in full and its fingerprint.
    pub fn describe(&self) -> String {
        let keys: Vec<String> = self.keys.iter().map(OwnerKey::describe).collect();
        if keys.len() == 1 {
            keys.concat()
        } else {
            format!("{} of: {}", self.threshold, keys.join(", "))
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyFile {
    schema_version: u32,
    kind: String,
    seed: String,
}

/// Writes the key with this seed to a new file that only its owner can open,
/// and returns it. The directory is created if it is missing.
///
/// # Errors
///
/// [`NamesCode::KeyExists`] if there is a file already: a key is never
/// replaced. [`NamesCode::FileUnwritable`] if it cannot be written.
pub fn write_new_owner_key(path: &Path, seed: [u8; 32]) -> Result<OwnerSecret, NamesError> {
    let unwritable = |reason: String| {
        NamesError::new(
            NamesCode::FileUnwritable,
            format!("cannot write {}: {reason}", path.display()),
        )
    };
    if let Some(directory) = path.parent()
        && !directory.as_os_str().is_empty()
    {
        create_private_directory(directory)
            .map_err(|error| NamesError::from_network(NamesCode::FileUnwritable, &error))?;
    }
    let document = KeyFile {
        schema_version: SCHEMA_VERSION,
        kind: OWNER_KEY_KIND.to_owned(),
        seed: hex_encode(&seed),
    };
    let mut text = serde_json::to_string(&document)
        .map_err(|_| unwritable("the key is not expressible as JSON".to_owned()))?;
    text.push('\n');
    let opened = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(FILE_MODE)
        .open(path);
    let mut file = match opened {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            return Err(NamesError::new(
                NamesCode::KeyExists,
                format!("{} exists", path.display()),
            ));
        }
        Err(error) => return Err(unwritable(error.to_string())),
    };
    let written = file
        .write_all(text.as_bytes())
        .and_then(|()| file.sync_all());
    if let Err(error) = written {
        // The file was created a moment ago and holds part of a key at most.
        let _ = fs::remove_file(path);
        return Err(unwritable(error.to_string()));
    }
    Ok(OwnerSecret::from_seed(seed))
}

/// Reads an owner key from its file.
///
/// # Errors
///
/// [`NamesCode::KeyMissing`], [`NamesCode::FileUnreadable`],
/// [`NamesCode::KeyPermissions`] if its group or other users have access, and
/// [`NamesCode::KeyFormat`]. No error quotes the file.
pub fn load_owner_key(path: &Path) -> Result<OwnerSecret, NamesError> {
    let unreadable = |error: &io::Error| {
        NamesError::new(
            NamesCode::FileUnreadable,
            format!("cannot read {}: {error}", path.display()),
        )
    };
    let format = |detail: &str| {
        NamesError::new(NamesCode::KeyFormat, format!("{} {detail}", path.display()))
    };
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(NamesError::new(
                NamesCode::KeyMissing,
                format!("{} does not exist", path.display()),
            ));
        }
        Err(error) => return Err(unreadable(&error)),
    };
    // Asked of the open file, so it is about what is read below.
    let metadata = file.metadata().map_err(|error| unreadable(&error))?;
    if metadata.mode() & 0o077 != 0 {
        return Err(NamesError::new(
            NamesCode::KeyPermissions,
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
    let document: KeyFile = serde_json::from_str(&text).map_err(|_| format("is not a key file"))?;
    if document.schema_version != SCHEMA_VERSION || document.kind != OWNER_KEY_KIND {
        return Err(format("has another version or kind"));
    }
    let seed: [u8; 32] =
        hex_decode_array(&document.seed).ok_or_else(|| format("has no usable seed"))?;
    Ok(OwnerSecret::from_seed(seed))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::testing::{Scratch, owner};

    #[test]
    fn an_owner_key_is_not_a_node_or_a_site() {
        let key = owner(1).key();
        let text = key.to_string();
        assert_eq!(text.len(), 65);
        assert_eq!(text.parse::<OwnerKey>(), Ok(key));
        assert!(text.parse::<NodeId>().is_err());
        assert!(text.parse::<tur_network::SiteId>().is_err());
        for wrong in [
            text[1..].to_owned(),
            format!("s{}", &text[1..]),
            text.to_uppercase(),
        ] {
            let error = wrong.parse::<OwnerKey>().expect_err("not an owner key");
            assert_eq!(error.code, NamesCode::OwnerKeyInvalid);
        }
        assert_eq!(key.fingerprint().len(), 9);
        assert_eq!(key.spoken().split(' ').count(), 4);
        assert_ne!(key.fingerprint(), owner(2).key().fingerprint());
        assert!(key.describe().starts_with(&text));
        assert_eq!(format!("{:?}", owner(1)), "OwnerSecret(..)");
    }

    #[test]
    fn a_mistyped_key_is_no_key() {
        let text = owner(1).key().to_string();
        for place in 1..text.len() {
            for other in ['a', '7'] {
                let mut typed = text.clone();
                typed.replace_range(place..=place, &other.to_string());
                if typed != text {
                    assert!(typed.parse::<OwnerKey>().is_err(), "{place}");
                }
            }
        }
        // Two characters that changed places.
        for place in 1..text.len() - 1 {
            let mut characters: Vec<char> = text.chars().collect();
            characters.swap(place, place + 1);
            let typed: String = characters.into_iter().collect();
            if typed != text {
                assert!(typed.parse::<OwnerKey>().is_err(), "{place}");
            }
        }
    }

    #[test]
    fn a_key_of_another_scheme_is_refused() {
        let mut bytes = [2u8; KEY_TEXT_BYTES];
        let hash = sha_256(&[b"tur-names/owner-key/1\0", &bytes[..33]]);
        bytes[33..].copy_from_slice(&hash[..7]);
        let text = format!("o{}", base32_encode(&bytes));
        let error = text.parse::<OwnerKey>().expect_err("another scheme");
        assert_eq!(error.code, NamesCode::OwnerKeyInvalid);
        assert!(error.detail.contains("scheme 2"), "{}", error.detail);
    }

    #[test]
    fn an_owner_has_one_form_and_a_possible_threshold() {
        let keys = [owner(1).key(), owner(2).key(), owner(3).key()];
        let spec = OwnerSpec::new(keys.to_vec(), 2).expect("2 of 3");
        let turned = OwnerSpec::new(vec![keys[2], keys[0], keys[1]], 2).expect("2 of 3");
        assert_eq!(spec, turned);
        let json = serde_json::to_string(&spec).expect("written");
        assert_eq!(
            serde_json::from_str::<OwnerSpec>(&json).expect("read"),
            spec
        );

        let many: Vec<OwnerKey> = (1..=9).map(|number| owner(number).key()).collect();
        assert!(OwnerSpec::new(many[..8].to_vec(), 8).is_ok());
        for (keys, threshold) in [
            (Vec::new(), 1),
            (many, 1),
            (vec![keys[0], keys[0]], 1),
            (keys.to_vec(), 0),
            (keys.to_vec(), 4),
        ] {
            let error = OwnerSpec::new(keys, threshold).expect_err("not an owner");
            assert_eq!(error.code, NamesCode::OwnerSpecInvalid);
        }
    }

    #[test]
    fn keys_out_of_order_are_not_read() {
        let mut keys = [owner(1).key(), owner(2).key()];
        keys.sort_unstable();
        let good = format!(r#"{{"keys":["{}","{}"],"threshold":1}}"#, keys[0], keys[1]);
        let bad = format!(r#"{{"keys":["{}","{}"],"threshold":1}}"#, keys[1], keys[0]);
        assert!(serde_json::from_str::<OwnerSpec>(&good).is_ok());
        assert!(serde_json::from_str::<OwnerSpec>(&bad).is_err());
        let zero = good.replace(":1}", ":0}");
        assert!(serde_json::from_str::<OwnerSpec>(&zero).is_err());
    }

    #[test]
    fn enough_of_the_right_keys_sign_for_an_owner() {
        let (one, two, three) = (owner(1).key(), owner(2).key(), owner(3).key());
        let spec = OwnerSpec::new(vec![one, two, three], 2).expect("2 of 3");
        assert_eq!(spec.authorises(&[one, two]), Ok(()));
        assert_eq!(spec.authorises(&[one, two, three]), Ok(()));
        let code = |signers: &[OwnerKey]| spec.authorises(signers).expect_err("refused").code;
        assert_eq!(code(&[one]), NamesCode::ThresholdNotMet);
        assert_eq!(code(&[]), NamesCode::ThresholdNotMet);
        assert_eq!(code(&[one, two, owner(4).key()]), NamesCode::NotAuthorised);
        assert_eq!(code(&[owner(4).key()]), NamesCode::NotAuthorised);
    }

    #[test]
    fn the_key_file_is_private_and_never_replaced() {
        let scratch = Scratch::new("owner-key");
        let path = scratch.path().join("keys").join("alice.key");
        let missing = load_owner_key(&path).expect_err("no file");
        assert_eq!(missing.code, NamesCode::KeyMissing);

        let written = write_new_owner_key(&path, [1; 32]).expect("written");
        assert_eq!(written.key(), owner(1).key());
        assert_eq!(load_owner_key(&path).expect("read").key(), written.key());
        let mode = fs::metadata(&path).expect("there").mode() & 0o777;
        assert_eq!(mode, 0o600);
        let error = write_new_owner_key(&path, [2; 32]).expect_err("not replaced");
        assert_eq!(error.code, NamesCode::KeyExists);
        assert_eq!(load_owner_key(&path).expect("read").key(), written.key());

        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).expect("mode set");
        let error = load_owner_key(&path).expect_err("open to others");
        assert_eq!(error.code, NamesCode::KeyPermissions);
    }

    #[test]
    fn a_node_key_file_is_not_an_owner_key_file() {
        let scratch = Scratch::new("owner-kind");
        let path = scratch.path().join("node.json");
        let secret = NodeSecret::from_seed([7; 32]);
        tur_network::identity::write_new(&path, &secret).expect("written");
        let error = load_owner_key(&path).expect_err("another kind");
        assert_eq!(error.code, NamesCode::KeyFormat);
        assert!(!error.detail.contains("0707"), "{}", error.detail);
    }
}
