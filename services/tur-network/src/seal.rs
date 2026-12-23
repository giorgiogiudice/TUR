// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The cryptography of sealed sites: padding, keys and encryption.
//!
//! `docs/architecture/tur-network-private-data.md` is the specification, and
//! its section 5 says why each step is as it is. **It is an experiment**: no
//! cryptographer has read that section yet, so nothing but test data may be
//! protected with this. What is built here is stage 1 of that document and
//! nothing of the later stages.
//!
//! # The one rule
//!
//! Everything is encrypted with a nonce of zeros. That is safe if, and only
//! if, **no key ever encrypts two different texts**. The key of a chunk is
//! derived from the very bytes that are encrypted, and the key of a head from
//! a keyed hash of its bytes. So `ChunkSealer::seal` pads, hashes, derives
//! and encrypts one buffer in one function, and nothing outside this module
//! can hand it a key or a hash. Whoever changes this keeps it so.
//!
//! # What is cleared from memory
//!
//! A [`ReadKey`], the key of a chunk and the copies of them that are made here
//! are cleared on drop. What `ring` keeps of a key while it works is not: it
//! offers no way to do so.

use std::fmt;

use ring::aead::{Aad, CHACHA20_POLY1305, LessSafeKey, Nonce, UnboundKey};
use ring::{hkdf, hmac};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use zeroize::{Zeroize, Zeroizing};

use crate::codes::{NetworkCode, NetworkError};
use crate::content::{CHUNK_SIZE, ContentId, sha_256};
use crate::encoding::{hex_decode_array, hex_encode};
use crate::site::{SiteId, SiteSecret};

/// The shortest text a chunk is padded to, in bytes.
pub const MIN_PADDED: usize = 4096;

/// How many bytes the cipher adds to a text.
pub const TAG_LEN: usize = 16;

/// The length of every head, in bytes.
pub const HEAD_SIZE: usize = 16_384;

/// The bytes in front of the encrypted part of a head.
const SALT_LEN: usize = 32;

/// The length of the text of a head with its padding.
pub(crate) const HEAD_TEXT: usize = HEAD_SIZE - SALT_LEN - TAG_LEN;

const SITE_SALT: &[u8] = b"tur-network/seal/1/site";
const EPOCH_SALT: &[u8] = b"tur-network/seal/1/epoch";
const CHUNK_CONTEXT: &[u8] = b"tur-network/seal/1/chunk";
const HEAD_CONTEXT: &[u8] = b"tur-network/seal/1/head";

/// The nonce of every encryption. See the rule at the top.
const NO_NONCE: [u8; 12] = [0; 12];

/// The length a piece of this many bytes is padded to. `None` if there is no
/// such piece: it has at least one byte and at most [`CHUNK_SIZE`].
///
/// This is the Padmé rule with a floor of [`MIN_PADDED`]. There are 129
/// results, and at most one part in sixteen is wasted above the floor.
pub fn pad_len(len: usize) -> Option<usize> {
    if len == 0 || len > CHUNK_SIZE {
        return None;
    }
    let least = len.max(MIN_PADDED);
    let exponent = least.ilog2();
    let kept_bits = exponent.ilog2() + 1;
    let mask = (1usize << (exponent - kept_bits)) - 1;
    Some((least + mask) & !mask)
}

/// The length of the sealed chunk for a piece of this many bytes.
pub fn sealed_len(len: usize) -> Option<u64> {
    pad_len(len).map(|padded| (padded + TAG_LEN) as u64)
}

/// Whether a sealed chunk can have this length. Every other length is refused
/// by whoever reads it in a list.
pub fn is_sealed_len(len: u64) -> bool {
    let padded = len
        .checked_sub(TAG_LEN as u64)
        .and_then(|padded| usize::try_from(padded).ok());
    padded.is_some_and(|padded| pad_len(padded) == Some(padded))
}

/// 32 secret bytes. Cleared on drop, and never shown.
#[derive(Clone, PartialEq, Eq)]
struct Secret([u8; 32]);

impl Drop for Secret {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("..")
    }
}

