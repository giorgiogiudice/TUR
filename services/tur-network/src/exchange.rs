// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! What nodes say to each other about blobs, sites and hosting.
//!
//! The node that opened a stream asks, and the other one answers, in the
//! order of the questions. Who may ask what is in [`crate::admission`].
//!
//! # `tur/blob/1`
//!
//! [`BlobRequest::Want`] is answered with [`BlobReply::Have`] and then one
//! frame with exactly the bytes of the blob, or with [`BlobReply::Missing`].
//! A node hands out only what is reachable from one of its pins. Whoever asks
//! verifies every blob before it stores it.
//!
//! # `tur/key/1`
//!
//! [`KeyRequest::Want`] is answered with [`KeyReply::Grant`] or
//! [`KeyReply::None`], and [`KeyRequest::Have`] is not. A grant holds the read
//! key of a sealed site in the clear: the connection it travels on is what
//! protects it. **A key is in no other message, and never in an
//! [`Envelope`]**, which anybody may pass on. It is not signed, because it is
//! compared with the record of the site, which is.
//!
//! # `tur/site/1`
//!
//! [`SiteRequest::Latest`] and [`SiteRequest::Providers`] have an answer,
//! [`SiteRequest::Announce`] and [`SiteRequest::Withdraw`] have none.
//!
//! # `tur/host/1`
//!
//! The publisher asks the host. After [`HostRequest::Offer`] the host says
//! [`HostReply::Accept`] or [`HostReply::Refuse`]. If it accepts, it fetches
//! the site from the publisher over `tur/blob/1` when it has room, so nobody
//! ever sends it bytes it did not ask for, and then says
//! [`HostReply::Stored`], or [`HostReply::Refuse`] if it gave up. There is at
//! most one offer under way on a stream.
//!
//! [`HostRequest::Challenge`] is answered with [`HostReply::Proof`] or
//! [`HostReply::Missing`], also while an offer is under way. The challenges of
//! one audit ([`crate::hosting::AUDIT_BLOBS`] at most) are sent together and
//! answered in their order. The next audit begins after the last answer.
//!
//! # What an answered challenge shows
//!
//! The proof is the hash of a number the challenger has just drawn and the
//! bytes of the blob, so it cannot be prepared. It shows that at that moment
//! the host **could read that blob**, from its own disk or from somewhere
//! else. It does not show
//!
//! * that the host will still have it tomorrow, or has the rest of the site;
//! * that the host keeps it itself. It may have fetched it from another holder
//!   just then. The challenger does not give it to the host while it waits
//!   for the answers, but others may. So two hosts that answer may share one
//!   copy;
//! * that two hosts are two computers, or two disks, or in two places.
//!
//! Many challenges for random blobs over time make a host that keeps only a
//! part likely to be noticed ([`crate::hosting`] has the numbers). The other
//! two are beyond what this can show.

use serde::{Deserialize, Serialize};

use crate::content::{ContentId, sha_256};
use crate::encoding::hex_encode;
use crate::envelope::Envelope;
use crate::identity::NodeId;
use crate::seal::ReadKey;
use crate::site::SiteId;

/// The most nodes an answer about providers may name.
pub const MAX_PROVIDERS: usize = 1024;

/// A question on `tur/blob/1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum BlobRequest {
    /// Asks for a blob.
    Want {
        /// The blob.
        id: ContentId,
    },
}

/// An answer on `tur/blob/1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum BlobReply {
    /// The next frame is the blob.
    Have {
        /// The blob.
        id: ContentId,
        /// Its length in bytes, which is that of the next frame.
        len: u64,
    },
    /// The node does not have the blob, or does not give it out.
    Missing {
        /// The blob.
        id: ContentId,
    },
}

