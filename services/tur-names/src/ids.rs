// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Identifiers that are SHA-256 hashes, and the hashing itself.
//!
//! Each kind of identifier is a type of its own, so that one is never taken
//! for another. All have the same text form: 64 lowercase hexadecimal digits.
//!
//! What is hashed for a record or for the whole state is not JSON but the
//! plain encoding of [`Hasher`]: numbers are eight bytes, most significant
//! first; texts and lists are preceded by their length as such a number; an
//! optional value is preceded by one byte, 0 or 1.

use std::fmt;
use std::str::FromStr;

use ring::digest;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use tur_network::ContentId;
use tur_network::encoding::{hex_decode_array, hex_encode};

use crate::codes::{NamesCode, NamesError};

/// The SHA-256 hash of some pieces of data, one after the other.
pub(crate) fn sha_256(pieces: &[&[u8]]) -> [u8; 32] {
    let mut context = digest::Context::new(&digest::SHA256);
    for &piece in pieces {
        context.update(piece);
    }
    let mut hash = [0u8; 32];
    hash.copy_from_slice(context.finish().as_ref());
    hash
}

/// Hashes a sequence of values so that two different sequences never give the
/// same bytes.
pub(crate) struct Hasher {
    context: digest::Context,
}

impl Hasher {
    /// A hasher for one purpose. The purpose and a zero byte come first.
    pub(crate) fn new(purpose: &str) -> Hasher {
        let mut context = digest::Context::new(&digest::SHA256);
        context.update(purpose.as_bytes());
        context.update(&[0]);
        Hasher { context }
    }

    pub(crate) fn number(&mut self, value: u64) {
        self.context.update(&value.to_be_bytes());
    }

    /// The length of a list or of a text.
    pub(crate) fn length(&mut self, value: usize) {
        self.number(value as u64);
    }

    pub(crate) fn tag(&mut self, value: u8) {
        self.context.update(&[value]);
    }

    pub(crate) fn text(&mut self, value: &str) {
        self.length(value.len());
        self.context.update(value.as_bytes());
    }

    /// Bytes whose number is always the same.
    pub(crate) fn fixed(&mut self, value: &[u8; 32]) {
        self.context.update(value);
    }

    /// A hash with its algorithm byte.
    pub(crate) fn content(&mut self, value: &ContentId) {
        self.context.update(value.as_bytes());
    }

    /// Fixed bytes that may be absent.
    pub(crate) fn optional(&mut self, value: Option<&[u8; 32]>) {
        match value {
            Some(bytes) => {
                self.tag(1);
                self.fixed(bytes);
            }
            None => self.tag(0),
        }
    }

    pub(crate) fn finish(self) -> [u8; 32] {
        let mut hash = [0u8; 32];
        hash.copy_from_slice(self.context.finish().as_ref());
        hash
    }
}

macro_rules! hash_id {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name([u8; 32]);

        impl $name {
            /// The identifier with these bytes.
            pub const fn from_bytes(bytes: [u8; 32]) -> $name {
                $name(bytes)
            }

            /// Its bytes.
            pub const fn as_bytes(&self) -> &[u8; 32] {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&hex_encode(&self.0))
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({self})", stringify!($name))
            }
        }

        impl FromStr for $name {
            type Err = NamesError;

            fn from_str(text: &str) -> Result<$name, NamesError> {
                hex_decode_array(text).map($name).ok_or_else(|| {
                    NamesError::new(
                        NamesCode::IdentifierInvalid,
                        "an identifier is 64 lowercase hexadecimal digits",
                    )
                })
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(&self.to_string())
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<$name, D::Error> {
                let text = String::deserialize(deserializer)?;
                text.parse::<$name>().map_err(serde::de::Error::custom)
            }
        }
    };
}

hash_id! {
    /// A ledger: the hash of the exact bytes of its genesis document.
    LedgerId
}

hash_id! {
    /// A name on one ledger, for ever: the hash of the ledger's identifier
    /// and the text of the name.
    NameId
}

hash_id! {
    /// An operation: the hash of the bytes its signers sign. Who signed is
    /// not part of it, so it does not change when a signature is added.
    OpId
}

hash_id! {
    /// A block: the hash of its content, which names its proposer. How it is
    /// signed is not part of it. For the block of height 0 it is the ledger's
    /// identifier.
    BlockId
}

hash_id! {
    /// The state of every name after a block.
    StateHash
}

hash_id! {
    /// The history of a name up to some entry: the hash of this identifier
    /// before the entry, and of the entry.
    HistoryHash
}

hash_id! {
    /// The announcement of a registration, which hides the name and the owner
    /// ([`crate::op::commitment`]).
    Commitment
}

hash_id! {
    /// 32 random bytes that make a [`Commitment`] impossible to guess. They
    /// are a secret until the name is registered.
    Salt
}

hash_id! {
    /// The hash of an agreement that is kept outside the ledger.
    NoteHash
}

impl LedgerId {
    /// The ledger with a genesis document of exactly these bytes.
    pub fn of(document: &[u8]) -> LedgerId {
        LedgerId(sha_256(&[document]))
    }

    /// The identifier of the block of height 0.
    pub const fn genesis_block(&self) -> BlockId {
        BlockId(self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hash_is_sha_256() {
        // FIPS 180-2, appendix B.1.
        assert_eq!(
            hex_encode(&sha_256(&[b"a", b"bc"])),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(*LedgerId::of(b"abc").as_bytes(), sha_256(&[b"abc"]));
    }

    #[test]
    fn an_identifier_has_one_text_form() {
        let id = OpId::from_bytes([0xab; 32]);
        let text = id.to_string();
        assert_eq!(text, "ab".repeat(32));
        assert_eq!(text.parse::<OpId>(), Ok(id));
        for wrong in ["AB".repeat(32), "ab".repeat(31), format!("{text} ")] {
            let error = wrong.parse::<OpId>().expect_err("another spelling");
            assert_eq!(error.code, NamesCode::IdentifierInvalid);
        }
        let json = serde_json::to_string(&id).expect("written");
        assert_eq!(serde_json::from_str::<OpId>(&json).expect("read"), id);
    }

    #[test]
    fn texts_that_run_together_have_different_hashes() {
        let hash = |first: &str, second: &str| {
            let mut hasher = Hasher::new("test");
            hasher.text(first);
            hasher.text(second);
            hasher.finish()
        };
        assert_ne!(hash("ab", "c"), hash("a", "bc"));
        assert_eq!(hash("ab", "c"), hash("ab", "c"));
    }
}