impl Serialize for Secret {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&Zeroizing::new(hex_encode(&self.0)))
    }
}

impl<'de> Deserialize<'de> for Secret {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Secret, D::Error> {
        let text = Zeroizing::new(String::deserialize(deserializer)?);
        hex_decode_array::<32>(&text)
            .map(Secret)
            .ok_or_else(|| serde::de::Error::custom("not a key of 64 hexadecimal digits"))
    }
}

/// The read key of one epoch of a sealed site. Whoever has it can read the
/// versions of that epoch.
///
/// Its debug form shows nothing, and it is cleared on drop. As JSON it is 64
/// hexadecimal digits: only the key file and a grant hold it in that form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadKey(Secret);

impl ReadKey {
    /// The key with these bytes. A new one must come from the random generator
    /// of the operating system.
    pub fn from_bytes(bytes: [u8; 32]) -> ReadKey {
        ReadKey(Secret(bytes))
    }

    pub(crate) fn as_bytes(&self) -> &[u8; 32] {
        &self.0.0
    }

    /// What the signed record of a site says about its read key, so that
    /// anybody can tell the right key from a wrong one.
    pub fn commitment(&self, site: &SiteId, epoch: u64) -> [u8; 32] {
        EpochKeys::new(self, site, epoch).commitment()
    }
}

/// The key of one chunk. It is found inside sealed manifests and heads only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ChunkKey(Secret);

/// A random number that goes into the key of every chunk of a site. With
/// another one, every chunk has another key and another identifier.
///
/// It is not a key, and no host needs to know it, so it is not shown either.
#[derive(Clone, PartialEq, Eq)]
pub struct Generation([u8; 16]);

impl Generation {
    /// The generation with these bytes, which must come from the random
    /// generator of the operating system.
    pub fn from_bytes(bytes: [u8; 16]) -> Generation {
        Generation(bytes)
    }
}

impl fmt::Debug for Generation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Generation(..)")
    }
}

impl Serialize for Generation {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&hex_encode(&self.0))
    }
}

impl<'de> Deserialize<'de> for Generation {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Generation, D::Error> {
        let text = String::deserialize(deserializer)?;
        hex_decode_array::<16>(&text)
            .map(Generation)
            .ok_or_else(|| serde::de::Error::custom("not 32 hexadecimal digits"))
    }
}

/// 48 bytes from the random generator of the operating system: a read key and
/// a generation, for the case that a new one is due. Each value is used for
/// one command. Cleared on drop, and never shown.
#[derive(Clone, PartialEq, Eq)]
pub struct SealRandom([u8; 48]);

impl SealRandom {
    /// The random bytes.
    pub fn from_bytes(bytes: [u8; 48]) -> SealRandom {
        SealRandom(bytes)
    }

    pub(crate) fn read_key(&self) -> ReadKey {
        let mut bytes = [0u8; 32];
        bytes.copy_from_slice(&self.0[..32]);
        let key = ReadKey::from_bytes(bytes);
        bytes.zeroize();
        key
    }

    pub(crate) fn generation(&self) -> Generation {
        let mut bytes = [0u8; 16];
        bytes.copy_from_slice(&self.0[32..]);
        Generation(bytes)
    }
}

impl Drop for SealRandom {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl fmt::Debug for SealRandom {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SealRandom(..)")
    }
}

// ----- The calls of the cipher and of HKDF --------------------------------

fn extract(salt: &[u8], secret: &[u8]) -> hkdf::Prk {
    hkdf::Salt::new(hkdf::HKDF_SHA256, salt).extract(secret)
}

/// HKDF-Expand with an output of 32 bytes.
fn expand(prk: &hkdf::Prk, info: &[&[u8]]) -> Zeroizing<[u8; 32]> {
    let mut output = Zeroizing::new([0u8; 32]);
    // Both calls fail only for a length that does not fit, and HKDF_SHA256 as
    // a length stands for 32 bytes.
    prk.expand(info, hkdf::HKDF_SHA256)
        .and_then(|okm| okm.fill(&mut output[..]))
        .expect("32 bytes are a possible length");
    output
}