/// A question or statement on `tur/site/1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum SiteRequest {
    /// There is a new version. Not answered.
    Announce {
        /// The signed [`crate::site::SiteRecord`].
        record: Envelope,
    },
    /// Asks for the newest version the other node has completely.
    Latest {
        /// The site.
        site: SiteId,
    },
    /// Asks who has the newest version.
    Providers {
        /// The site.
        site: SiteId,
    },
    /// The publisher has withdrawn versions. Not answered.
    Withdraw {
        /// The signed [`crate::site::SiteWithdrawal`].
        withdrawal: Envelope,
    },
}

/// An answer on `tur/site/1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum SiteReply {
    /// The newest version.
    Record {
        /// The signed [`crate::site::SiteRecord`].
        record: Envelope,
    },
    /// The node has no version of the site, or does not say so.
    Unknown {},
    /// Nodes that have the newest version the answering node has: itself, and
    /// for a node of the same person also the hosts it knows of. Empty if it
    /// has none.
    Providers {
        /// The nodes.
        nodes: Vec<NodeId>,
    },
}

/// A question on `tur/host/1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum HostRequest {
    /// Asks the other node to keep a version of a site.
    Offer {
        /// The signed [`crate::site::SiteRecord`].
        record: Envelope,
        /// How many bytes it is, each blob counted once. The host gives up if
        /// it turns out to be more.
        bytes: u64,
    },
    /// Asks for a proof that the host has a blob.
    Challenge {
        /// The blob.
        id: ContentId,
        /// 32 random hexadecimal digits.
        nonce: String,
    },
}

/// An answer on `tur/host/1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum HostReply {
    /// The host is going to fetch what was offered.
    Accept {},
    /// The host does not keep what was offered.
    Refuse {
        /// Always [`crate::NetworkCode::HostRefused`]: why is not told.
        code: String,
    },
    /// The host has every blob of the version and has verified each.
    Stored {
        /// The tree manifest of the version.
        root: ContentId,
    },
    /// The answer to a challenge.
    Proof {
        /// 64 hexadecimal digits ([`proof_digest`]).
        digest: String,
    },
    /// The host does not have the blob.
    Missing {},
}

/// A question or statement on `tur/key/1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum KeyRequest {
    /// The other node may ask for this key. Not answered.
    Have {
        /// The sealed site.
        site: SiteId,
        /// The epoch of the key.
        epoch: u64,
    },
    /// Asks for a key.
    Want {
        /// The sealed site.
        site: SiteId,
        /// The epoch of the key.
        epoch: u64,
    },
}

/// An answer on `tur/key/1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum KeyReply {
    /// The key.
    Grant {
        /// The sealed site.
        site: SiteId,
        /// The epoch of the key.
        epoch: u64,
        /// The read key. The debug form does not show it.
        key: ReadKey,
        /// A signed [`crate::site::SiteRecord`] of that site and epoch, to
        /// compare the key with.
        record: Envelope,
    },
    /// The key is not given. Why is not told.
    None {
        /// The sealed site.
        site: SiteId,
        /// The epoch of the key.
        epoch: u64,
    },
}

/// The proof for a blob: the SHA-256 hash of the 16 bytes of the challenge and
/// the bytes of the blob, in hexadecimal.
pub fn proof_digest(nonce: &[u8; 16], blob: &[u8]) -> String {
    hex_encode(&sha_256(&[nonce, blob]))
}

#[cfg(test)]
mod tests {
    use serde::de::DeserializeOwned;

    use super::*;
    use crate::testing::{secret, site_secret};
    use crate::wire::{decode_body, encode_body};

    fn check<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(value: &T, text: &str) {
        let body = encode_body(value).expect("encoded");
        assert_eq!(String::from_utf8_lossy(&body), text);
        assert_eq!(decode_body::<T>(&body).as_ref(), Ok(value));
        let more = text.replacen('{', "{\"more\":1,", 1);
        assert!(decode_body::<T>(more.as_bytes()).is_err(), "{more}");
    }

