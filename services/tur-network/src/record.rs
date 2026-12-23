// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! What nodes sign: address records, grants and revocations.
//!
//! Each statement has a kind of its own, travels in an
//! [`Envelope`] and is valid only if it was signed by
//! the node it belongs to.

use std::collections::BTreeMap;
use std::net::SocketAddr;

use serde::{Deserialize, Deserializer, Serialize};

use crate::SCHEMA_VERSION;
use crate::codes::{NetworkCode, NetworkError};
use crate::encoding::hex_decode_array;
use crate::envelope::Envelope;
use crate::files::{check_header, from_document, to_document};
use crate::identity::NodeId;

/// The longest an address record may be valid, in seconds: seven days.
pub const MAX_RECORD_LIFETIME: u64 = 7 * 24 * 60 * 60;

/// How far in the future a record may have been issued, in seconds. Clocks
/// of different computers never agree exactly.
pub const MAX_CLOCK_LEAD: u64 = 10 * 60;

/// The most addresses one record or ticket may hold.
pub const MAX_HINTS: usize = 16;

/// The longest address of a relay, in bytes.
pub const MAX_RELAY_URL: usize = 512;

/// The `kind` of the file that holds the address book.
pub const ADDRESS_BOOK_KIND: &str = "tur-network-address-book";

string_enum! {
    /// Something a trusted node may do.
    pub enum Ability {
        /// Connect at all. Everything else needs it.
        Connect => "connect",
        /// Send messages.
        Message => "message",
        /// Fetch blobs of the sites that are kept here, and ask about them.
        BlobFetch => "blob-fetch",
        /// Have sites kept here, within the limits of the hosting settings.
        BlobStore => "blob-store",
        /// Reserved: not implemented. Synchronise shared data.
        Sync => "sync",
        /// Reserved: not implemented. Run sandboxed work here.
        ComputeRun => "compute-run",
        /// Be given the read keys of the sealed sites that are published here.
        /// It counts for a node of the same person only, and pairing does not
        /// give it.
        SealKeys => "seal-keys",
    }
}

impl<'de> Deserialize<'de> for Ability {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Ability, D::Error> {
        let text = String::deserialize(deserializer)?;
        Ability::from_text(&text).ok_or_else(|| serde::de::Error::custom("not a known ability"))
    }
}

/// One way to reach a node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum AddrHint {
    /// An address the node listens on.
    Direct {
        /// The address and port, for example `192.0.2.7:4433`.
        addr: String,
    },
    /// A relay the node can be reached through.
    Relay {
        /// The address of the relay.
        url: String,
    },
}

impl AddrHint {
    /// Checks the form of the address.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::RecordInvalid`].
    pub fn validate(&self) -> Result<(), NetworkError> {
        match self {
            AddrHint::Direct { addr } => {
                if addr.parse::<SocketAddr>().is_err() {
                    return Err(record_invalid("an address is not an IP address and port"));
                }
            }
            AddrHint::Relay { url } => {
                if !is_relay_url(url) {
                    return Err(record_invalid("the address of a relay is not usable"));
                }
            }
        }
        Ok(())
    }
}

/// Whether a text can be the address of a relay: not empty, at most
/// [`MAX_RELAY_URL`] bytes, printable ASCII without spaces, and of the form
/// `scheme://…`. The transport decides which schemes it supports.
pub fn is_relay_url(url: &str) -> bool {
    let printable = url.bytes().all(|byte| byte.is_ascii_graphic());
    let parts = url.split_once("://");
    url.len() <= MAX_RELAY_URL
        && printable
        && parts.is_some_and(|(scheme, rest)| !scheme.is_empty() && !rest.is_empty())
}

/// Checks a list of addresses: how many there are, and each of them.
///
/// # Errors
///
/// [`NetworkCode::RecordInvalid`].
pub fn validate_hints(hints: &[AddrHint]) -> Result<(), NetworkError> {
    if hints.len() > MAX_HINTS {
        return Err(record_invalid("there are more than 16 addresses"));
    }
    for hint in hints {
        hint.validate()?;
    }
    Ok(())
}