fn cipher(key: &[u8; 32]) -> LessSafeKey {
    // The one reason for this call to fail is a key of another length.
    let key = UnboundKey::new(&CHACHA20_POLY1305, key).expect("a key of 32 bytes is accepted");
    LessSafeKey::new(key)
}

/// Encrypts a buffer in place and appends the tag.
fn encrypt(key: &[u8; 32], nonce: [u8; 12], context: &[u8], buffer: &mut Vec<u8>) {
    cipher(key)
        .seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(context),
            buffer,
        )
        .expect("a text of at most a chunk is not too long");
}

/// Decrypts a buffer in place and cuts the tag off. `None` if the tag is not
/// the right one; the buffer is of no use then.
fn decrypt(key: &[u8; 32], nonce: [u8; 12], context: &[u8], buffer: &mut Vec<u8>) -> Option<()> {
    let len = cipher(key)
        .open_in_place(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(context),
            buffer.as_mut_slice(),
        )
        .ok()?
        .len();
    buffer.truncate(len);
    Some(())
}

fn not_opened(detail: &str) -> NetworkError {
    NetworkError::new(NetworkCode::SealNotOpened, detail)
}

// ----- Chunks -------------------------------------------------------------

/// Seals the chunks of one site in one generation. Only the publisher can make
/// one, because it needs the secret key of the site.
pub(crate) struct ChunkSealer {
    prk: hkdf::Prk,
    generation: Generation,
}

impl ChunkSealer {
    pub(crate) fn new(secret: &SiteSecret, generation: &Generation) -> ChunkSealer {
        ChunkSealer {
            prk: secret.key().with_seed(|seed| extract(SITE_SALT, seed)),
            generation: generation.clone(),
        }
    }

    pub(crate) fn generation(&self) -> &Generation {
        &self.generation
    }

    /// Turns a piece into its sealed chunk, in place. Returns the identifier
    /// of the chunk and its key.
    ///
    /// The padding, the hash, the key and the encryption are about the same
    /// buffer and belong together: see the top of this module.
    pub(crate) fn seal(&self, buffer: &mut Vec<u8>) -> Result<(ContentId, ChunkKey), NetworkError> {
        let Some(padded) = pad_len(buffer.len()) else {
            return Err(NetworkError::new(
                NetworkCode::SealLengthInvalid,
                format!("a piece of {} bytes cannot be sealed", buffer.len()),
            ));
        };
        buffer.resize(padded, 0);
        let hash = Zeroizing::new(sha_256(&[buffer.as_slice()]));
        // At most the size of a chunk, so it fits.
        let len = (padded as u32).to_be_bytes();
        let key = expand(
            &self.prk,
            &[b"chunk-key", &[0], &self.generation.0, &len, &hash[..]],
        );
        encrypt(&key, NO_NONCE, CHUNK_CONTEXT, buffer);
        Ok((ContentId::of(buffer), ChunkKey(Secret(*key))))
    }
}

/// Opens a sealed chunk that holds a piece of `len` bytes. The caller has
/// compared the bytes with their identifier.
pub(crate) fn open_chunk(
    bytes: &[u8],
    key: &ChunkKey,
    len: usize,
) -> Result<Zeroizing<Vec<u8>>, NetworkError> {
    if sealed_len(len) != Some(bytes.len() as u64) {
        return Err(not_opened("a chunk has another length than its piece"));
    }
    let mut buffer = Zeroizing::new(bytes.to_vec());
    decrypt(&key.0.0, NO_NONCE, CHUNK_CONTEXT, &mut buffer)
        .ok_or_else(|| not_opened("a chunk does not open with the key in its manifest"))?;
    if buffer.iter().skip(len).any(|byte| *byte != 0) {
        return Err(not_opened("the padding of a chunk is not zero"));
    }
    buffer.truncate(len);
    Ok(buffer)
}

// ----- Epochs and heads ---------------------------------------------------

/// What is derived from the read key of an epoch.
pub(crate) struct EpochKeys {
    prk: hkdf::Prk,
    site: SiteId,
    epoch: u64,
}

