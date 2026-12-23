// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The one signed container every signed statement travels in.
//!
//! ```json
//! {"v":1,"kind":"<kind>","payload":"<JSON text>","signer":"<node>","sig":"<128 hex>"}
//! ```
//!
//! The payload is carried as a string and signed as exactly that string, so
//! there is no canonical form of JSON to agree on. The signature covers
//! `tur-network/1`, a zero byte, the kind, a zero byte and the payload. The
//! prefix keeps these signatures apart from any other use of the key, and the
//! kind keeps a statement made for one purpose from being used for another. A
//! kind consists of lowercase letters, digits and hyphens only, so the zero
//! byte after it is always the first one and the two can never run together.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::codes::{NetworkCode, NetworkError};
use crate::encoding::{hex_decode_array, hex_encode};
use crate::files::place;
use crate::identity::{NodeId, NodeSecret, verify};

/// The version of the container.
pub const ENVELOPE_VERSION: u32 = 1;

/// The largest payload, in bytes.
pub const MAX_PAYLOAD: usize = 64 * 1024;

const DOMAIN: &[u8] = b"tur-network/1\0";

/// A signed statement as it is sent and stored.
///
/// Nothing in it may be relied on before [`Envelope::open`] has verified it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    v: u32,
    kind: String,
    payload: String,
    signer: NodeId,
    sig: String,
}

impl Envelope {
    /// Signs a statement of this kind.
    ///
    /// # Errors
    ///
    /// * [`NetworkCode::EnvelopeKind`]: the kind is empty or has a character
    ///   other than `a-z`, `0-9` and `-`.
    /// * [`NetworkCode::EnvelopeInvalid`]: the statement is not expressible
    ///   as JSON.
    /// * [`NetworkCode::EnvelopeTooLarge`]: it is above [`MAX_PAYLOAD`].
    pub fn seal<T: Serialize>(
        secret: &NodeSecret,
        kind: &str,
        statement: &T,
    ) -> Result<Envelope, NetworkError> {
        check_kind(kind)?;
        let payload = serde_json::to_string(statement).map_err(|error| {
            NetworkError::new(
                NetworkCode::EnvelopeInvalid,
                format!("the statement cannot be written as JSON{}", place(&error)),
            )
        })?;
        check_size(&payload)?;
        let sig = hex_encode(&secret.sign(&signed_bytes(kind, &payload)));
        Ok(Envelope {
            v: ENVELOPE_VERSION,
            kind: kind.to_owned(),
            payload,
            signer: secret.node_id(),
            sig,
        })
    }

    /// Verifies the envelope and parses the statement in it. Returns the node
    /// that signed it and the statement.
    ///
    /// Whether that node may make the statement is for the caller to decide.
    ///
    /// # Errors
    ///
    /// In the order of the checks: [`NetworkCode::EnvelopeInvalid`] for
    /// another version, [`NetworkCode::EnvelopeTooLarge`],
    /// [`NetworkCode::EnvelopeKind`], [`NetworkCode::EnvelopeSignature`], and
    /// [`NetworkCode::EnvelopeInvalid`] for a payload of the wrong form.
    pub fn open<T: DeserializeOwned>(
        &self,
        expected_kind: &str,
    ) -> Result<(NodeId, T), NetworkError> {
        if self.v != ENVELOPE_VERSION {
            return Err(NetworkError::new(
                NetworkCode::EnvelopeInvalid,
                format!("envelope version {} is not known", self.v),
            ));
        }
        check_size(&self.payload)?;
        check_kind(&self.kind)?;
        if self.kind != expected_kind {
            return Err(NetworkError::new(
                NetworkCode::EnvelopeKind,
                format!("expected a statement of kind {expected_kind}"),
            ));
        }
        let signature: [u8; 64] = hex_decode_array(&self.sig).ok_or_else(|| {
            NetworkError::new(
                NetworkCode::EnvelopeInvalid,
                "the signature is not 128 hexadecimal digits",
            )
        })?;
        let signed = signed_bytes(&self.kind, &self.payload);
        if !verify(&self.signer, &signed, &signature) {
            return Err(NetworkError::new(
                NetworkCode::EnvelopeSignature,
                format!("the signature is not one of node {}", self.signer),
            ));
        }
        let statement: T = serde_json::from_str(&self.payload).map_err(|error| {
            NetworkError::new(
                NetworkCode::EnvelopeInvalid,
                format!("not a statement of kind {expected_kind}{}", place(&error)),
            )
        })?;
        Ok((self.signer, statement))
    }

    /// The kind the envelope names. Not verified.
    pub fn kind(&self) -> &str {
        &self.kind
    }

    /// The signer the envelope names. Not verified.
    pub fn claimed_signer(&self) -> NodeId {
        self.signer
    }
}

fn check_kind(kind: &str) -> Result<(), NetworkError> {
    let known = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-';
    if kind.is_empty() || !kind.bytes().all(known) {
        return Err(NetworkError::new(
            NetworkCode::EnvelopeKind,
            "a kind has lowercase letters, digits and hyphens only",
        ));
    }
    Ok(())
}