/// Where a node can be reached, said by the node itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddressRecord {
    /// The node the record is about, which must be its signer.
    pub node: NodeId,
    /// Grows with every record of the node. The higher one replaces the
    /// lower one.
    pub seq: u64,
    /// When it was issued, in Unix seconds.
    pub issued_at: u64,
    /// When it stops being valid, in Unix seconds.
    pub expires_at: u64,
    /// Where the node can be reached. May be empty.
    pub hints: Vec<AddrHint>,
}

impl AddressRecord {
    /// The kind of envelope an address record travels in.
    pub const KIND: &'static str = "address-record";

    /// Checks the record against its signer and the time.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::RecordSigner`], [`NetworkCode::RecordTime`] or
    /// [`NetworkCode::RecordInvalid`].
    pub fn validate(&self, signer: &NodeId, now: u64) -> Result<(), NetworkError> {
        if *signer != self.node {
            return Err(NetworkError::new(
                NetworkCode::RecordSigner,
                "an address record must be signed by its own node",
            ));
        }
        if self.issued_at > now.saturating_add(MAX_CLOCK_LEAD) {
            return Err(record_time("the address record was issued in the future"));
        }
        if now >= self.expires_at {
            return Err(record_time("the address record has expired"));
        }
        match self.expires_at.checked_sub(self.issued_at) {
            Some(lifetime) if lifetime <= MAX_RECORD_LIFETIME => {}
            _ => {
                return Err(record_time(
                    "the address record is valid for more than seven days",
                ));
            }
        }
        validate_hints(&self.hints)
    }

    /// Verifies an envelope and the address record in it.
    ///
    /// # Errors
    ///
    /// Those of [`Envelope::open`] and [`AddressRecord::validate`].
    pub fn open(envelope: &Envelope, now: u64) -> Result<AddressRecord, NetworkError> {
        let (signer, record) = envelope.open::<AddressRecord>(AddressRecord::KIND)?;
        record.validate(&signer, now)?;
        Ok(record)
    }
}

/// Permission one node gives another.
///
/// Grants are part of the format; the node does not use them yet. What a peer
/// may do is decided by the trust list alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grant {
    /// The node that gives the permission, which must be the signer.
    pub issuer: NodeId,
    /// The node it is given to.
    pub subject: NodeId,
    /// What it permits.
    pub abilities: Vec<Ability>,
    /// The first moment it is valid, in Unix seconds.
    pub not_before: u64,
    /// The first moment it is no longer valid, in Unix seconds.
    pub not_after: u64,
    /// 32 hexadecimal digits that make each grant different.
    pub nonce: String,
}

impl Grant {
    /// The kind of envelope a grant travels in.
    pub const KIND: &'static str = "grant";

    /// Checks the grant against its signer and the time.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::RecordSigner`], [`NetworkCode::RecordTime`] or
    /// [`NetworkCode::RecordInvalid`].
    pub fn validate(&self, signer: &NodeId, now: u64) -> Result<(), NetworkError> {
        if *signer != self.issuer {
            return Err(NetworkError::new(
                NetworkCode::RecordSigner,
                "a grant must be signed by its issuer",
            ));
        }
        if now < self.not_before || now >= self.not_after {
            return Err(record_time("the grant is not valid at this time"));
        }
        if hex_decode_array::<16>(&self.nonce).is_none() {
            return Err(record_invalid("the nonce is not 32 hexadecimal digits"));
        }
        Ok(())
    }
}

/// The end of the trust one node had in another.
///
/// It goes to the other nodes of the same person, and to nobody else
/// ([`crate::revocation`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Revocation {
    /// The node that revokes, which must be the signer.
    pub issuer: NodeId,
    /// The node that is revoked.
    pub subject: NodeId,
    /// When, in Unix seconds. It grows with every revocation of the same node
    /// by the same issuer, and tells whether the node was paired again since.
    pub at: u64,
}

impl Revocation {
    /// The kind of envelope a revocation travels in.
    pub const KIND: &'static str = "revocation";