impl EpochKeys {
    pub(crate) fn new(key: &ReadKey, site: &SiteId, epoch: u64) -> EpochKeys {
        EpochKeys {
            prk: extract(EPOCH_SALT, key.as_bytes()),
            site: *site,
            epoch,
        }
    }

    fn derive(&self, label: &[u8], more: &[&[u8]]) -> Zeroizing<[u8; 32]> {
        let epoch = self.epoch.to_be_bytes();
        let mut info: Vec<&[u8]> = vec![label, &[0], self.site.as_bytes(), &epoch];
        info.extend_from_slice(more);
        expand(&self.prk, &info)
    }

    pub(crate) fn commitment(&self) -> [u8; 32] {
        *self.derive(b"commit", &[])
    }

    fn head_key(&self, seq: u64, salt: &[u8]) -> Zeroizing<[u8; 32]> {
        self.derive(b"head-key", &[&seq.to_be_bytes(), salt])
    }

    fn head_context(&self, seq: u64) -> Vec<u8> {
        let mut context = HEAD_CONTEXT.to_vec();
        context.push(0);
        context.extend_from_slice(self.site.as_bytes());
        context.extend_from_slice(&self.epoch.to_be_bytes());
        context.extend_from_slice(&seq.to_be_bytes());
        context
    }

    /// Seals the text of a head for the version with this number.
    pub(crate) fn seal_head(&self, seq: u64, text: &[u8]) -> Result<Vec<u8>, NetworkError> {
        let len = u32::try_from(text.len())
            .ok()
            .filter(|_| text.len() <= HEAD_TEXT - 4)
            .ok_or_else(|| {
                NetworkError::new(
                    NetworkCode::SealFormInvalid,
                    format!("the head has {} bytes of text", text.len()),
                )
            })?;
        let room = HEAD_TEXT + TAG_LEN;
        let mut buffer: Zeroizing<Vec<u8>> = Zeroizing::new(Vec::with_capacity(room));
        buffer.extend_from_slice(&len.to_be_bytes());
        buffer.extend_from_slice(text);
        buffer.resize(HEAD_TEXT, 0);

        let salt_key = self.derive(b"head-salt", &[]);
        let salt_key = hmac::Key::new(hmac::HMAC_SHA256, &salt_key[..]);
        let mut context = hmac::Context::with_key(&salt_key);
        context.update(&seq.to_be_bytes());
        context.update(&buffer);
        let salt = context.sign();

        let key = self.head_key(seq, salt.as_ref());
        encrypt(&key, NO_NONCE, &self.head_context(seq), &mut buffer);
        let mut head = Vec::with_capacity(HEAD_SIZE);
        head.extend_from_slice(salt.as_ref());
        head.extend_from_slice(&buffer);
        Ok(head)
    }