fn check_size(payload: &str) -> Result<(), NetworkError> {
    if payload.len() > MAX_PAYLOAD {
        return Err(NetworkError::new(
            NetworkCode::EnvelopeTooLarge,
            format!(
                "the payload has {} bytes, the limit is {MAX_PAYLOAD}",
                payload.len()
            ),
        ));
    }
    Ok(())
}

fn signed_bytes(kind: &str, payload: &str) -> Vec<u8> {
    let mut bytes: Vec<u8> = Vec::with_capacity(DOMAIN.len() + kind.len() + 1 + payload.len());
    bytes.extend_from_slice(DOMAIN);
    bytes.extend_from_slice(kind.as_bytes());
    bytes.push(0);
    bytes.extend_from_slice(payload.as_bytes());
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::secret;

    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Statement {
        text: String,
    }

    fn statement(text: &str) -> Statement {
        Statement {
            text: text.to_owned(),
        }
    }

    fn sealed() -> Envelope {
        Envelope::seal(&secret(1), "test-a", &statement("hello")).expect("sealed")
    }

    fn code_of(envelope: &Envelope, kind: &str) -> NetworkCode {
        envelope
            .open::<Statement>(kind)
            .expect_err("the envelope is refused")
            .code
    }

    #[test]
    fn a_statement_survives_the_journey() {
        let text = serde_json::to_string(&sealed()).expect("serialised");
        let read: Envelope = serde_json::from_str(&text).expect("parsed");
        let (signer, opened) = read.open::<Statement>("test-a").expect("opened");
        assert_eq!(signer, secret(1).node_id());
        assert_eq!(opened, statement("hello"));
        assert_eq!(read.kind(), "test-a");
        assert_eq!(read.claimed_signer(), signer);
    }

    #[test]
    fn a_changed_payload_is_refused() {
        let mut envelope = sealed();
        envelope.payload = envelope.payload.replace("hello", "hullo");
        assert_eq!(code_of(&envelope, "test-a"), NetworkCode::EnvelopeSignature);
        // Even white space counts: the text is signed, not its meaning.
        let mut envelope = sealed();
        envelope.payload.push(' ');
        assert_eq!(code_of(&envelope, "test-a"), NetworkCode::EnvelopeSignature);
    }

    #[test]
    fn a_signature_for_one_kind_is_not_one_for_another() {
        let mut envelope = sealed();
        assert_eq!(code_of(&envelope, "test-b"), NetworkCode::EnvelopeKind);
        envelope.kind = "test-b".to_owned();
        assert_eq!(code_of(&envelope, "test-b"), NetworkCode::EnvelopeSignature);
    }

    #[test]
    fn another_signer_is_refused() {
        let mut envelope = sealed();
        envelope.signer = secret(2).node_id();
        assert_eq!(code_of(&envelope, "test-a"), NetworkCode::EnvelopeSignature);
    }

    #[test]
    fn another_version_or_form_is_refused() {
        let mut envelope = sealed();
        envelope.v = 2;
        assert_eq!(code_of(&envelope, "test-a"), NetworkCode::EnvelopeInvalid);
        let mut envelope = sealed();
        envelope.sig.pop();
        assert_eq!(code_of(&envelope, "test-a"), NetworkCode::EnvelopeInvalid);

        let text = serde_json::to_string(&sealed()).expect("serialised");
        let more = text.replace("{\"v\":1", "{\"more\":1,\"v\":1");
        assert_ne!(text, more);
        assert!(serde_json::from_str::<Envelope>(&more).is_err());
    }

    #[test]
    fn a_signed_payload_of_the_wrong_form_is_refused() {
        let envelope = Envelope::seal(&secret(1), "test-a", &7u32).expect("sealed");
        assert_eq!(code_of(&envelope, "test-a"), NetworkCode::EnvelopeInvalid);
    }

    #[test]
    fn an_oversized_payload_is_refused_on_both_sides() {
        let long = statement(&"x".repeat(MAX_PAYLOAD));
        let error = Envelope::seal(&secret(1), "test-a", &long).expect_err("not sealed");
        assert_eq!(error.code, NetworkCode::EnvelopeTooLarge);
        let mut envelope = sealed();
        envelope.payload = "x".repeat(MAX_PAYLOAD + 1);
        assert_eq!(code_of(&envelope, "test-a"), NetworkCode::EnvelopeTooLarge);
    }

    #[test]
    fn a_kind_cannot_hold_the_separator() {
        for kind in ["", "a\0b", "a\n", "a/b", "A", "a b", "é"] {
            let error = Envelope::seal(&secret(1), kind, &1u32).expect_err("refused");
            assert_eq!(error.code, NetworkCode::EnvelopeKind, "{kind:?}");
            // Nor in an envelope that says so and is expected to.
            let mut envelope = sealed();
            envelope.kind = kind.to_owned();
            assert_eq!(code_of(&envelope, kind), NetworkCode::EnvelopeKind);
        }
    }
}