    #[test]
    fn the_messages_have_their_form() {
        let id = ContentId::of(b"x");
        let site = site_secret(1).site_id();
        let node = secret(2).node_id();
        check(
            &BlobRequest::Want { id },
            &format!("{{\"type\":\"want\",\"id\":\"{id}\"}}"),
        );
        check(
            &BlobReply::Have { id, len: 7 },
            &format!("{{\"type\":\"have\",\"id\":\"{id}\",\"len\":7}}"),
        );
        check(
            &BlobReply::Missing { id },
            &format!("{{\"type\":\"missing\",\"id\":\"{id}\"}}"),
        );
        check(
            &SiteRequest::Latest { site },
            &format!("{{\"type\":\"latest\",\"site\":\"{site}\"}}"),
        );
        check(
            &SiteRequest::Providers { site },
            &format!("{{\"type\":\"providers\",\"site\":\"{site}\"}}"),
        );
        check(
            &SiteReply::Providers { nodes: vec![node] },
            &format!("{{\"type\":\"providers\",\"nodes\":[\"{node}\"]}}"),
        );
        check(&SiteReply::Unknown {}, "{\"type\":\"unknown\"}");
        check(&HostReply::Accept {}, "{\"type\":\"accept\"}");
        check(&HostReply::Missing {}, "{\"type\":\"missing\"}");
        check(
            &HostReply::Stored { root: id },
            &format!("{{\"type\":\"stored\",\"root\":\"{id}\"}}"),
        );
    }

    #[test]
    fn the_messages_about_keys_have_their_form() {
        let site = site_secret(1).site_id();
        check(
            &KeyRequest::Have { site, epoch: 2 },
            &format!("{{\"type\":\"have\",\"site\":\"{site}\",\"epoch\":2}}"),
        );
        check(
            &KeyRequest::Want { site, epoch: 2 },
            &format!("{{\"type\":\"want\",\"site\":\"{site}\",\"epoch\":2}}"),
        );
        check(
            &KeyReply::None { site, epoch: 2 },
            &format!("{{\"type\":\"none\",\"site\":\"{site}\",\"epoch\":2}}"),
        );
        let record = Envelope::seal(&secret(1), "test", &1).expect("sealed");
        let envelope = serde_json::to_string(&record).expect("written");
        let grant = KeyReply::Grant {
            site,
            epoch: 2,
            key: ReadKey::from_bytes([0xab; 32]),
            record,
        };
        let digits = "ab".repeat(32);
        check(
            &grant,
            &format!(
                "{{\"type\":\"grant\",\"site\":\"{site}\",\"epoch\":2,\"key\":\"{digits}\",\
                 \"record\":{envelope}}}"
            ),
        );
        assert!(!format!("{grant:?}").contains(&digits));
    }

    #[test]
    fn a_signed_record_travels_inside_a_message() {
        let record = Envelope::seal(&secret(1), "test", &"\"é\n").expect("sealed");
        let request = HostRequest::Offer {
            record: record.clone(),
            bytes: u64::MAX,
        };
        let body = encode_body(&request).expect("encoded");
        assert_eq!(decode_body::<HostRequest>(&body), Ok(request));
        let request = SiteRequest::Announce { record };
        let body = encode_body(&request).expect("encoded");
        assert_eq!(decode_body::<SiteRequest>(&body), Ok(request));
    }

    #[test]
    fn a_proof_depends_on_the_number_and_the_bytes() {
        // SHA-256 of sixteen zero bytes and "abc".
        let digest = proof_digest(&[0; 16], b"abc");
        assert_eq!(digest.len(), 64);
        assert_eq!(digest, proof_digest(&[0; 16], b"abc"));
        assert_ne!(digest, proof_digest(&[1; 16], b"abc"));
        assert_ne!(digest, proof_digest(&[0; 16], b"abd"));
        let mut whole = vec![0u8; 16];
        whole.extend_from_slice(b"abc");
        assert_eq!(digest, hex_encode(&ContentId::of(&whole).as_bytes()[1..]));
    }
}