    /// Opens a head and returns its text without the length and the padding.
    /// The caller has compared the bytes with their identifier.
    pub(crate) fn open_head(
        &self,
        seq: u64,
        head: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, NetworkError> {
        if head.len() != HEAD_SIZE {
            return Err(NetworkError::new(
                NetworkCode::SealFormInvalid,
                format!("the head has {} bytes", head.len()),
            ));
        }
        let (salt, sealed) = head.split_at(SALT_LEN);
        let key = self.head_key(seq, salt);
        let mut buffer = Zeroizing::new(sealed.to_vec());
        decrypt(&key, NO_NONCE, &self.head_context(seq), &mut buffer)
            .ok_or_else(|| not_opened("the head does not open with the read key"))?;
        head_text(&buffer).map(|text| Zeroizing::new(text.to_vec()))
    }
}

/// The JSON in the padded text of a head.
pub(crate) fn head_text(padded: &[u8]) -> Result<&[u8], NetworkError> {
    let invalid = || {
        NetworkError::new(
            NetworkCode::SealFormInvalid,
            "the length in the head is not possible",
        )
    };
    let (len, rest) = padded.split_first_chunk::<4>().ok_or_else(invalid)?;
    let len = usize::try_from(u32::from_be_bytes(*len)).map_err(|_| invalid())?;
    let (text, padding) = rest.split_at_checked(len).ok_or_else(invalid)?;
    if padding.iter().any(|byte| *byte != 0) {
        return Err(not_opened("the padding of the head is not zero"));
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::encoding::hex_decode;
    use crate::testing::site_secret;

    fn hex(text: &str) -> Vec<u8> {
        hex_decode(text).expect("hexadecimal")
    }

    fn sealer(site: u8, generation: u8) -> ChunkSealer {
        ChunkSealer::new(&site_secret(site), &Generation([generation; 16]))
    }

    fn seal(sealer: &ChunkSealer, piece: &[u8]) -> (Vec<u8>, ContentId, ChunkKey) {
        let mut buffer = piece.to_vec();
        let (id, key) = sealer.seal(&mut buffer).expect("sealed");
        assert_eq!(ContentId::of(&buffer), id);
        (buffer, id, key)
    }

    #[test]
    fn chacha20_poly1305_matches_rfc_8439_section_2_8_2() {
        let mut key = [0u8; 32];
        for (byte, value) in key.iter_mut().zip(0x80u8..) {
            *byte = value;
        }
        let nonce: [u8; 12] = hex_decode_array("070000004041424344454647").expect("twelve bytes");
        let context = hex("50515253c0c1c2c3c4c5c6c7");
        let text: &[u8] = b"Ladies and Gentlemen of the class of '99: If I could offer you \
                            only one tip for the future, sunscreen would be it.";
        let mut buffer = text.to_vec();
        encrypt(&key, nonce, &context, &mut buffer);
        let expected = hex(
            "d31a8d34648e60db7b86afbc53ef7ec2a4aded51296e08fea9e2b5a736ee62d6\
             3dbea45e8ca9671282fafb69da92728b1a71de0a9e060b2905d6a5b67ecd3b36\
             92ddbd7f2d778b8c9803aee328091b58fab324e4fad675945585808b4831d7bc\
             3ff4def08e4b7a9de576d26586cec64b6116\
             1ae10b594f09e26a7e902ecbd0600691",
        );
        assert_eq!(buffer, expected);
        assert_eq!(decrypt(&key, nonce, &context, &mut buffer), Some(()));
        assert_eq!(buffer, text);
        // One wrong bit anywhere, and it does not open.
        for position in [0, 50, expected.len() - 1] {
            let mut wrong = expected.clone();
            wrong[position] ^= 1;
            assert_eq!(decrypt(&key, nonce, &context, &mut wrong), None);
        }
        let mut other = expected.clone();
        assert_eq!(decrypt(&key, nonce, b"other", &mut other), None);
        assert_eq!(decrypt(&key, nonce, &context, &mut vec![0; 15]), None);
    }

    #[test]
    fn hkdf_matches_rfc_5869_appendix_a_1() {
        let prk = extract(&hex("000102030405060708090a0b0c"), &[0x0b; 22]);
        // The first 32 of the 42 bytes in the RFC. They do not depend on how
        // many are asked for.
        let expected = "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf";
        let whole = expand(&prk, &[&hex("f0f1f2f3f4f5f6f7f8f9")]);
        assert_eq!(hex_encode(&whole[..]), expected);
        // In pieces it is the same.
        let pieces = expand(&prk, &[&hex("f0f1f2"), &[], &hex("f3f4f5f6f7f8f9")]);
        assert_eq!(pieces, whole);
    }

    #[test]
    fn pad_len_gives_129_lengths_and_never_less_than_the_input() {
        let mut lengths: BTreeSet<usize> = BTreeSet::new();
        let mut before = 0;
        for len in 1..=CHUNK_SIZE {
            let padded = pad_len(len).expect("a length");
            assert!(padded >= len && padded >= before, "{len}");
            assert_eq!(pad_len(padded), Some(padded), "{len}");
            // At most 6.25 % above the floor.
            if len > MIN_PADDED {
                assert!((padded - len) * 16 < len, "{len}");
            }
            before = padded;
            lengths.insert(padded);
        }
        assert_eq!(lengths.len(), 129);
        assert_eq!(lengths.first(), Some(&MIN_PADDED));
        assert_eq!(lengths.last(), Some(&CHUNK_SIZE));
        assert_eq!(pad_len(0), None);
        assert_eq!(pad_len(CHUNK_SIZE + 1), None);
        // Exactly these lengths, with the tag, are taken from others.
        let allowed: BTreeSet<usize> = (0..CHUNK_SIZE as u64 + 100)
            .filter(|len| is_sealed_len(*len))
            .map(|len| len as usize - TAG_LEN)
            .collect();
        assert_eq!(allowed, lengths);
        assert!(!is_sealed_len(u64::MAX));
    }

    #[test]
    fn two_inputs_that_differ_only_in_padding_never_share_a_key() {
        let sealer = sealer(1, 1);
        // The same first bytes, and zeros that are content or padding.
        let mut seen: Vec<(Vec<u8>, ChunkKey)> = Vec::new();
        for len in [1, 2, 4095, 4096, 4097, 4352, 4353, 8192, 8193] {
            let mut piece = vec![0u8; len];
            piece[0] = 7;
            let (blob, _, key) = seal(&sealer, &piece);
            for (other, other_key) in &seen {
                // One key for one text: they have both in common or neither.
                assert_eq!(*other == blob, *other_key == key, "{len}");
                assert_eq!(other.len() == blob.len(), *other_key == key, "{len}");
            }
            seen.push((blob, key));
        }
    }

    #[test]
    fn the_same_chunk_seals_to_the_same_blob_and_a_changed_one_does_not() {
        let sealer = sealer(1, 1);
        let piece = vec![9u8; 5000];
        let (blob, id, key) = seal(&sealer, &piece);
        assert_eq!(seal(&sealer, &piece), (blob.clone(), id, key.clone()));
        for position in [0, 2500, 4999] {
            let mut changed = piece.clone();
            changed[position] ^= 1;
            let (_, other_id, other_key) = seal(&sealer, &changed);
            assert_ne!(other_id, id);
            assert_ne!(other_key, key);
        }
        let opened = open_chunk(&blob, &key, piece.len()).expect("opened");
        assert_eq!(*opened, piece);
    }

    #[test]
    fn a_chunk_of_another_site_with_the_same_plaintext_has_another_identifier() {
        let (_, id, key) = seal(&sealer(1, 1), b"the same");
        let (_, other_site, site_key) = seal(&sealer(2, 1), b"the same");
        let (_, other_generation, generation_key) = seal(&sealer(1, 2), b"the same");
        assert_ne!(id, other_site);
        assert_ne!(id, other_generation);
        assert_ne!(other_site, other_generation);
        assert!(key != site_key && key != generation_key && site_key != generation_key);
    }

    #[test]
    fn pieces_of_every_length_near_a_boundary_come_back() {
        let sealer = sealer(1, 1);
        let mut lengths: BTreeSet<usize> = [1, 4095, 4096, 4097].into();
        // Both sides of every step would take minutes without optimisation;
        // these are the first and last steps of each size.
        for exponent in 12..=18 {
            let power = 1usize << exponent;
            for near in [power - 1, power, power + 1] {
                if let Some(padded) = pad_len(near) {
                    lengths.extend([near, padded, (padded + 1).min(CHUNK_SIZE)]);
                }
            }
        }
        lengths.extend([CHUNK_SIZE - 1, CHUNK_SIZE]);
        for len in lengths {
            let piece: Vec<u8> = (0..len).map(|index| (index % 251) as u8 | 1).collect();
            let (blob, _, key) = seal(&sealer, &piece);
            assert_eq!(Some(blob.len() as u64), sealed_len(len));
            assert_eq!(*open_chunk(&blob, &key, len).expect("opened"), piece);
            // The manifest cannot say one byte less: that byte is not zero.
            if len > 1 {
                let error = open_chunk(&blob, &key, len - 1).expect_err("refused");
                assert_eq!(error.code, NetworkCode::SealNotOpened, "{len}");
            }
        }
        for len in [0, CHUNK_SIZE + 1] {
            let error = sealer.seal(&mut vec![0; len]).expect_err("refused");
            assert_eq!(error.code, NetworkCode::SealLengthInvalid);
        }
    }

    #[test]
    fn a_chunk_that_was_altered_does_not_open() {
        let sealer = sealer(1, 1);
        let (blob, _, key) = seal(&sealer, b"text");
        let (other, _, other_key) = seal(&sealer, b"other text");
        let refused = |bytes: &[u8], key: &ChunkKey| {
            let error = open_chunk(bytes, key, 4).expect_err("refused");
            assert_eq!(error.code, NetworkCode::SealNotOpened);
        };
        for position in [0, 4096, blob.len() - 1] {
            let mut altered = blob.clone();
            altered[position] ^= 0x80;
            refused(&altered, &key);
        }
        refused(&blob[..blob.len() - 1], &key);
        refused(&[blob.as_slice(), &[0]].concat(), &key);
        refused(&[], &key);
        refused(&blob, &other_key);
        refused(&other, &key);
    }

    #[test]
    fn a_head_opens_for_its_site_epoch_and_number_only() {
        let site = site_secret(1).site_id();
        let key = ReadKey::from_bytes([5; 32]);
        let keys = EpochKeys::new(&key, &site, 2);
        let head = keys.seal_head(7, b"{}").expect("sealed");
        assert_eq!(head.len(), HEAD_SIZE);
        assert_eq!(*keys.open_head(7, &head).expect("opened"), b"{}");
        let other_site = site_secret(2).site_id();
        let other_key = ReadKey::from_bytes([6; 32]);
        for (keys, seq) in [
            (&keys, 8),
            (&EpochKeys::new(&key, &site, 3), 7),
            (&EpochKeys::new(&key, &other_site, 2), 7),
            (&EpochKeys::new(&other_key, &site, 2), 7),
        ] {
            let error = keys.open_head(seq, &head).expect_err("refused");
            assert_eq!(error.code, NetworkCode::SealNotOpened);
        }
        for position in [0, 31, 32, HEAD_SIZE - 1] {
            let mut altered = head.clone();
            altered[position] ^= 1;
            assert!(keys.open_head(7, &altered).is_err(), "{position}");
        }
        let error = keys.open_head(7, &head[1..]).expect_err("refused");
        assert_eq!(error.code, NetworkCode::SealFormInvalid);
        // What fits, fits exactly.
        assert!(keys.seal_head(7, &vec![b'x'; HEAD_TEXT - 4]).is_ok());
        assert!(keys.seal_head(7, &vec![b'x'; HEAD_TEXT - 3]).is_err());
    }

    #[test]
    fn a_second_attempt_at_one_version_number_never_reuses_a_head_key() {
        let site = site_secret(1).site_id();
        let keys = EpochKeys::new(&ReadKey::from_bytes([5; 32]), &site, 1);
        let first = keys.seal_head(3, b"first").expect("sealed");
        let second = keys.seal_head(3, b"second").expect("sealed");
        assert_ne!(first[..SALT_LEN], second[..SALT_LEN]);
        let key_of = |head: &[u8]| keys.head_key(3, &head[..SALT_LEN]);
        assert_ne!(key_of(&first), key_of(&second));
        assert_ne!(first[SALT_LEN..], second[SALT_LEN..]);
        // The same head again is the same blob, and shows nothing new.
        assert_eq!(keys.seal_head(3, b"first").expect("sealed"), first);
    }

    #[test]
    fn the_text_of_a_head_is_read_strictly() {
        assert_eq!(head_text(&[0, 0, 0, 1, 7, 0, 0]), Ok(&[7u8][..]));
        assert_eq!(head_text(&[0, 0, 0, 0]), Ok(&[][..]));
        for wrong in [
            &[][..],
            &[0, 0, 0],
            &[0, 0, 0, 1],
            &[255, 255, 255, 255, 1],
            &[0, 0, 0, 1, 7, 0, 1],
        ] {
            assert!(head_text(wrong).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn the_keys_are_those_of_the_independent_reference() {
        let vectors = include_str!("../tests/vectors/sealing.json");
        let vectors: serde_json::Value = serde_json::from_str(vectors).expect("JSON");
        let pairs = vectors["pad_edges"].as_array().expect("pairs");
        assert!(pairs.len() > 200);
        for pair in pairs {
            let number = |at: usize| pair[at].as_u64().expect("a number") as usize;
            assert_eq!(pad_len(number(0)), Some(number(1)), "{pair}");
        }
        let lengths: BTreeSet<usize> = (1..=CHUNK_SIZE).filter_map(pad_len).collect();
        let lengths = serde_json::to_value(lengths).expect("JSON");
        assert_eq!(lengths, vectors["pad_lengths"]);

        let text = |value: &serde_json::Value| value.as_str().expect("text").to_owned();
        let seed = |value: &serde_json::Value| {
            let seed = hex_decode_array(&text(value)).expect("a seed");
            SiteSecret::from_seed(seed)
        };
        let generation = |value: &serde_json::Value| {
            Generation(hex_decode_array(&text(value)).expect("a generation"))
        };
        let expected = &vectors["small_chunk"];
        let piece = hex(&text(&expected["plaintext"]));
        let site = seed(&vectors["site_seed"]);
        let first = generation(&vectors["version"]["gen"]);
        let (blob, id, key) = seal(&ChunkSealer::new(&site, &first), &piece);
        assert_eq!(hex_encode(&blob), text(&expected["blob"]));
        assert_eq!(id.to_string(), text(&expected["id"]));
        assert_eq!(hex_encode(&key.0.0), text(&expected["key"]));

        let other = &vectors["other_site_chunk"];
        let sealer = ChunkSealer::new(&seed(&other["site_seed"]), &first);
        let (_, id, _) = seal(&sealer, &piece);
        assert_eq!(id.to_string(), text(&other["id"]));
        let other = &vectors["other_gen_chunk"];
        let sealer = ChunkSealer::new(&site, &generation(&other["gen"]));
        let (_, id, _) = seal(&sealer, &piece);
        assert_eq!(id.to_string(), text(&other["id"]));

        for name in ["version", "again", "hello", "wide"] {
            let expected = &vectors[name];
            let key = hex_decode_array(&text(&expected["read_key"])).expect("a key");
            let epoch = expected["epoch"].as_u64().expect("a number");
            let seq = expected["seq"].as_u64().expect("a number");
            let keys = EpochKeys::new(&ReadKey::from_bytes(key), &site.site_id(), epoch);
            let commitment = hex_encode(&keys.commitment());
            assert_eq!(commitment, text(&expected["commit"]), "{name}");
            let head = keys.seal_head(seq, text(&expected["head_text"]).as_bytes());
            let head = head.expect("sealed");
            assert_eq!(ContentId::of(&head).to_string(), text(&expected["head_id"]));
            let salt = &head[..SALT_LEN];
            assert_eq!(hex_encode(salt), text(&expected["head_salt"]), "{name}");
            let head_key = hex_encode(&keys.head_key(seq, salt)[..]);
            assert_eq!(head_key, text(&expected["head_key"]), "{name}");
        }
    }

    #[test]
    fn nothing_secret_is_shown() {
        let key = ReadKey::from_bytes([0xab; 32]);
        let random = SealRandom::from_bytes([0xab; 48]);
        let generation = random.generation();
        for shown in [
            format!("{key:?}"),
            format!("{random:?}"),
            format!("{generation:?}"),
            format!("{:?}", ChunkKey(Secret([0xab; 32]))),
        ] {
            assert!(!shown.contains("ab") && !shown.contains("171"), "{shown}");
        }
        assert_eq!(random.read_key(), key);
        let json = serde_json::to_string(&key).expect("written");
        assert_eq!(json, format!("\"{}\"", "ab".repeat(32)));
        assert_eq!(serde_json::from_str::<ReadKey>(&json).ok(), Some(key));
        for wrong in ["\"AB\"", "\"\"", "7"] {
            assert!(serde_json::from_str::<ReadKey>(wrong).is_err());
        }
        let upper = json.to_uppercase();
        assert!(serde_json::from_str::<ReadKey>(&upper).is_err());
    }
}