    /// Checks the revocation against its signer. Time plays no part here:
    /// refusing a revocation because of a clock that is ahead would keep the
    /// trust alive.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::RecordSigner`].
    pub fn validate(&self, signer: &NodeId) -> Result<(), NetworkError> {
        if *signer != self.issuer {
            return Err(NetworkError::new(
                NetworkCode::RecordSigner,
                "a revocation must be signed by its issuer",
            ));
        }
        Ok(())
    }
}

fn record_time(detail: &str) -> NetworkError {
    NetworkError::new(NetworkCode::RecordTime, detail)
}

fn record_invalid(detail: &str) -> NetworkError {
    NetworkError::new(NetworkCode::RecordInvalid, detail)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct BookEntry {
    record: AddressRecord,
    envelope: Envelope,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BookFile {
    schema_version: u32,
    kind: String,
    records: Vec<Envelope>,
}

/// The newest valid address record of each node.
///
/// The signed envelopes are kept, because a record is passed on exactly as
/// its node signed it. Which nodes it holds is for the caller to limit: the
/// node adds records of trusted nodes only.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AddressBook {
    entries: BTreeMap<NodeId, BookEntry>,
}

impl AddressBook {
    /// Verifies a record and keeps it if it is newer than the one there is.
    /// Returns whether it was kept: a record with an equal or lower sequence
    /// number changes nothing.
    ///
    /// # Errors
    ///
    /// Those of [`AddressRecord::open`].
    pub fn insert(&mut self, envelope: &Envelope, now: u64) -> Result<bool, NetworkError> {
        let record = AddressRecord::open(envelope, now)?;
        if let Some(present) = self.entries.get(&record.node)
            && present.record.seq >= record.seq
        {
            return Ok(false);
        }
        let node = record.node;
        let envelope = envelope.clone();
        self.entries.insert(node, BookEntry { record, envelope });
        Ok(true)
    }

    /// The record of a node.
    pub fn get(&self, node: &NodeId) -> Option<&AddressRecord> {
        self.entries.get(node).map(|entry| &entry.record)
    }

    /// The records with their envelopes, in the order of the nodes.
    pub fn iter(&self) -> impl Iterator<Item = (&AddressRecord, &Envelope)> {
        self.entries
            .values()
            .map(|entry| (&entry.record, &entry.envelope))
    }

    /// Forgets the record of a node. Returns whether there was one.
    pub fn remove(&mut self, node: &NodeId) -> bool {
        self.entries.remove(node).is_some()
    }

    /// Drops every expired record. Returns whether there was one.
    pub fn prune(&mut self, now: u64) -> bool {
        let before = self.entries.len();
        self.entries
            .retain(|_, entry| now < entry.record.expires_at);
        self.entries.len() != before
    }

    /// The JSON document of the book.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInvalid`], which no book causes.
    pub fn to_json(&self) -> Result<String, NetworkError> {
        to_document(&BookFile {
            schema_version: SCHEMA_VERSION,
            kind: ADDRESS_BOOK_KIND.to_owned(),
            records: self
                .entries
                .values()
                .map(|entry| entry.envelope.clone())
                .collect(),
        })
    }

    /// Reads the document of [`AddressBook::to_json`]. Every signature is
    /// verified again. A record that is not valid any more is left out: the
    /// book only saves time, and its nodes will send new records.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInvalid`] if the document has another form.
    pub fn from_json(text: &str, now: u64) -> Result<AddressBook, NetworkError> {
        let file: BookFile = from_document(text)?;
        check_header(file.schema_version, &file.kind, ADDRESS_BOOK_KIND)?;
        let mut book = AddressBook::default();
        for envelope in &file.records {
            let _ = book.insert(envelope, now);
        }
        Ok(book)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::NodeSecret;
    use crate::testing::secret;

    const NOW: u64 = 1_800_000_000;

    fn direct(addr: &str) -> AddrHint {
        AddrHint::Direct {
            addr: addr.to_owned(),
        }
    }

    fn relay(url: &str) -> AddrHint {
        AddrHint::Relay {
            url: url.to_owned(),
        }
    }

    fn record(node: NodeId, seq: u64) -> AddressRecord {
        AddressRecord {
            node,
            seq,
            issued_at: NOW,
            expires_at: NOW + 3600,
            hints: vec![direct("192.0.2.7:4433")],
        }
    }

    fn seal(signer: &NodeSecret, record: &AddressRecord) -> Envelope {
        Envelope::seal(signer, AddressRecord::KIND, record).expect("sealed")
    }

    fn code_of<T>(result: Result<T, NetworkError>) -> NetworkCode {
        match result {
            Ok(_) => panic!("accepted"),
            Err(error) => error.code,
        }
    }

    #[test]
    fn a_hint_has_a_fixed_form() {
        let json = serde_json::to_string(&direct("[2001:db8::1]:9")).expect("serialised");
        assert_eq!(json, "{\"type\":\"direct\",\"addr\":\"[2001:db8::1]:9\"}");
        let json = serde_json::to_string(&relay("https://relay.example")).expect("serialised");
        assert_eq!(
            json,
            "{\"type\":\"relay\",\"url\":\"https://relay.example\"}"
        );
        for wrong in [
            "{\"type\":\"direct\",\"addr\":\"1.2.3.4:5\",\"more\":1}",
            "{\"type\":\"other\",\"addr\":\"1.2.3.4:5\"}",
            "{\"addr\":\"1.2.3.4:5\"}",
        ] {
            assert!(serde_json::from_str::<AddrHint>(wrong).is_err(), "{wrong}");
        }
        assert_eq!(direct("192.0.2.7:4433").validate(), Ok(()));
        assert_eq!(relay("https://relay.example/x").validate(), Ok(()));
        for wrong in ["example.org:80", "192.0.2.7", "192.0.2.7:70000", ""] {
            assert!(direct(wrong).validate().is_err(), "{wrong}");
        }
        for wrong in ["", "relay.example", "https://", "://x", "https://a b"] {
            assert!(relay(wrong).validate().is_err(), "{wrong}");
        }
        assert!(
            relay(&format!("https://{}", "a".repeat(600)))
                .validate()
                .is_err()
        );
    }

    #[test]
    fn an_address_record_belongs_to_its_signer() {
        let alice = secret(1);
        let good = record(alice.node_id(), 1);
        assert_eq!(
            AddressRecord::open(&seal(&alice, &good), NOW),
            Ok(good.clone())
        );
        let forged = seal(&secret(2), &good);
        assert_eq!(
            code_of(AddressRecord::open(&forged, NOW)),
            NetworkCode::RecordSigner
        );
    }

    #[test]
    fn an_address_record_has_a_short_life() {
        let node = secret(1).node_id();
        let good = record(node, 1);
        assert_eq!(good.validate(&node, NOW), Ok(()));
        assert_eq!(good.validate(&node, NOW + 3599), Ok(()));
        let expired = good.validate(&node, NOW + 3600);
        assert_eq!(code_of(expired), NetworkCode::RecordTime);
        // Issued ten minutes ahead of this clock at most.
        assert_eq!(good.validate(&node, NOW - 600), Ok(()));
        let early = good.validate(&node, NOW - 601);
        assert_eq!(code_of(early), NetworkCode::RecordTime);

        let mut long = good.clone();
        long.expires_at = NOW + MAX_RECORD_LIFETIME;
        assert_eq!(long.validate(&node, NOW), Ok(()));
        long.expires_at += 1;
        assert_eq!(code_of(long.validate(&node, NOW)), NetworkCode::RecordTime);
        // Expires before it was issued, and is not expired yet.
        let mut backwards = good;
        backwards.issued_at = NOW + 500;
        backwards.expires_at = NOW + 400;
        let result = backwards.validate(&node, NOW);
        assert_eq!(code_of(result), NetworkCode::RecordTime);
    }

    #[test]
    fn an_address_record_has_at_most_16_addresses() {
        let node = secret(1).node_id();
        let mut many = record(node, 1);
        many.hints = vec![direct("192.0.2.7:1"); MAX_HINTS];
        assert_eq!(many.validate(&node, NOW), Ok(()));
        many.hints.push(direct("192.0.2.7:1"));
        assert_eq!(
            code_of(many.validate(&node, NOW)),
            NetworkCode::RecordInvalid
        );
    }

    #[test]
    fn a_grant_is_valid_in_its_window_only() {
        let grant = Grant {
            issuer: secret(1).node_id(),
            subject: secret(2).node_id(),
            abilities: vec![Ability::Connect, Ability::ComputeRun],
            not_before: NOW,
            not_after: NOW + 10,
            nonce: "0123456789abcdef0123456789abcdef".to_owned(),
        };
        assert_eq!(grant.validate(&grant.issuer, NOW), Ok(()));
        assert_eq!(grant.validate(&grant.issuer, NOW + 9), Ok(()));
        for time in [NOW - 1, NOW + 10] {
            assert_eq!(
                code_of(grant.validate(&grant.issuer, time)),
                NetworkCode::RecordTime
            );
        }
        assert_eq!(
            code_of(grant.validate(&grant.subject, NOW)),
            NetworkCode::RecordSigner
        );
        let mut other = grant.clone();
        other.nonce = "xyz".to_owned();
        assert_eq!(
            code_of(other.validate(&other.issuer, NOW)),
            NetworkCode::RecordInvalid
        );
        let json = serde_json::to_string(&grant).expect("serialised");
        assert!(json.contains("[\"connect\",\"compute-run\"]"), "{json}");
        let read: Grant = serde_json::from_str(&json).expect("parsed");
        assert_eq!(read, grant);
        let unknown = json.replace("compute-run", "compute");
        assert!(serde_json::from_str::<Grant>(&unknown).is_err());
    }

    #[test]
    fn a_revocation_belongs_to_its_issuer() {
        let revocation = Revocation {
            issuer: secret(1).node_id(),
            subject: secret(2).node_id(),
            at: NOW,
        };
        assert_eq!(revocation.validate(&revocation.issuer), Ok(()));
        assert_eq!(
            code_of(revocation.validate(&revocation.subject)),
            NetworkCode::RecordSigner
        );
    }

    #[test]
    fn the_book_keeps_the_newest_record() {
        let alice = secret(1);
        let node = alice.node_id();
        let mut book = AddressBook::default();
        assert_eq!(book.insert(&seal(&alice, &record(node, 5)), NOW), Ok(true));
        assert_eq!(book.insert(&seal(&alice, &record(node, 4)), NOW), Ok(false));
        let mut equal = record(node, 5);
        equal.hints.clear();
        assert_eq!(book.insert(&seal(&alice, &equal), NOW), Ok(false));
        assert_eq!(book.get(&node), Some(&record(node, 5)));
        assert_eq!(book.insert(&seal(&alice, &record(node, 6)), NOW), Ok(true));
        assert_eq!(book.get(&node).map(|record| record.seq), Some(6));
        assert_eq!(book.iter().count(), 1);

        assert!(!book.prune(NOW + 3599));
        assert!(book.prune(NOW + 3600));
        assert_eq!(book.get(&node), None);
        assert!(!book.remove(&node));
    }

    #[test]
    fn the_book_survives_a_restart_and_verifies_again() {
        let mut book = AddressBook::default();
        for number in 1..=3 {
            let signer = secret(number);
            let envelope = seal(&signer, &record(signer.node_id(), 1));
            assert_eq!(book.insert(&envelope, NOW), Ok(true));
        }
        let text = book.to_json().expect("written");
        assert_eq!(AddressBook::from_json(&text, NOW), Ok(book));
        // Expired by the time it is read.
        let late = AddressBook::from_json(&text, NOW + 3600).expect("read");
        assert_eq!(late, AddressBook::default());
        // Changed on the disk: the signatures no longer hold.
        let changed = text.replace("192.0.2.7", "192.0.2.8");
        assert_ne!(changed, text);
        let read = AddressBook::from_json(&changed, NOW).expect("read");
        assert_eq!(read, AddressBook::default());
        assert!(AddressBook::from_json("{}", NOW).is_err());
    }
}
