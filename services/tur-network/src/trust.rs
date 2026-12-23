// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The trust list: which nodes this one admits, and to what.
//!
//! The answer for a node that is not in the list is no. A node that was
//! revoked stays in the list, marked, so that it is remembered as revoked.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Deserializer, Serialize};

use crate::SCHEMA_VERSION;
use crate::codes::{NetworkCode, NetworkError};
use crate::files::{check_header, from_document, read_optional, to_document, write_atomic};
use crate::identity::NodeId;
use crate::record::Ability;

/// The name of the trust list in the state directory.
pub const TRUST_FILE: &str = "trust.json";

/// The `kind` of the trust list.
pub const TRUST_KIND: &str = "tur-network-trust";

/// The longest label, in characters.
pub const MAX_LABEL: usize = 64;

string_enum! {
    /// What a trusted node is to the person using this one.
    pub enum Role {
        /// Another computer of the same person.
        OwnNode => "own-node",
        /// A computer of somebody else.
        Peer => "peer",
    }
}

impl<'de> Deserialize<'de> for Role {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Role, D::Error> {
        let text = String::deserialize(deserializer)?;
        Role::from_text(&text).ok_or_else(|| serde::de::Error::custom("not a known role"))
    }
}

/// One node in the trust list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustEntry {
    /// The node.
    pub node: NodeId,
    /// A name for people: at most [`MAX_LABEL`] characters, none of them a
    /// control character.
    pub label: String,
    /// Whose node it is.
    pub role: Role,
    /// What it may do here.
    pub abilities: Vec<Ability>,
    /// When it was added, in Unix seconds.
    pub added_at: u64,
    /// When it was revoked, in Unix seconds, if it was.
    pub revoked_at: Option<u64>,
    /// What the node shares its fate with, such as `home` or a data centre:
    /// two nodes with the same text here are likely to fail together, and
    /// count as one copy of a site ([`crate::hosting`]).
    ///
    /// It is what the person knows and wrote down, with the limits of a
    /// label. No software can verify that two computers are in different
    /// places.
    #[serde(default)]
    pub domain: Option<String>,
}

/// Checks that a text can be used as a label.
///
/// # Errors
///
/// [`NetworkCode::LabelInvalid`].
pub fn validate_label(label: &str) -> Result<(), NetworkError> {
    if label.chars().count() > MAX_LABEL {
        return Err(NetworkError::new(
            NetworkCode::LabelInvalid,
            format!("a label has at most {MAX_LABEL} characters"),
        ));
    }
    if label.chars().any(char::is_control) {
        return Err(NetworkError::new(
            NetworkCode::LabelInvalid,
            "a label has no control characters",
        ));
    }
    Ok(())
}

/// The usable part of a label another node sent: without control characters
/// and cut to [`MAX_LABEL`] characters.
pub fn clean_label(label: &str) -> String {
    label
        .chars()
        .filter(|character| !character.is_control())
        .take(MAX_LABEL)
        .collect()
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TrustFile {
    schema_version: u32,
    kind: String,
    entries: Vec<TrustEntry>,
}

/// The trust list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrustStore {
    entries: BTreeMap<NodeId, TrustEntry>,
}

impl TrustStore {
    /// Adds a node, or replaces the entry of one that is trusted already.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::PeerRevoked`] if the node was revoked: only
    /// [`TrustStore::reinstate`] brings it back.
    /// [`NetworkCode::LabelInvalid`] if the label is not usable.
    pub fn add(&mut self, entry: TrustEntry) -> Result<(), NetworkError> {
        if let Some(present) = self.entries.get(&entry.node)
            && present.revoked_at.is_some()
        {
            return Err(NetworkError::new(
                NetworkCode::PeerRevoked,
                format!("node {} was revoked", entry.node),
            ));
        }
        self.reinstate(entry)
    }

    /// Adds a node even if it was revoked before.
    ///
    /// For one case only: the person on this computer accepted an invitation
    /// of that very node. Nothing the other node does may lead here.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::LabelInvalid`] if the label is not usable.
    pub fn reinstate(&mut self, mut entry: TrustEntry) -> Result<(), NetworkError> {
        validate_label(&entry.label)?;
        if let Some(domain) = &entry.domain {
            validate_label(domain)?;
        }
        entry.abilities.sort_unstable();
        entry.abilities.dedup();
        self.entries.insert(entry.node, entry);
        Ok(())
    }

    /// Changes what a trusted node may do and its failure domain. Everything
    /// else about it stays.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::PeerUnknown`], [`NetworkCode::PeerRevoked`], and
    /// [`NetworkCode::LabelInvalid`] for the domain; nothing is changed then.
    pub fn change(
        &mut self,
        node: &NodeId,
        abilities: Vec<Ability>,
        domain: Option<String>,
    ) -> Result<(), NetworkError> {
        let Some(present) = self.entries.get(node) else {
            return Err(NetworkError::new(
                NetworkCode::PeerUnknown,
                format!("node {node} is not in the trust list"),
            ));
        };
        let mut entry = present.clone();
        entry.abilities = abilities;
        entry.domain = domain;
        self.add(entry)
    }

    /// Marks a node as revoked. One that was revoked before keeps the time.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::PeerUnknown`] if the node is not in the list.
    pub fn revoke(&mut self, node: &NodeId, now: u64) -> Result<(), NetworkError> {
        match self.entries.get_mut(node) {
            Some(entry) => {
                if entry.revoked_at.is_none() {
                    entry.revoked_at = Some(now);
                }
                Ok(())
            }
            None => Err(NetworkError::new(
                NetworkCode::PeerUnknown,
                format!("node {node} is not in the trust list"),
            )),
        }
    }

    /// The entry of a node, revoked or not.
    pub fn get(&self, node: &NodeId) -> Option<&TrustEntry> {
        self.entries.get(node)
    }

    /// The entry of a node that is trusted now.
    pub fn active(&self, node: &NodeId) -> Option<&TrustEntry> {
        self.entries
            .get(node)
            .filter(|entry| entry.revoked_at.is_none())
    }

    /// Whether a node is given the read keys of every sealed site that is
    /// published here: it is one of the same person, with the ability
    /// [`Ability::SealKeys`].
    pub fn reads_sealed(&self, node: &NodeId) -> bool {
        self.active(node).is_some_and(|entry| {
            entry.role == Role::OwnNode && entry.abilities.contains(&Ability::SealKeys)
        })
    }

    /// How many nodes are trusted now.
    pub fn active_count(&self) -> usize {
        self.iter()
            .filter(|entry| entry.revoked_at.is_none())
            .count()
    }

    /// The other nodes of the same person that are trusted now.
    pub fn own_nodes(&self) -> impl Iterator<Item = NodeId> {
        self.iter()
            .filter(|entry| entry.revoked_at.is_none() && entry.role == Role::OwnNode)
            .map(|entry| entry.node)
    }

    /// Every entry, revoked ones included, in the order of the nodes.
    pub fn iter(&self) -> impl Iterator<Item = &TrustEntry> {
        self.entries.values()
    }

    /// Whether a node may do something. No for an unknown node, for a revoked
    /// one, and for an ability its entry does not hold.
    ///
    /// The time plays no part yet, because no entry has an end. A revoked
    /// node is revoked whatever the clock says: setting the clock back does
    /// not bring it back.
    pub fn allows(&self, node: &NodeId, ability: Ability, _now: u64) -> bool {
        self.active(node)
            .is_some_and(|entry| entry.abilities.contains(&ability))
    }

    /// The JSON document of the list (`schemas/network-trust.schema.json`).
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInvalid`], which no list causes.
    pub fn to_json(&self) -> Result<String, NetworkError> {
        to_document(&TrustFile {
            schema_version: SCHEMA_VERSION,
            kind: TRUST_KIND.to_owned(),
            entries: self.entries.values().cloned().collect(),
        })
    }

    /// Reads the document of [`TrustStore::to_json`].
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInvalid`] if the version or a property is unknown,
    /// a node is there twice or a label is not usable. The list is then
    /// refused as a whole.
    pub fn from_json(text: &str) -> Result<TrustStore, NetworkError> {
        let file: TrustFile = from_document(text)?;
        check_header(file.schema_version, &file.kind, TRUST_KIND)?;
        let mut store = TrustStore::default();
        for entry in file.entries {
            let node = entry.node;
            if store.get(&node).is_some() {
                return Err(NetworkError::new(
                    NetworkCode::StateInvalid,
                    format!("node {node} is in the trust list twice"),
                ));
            }
            store.reinstate(entry).map_err(|error| {
                NetworkError::new(
                    NetworkCode::StateInvalid,
                    format!("node {node}: {}", error.detail),
                )
            })?;
        }
        Ok(store)
    }

    /// Reads the list from its file. No file is an empty list.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnreadable`], and those of
    /// [`TrustStore::from_json`].
    pub fn load(path: &Path) -> Result<TrustStore, NetworkError> {
        match read_optional(path)? {
            Some(text) => TrustStore::from_json(&text),
            None => Ok(TrustStore::default()),
        }
    }

    /// Replaces the file of the list.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnwritable`].
    pub fn save(&self, path: &Path) -> Result<(), NetworkError> {
        write_atomic(path, &self.to_json()?)
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::testing::{Scratch, secret};

    const NOW: u64 = 1_800_000_000;

    fn entry(number: u8) -> TrustEntry {
        TrustEntry {
            node: secret(number).node_id(),
            label: format!("node {number}"),
            role: Role::Peer,
            abilities: vec![Ability::Connect, Ability::Message],
            added_at: NOW,
            revoked_at: None,
            domain: None,
        }
    }

    fn store() -> TrustStore {
        let mut store = TrustStore::default();
        store.add(entry(1)).expect("added");
        store.add(entry(2)).expect("added");
        store
    }

    #[test]
    fn the_answer_is_no_unless_the_list_says_yes() {
        let mut store = store();
        let one = secret(1).node_id();
        assert!(store.allows(&one, Ability::Connect, NOW));
        assert!(store.allows(&one, Ability::Message, NOW));
        assert!(!store.allows(&one, Ability::ComputeRun, NOW));
        assert!(!store.allows(&secret(9).node_id(), Ability::Connect, NOW));

        store.revoke(&one, NOW + 5).expect("revoked");
        for &ability in Ability::all() {
            assert!(!store.allows(&one, ability, NOW + 5));
            // Not even with the clock set back.
            assert!(!store.allows(&one, ability, NOW - 5));
        }
        assert_eq!(store.active_count(), 1);
        assert_eq!(store.iter().count(), 2);
    }

    #[test]
    fn a_revoked_node_is_remembered() {
        let mut store = store();
        let one = secret(1).node_id();
        store.revoke(&one, NOW + 5).expect("revoked");
        store.revoke(&one, NOW + 9).expect("still revoked");
        let revoked_at = store.get(&one).and_then(|entry| entry.revoked_at);
        assert_eq!(revoked_at, Some(NOW + 5));
        assert_eq!(store.active(&one), None);

        let error = store.add(entry(1)).expect_err("not added silently");
        assert_eq!(error.code, NetworkCode::PeerRevoked);
        store.reinstate(entry(1)).expect("the explicit way");
        assert!(store.allows(&one, Ability::Connect, NOW));

        let error = store
            .revoke(&secret(9).node_id(), NOW)
            .expect_err("not in the list");
        assert_eq!(error.code, NetworkCode::PeerUnknown);
    }

    #[test]
    fn abilities_and_domain_are_changed_together() {
        let mut store = store();
        let one = secret(1).node_id();
        let abilities = vec![Ability::Connect, Ability::BlobStore];
        let domain = Some("home".to_owned());
        store
            .change(&one, abilities.clone(), domain.clone())
            .expect("changed");
        let entry = store.get(&one).expect("there");
        assert_eq!(entry.abilities, abilities);
        assert_eq!(entry.domain, domain);
        assert_eq!(entry.label, "node 1");
        let text = store.to_json().expect("written");
        assert_eq!(TrustStore::from_json(&text), Ok(store.clone()));

        let bad = store.change(&one, Vec::new(), Some("a\nb".to_owned()));
        assert_eq!(bad.expect_err("refused").code, NetworkCode::LabelInvalid);
        let unknown = store.change(&secret(9).node_id(), Vec::new(), None);
        assert_eq!(unknown.expect_err("refused").code, NetworkCode::PeerUnknown);
        store.revoke(&one, NOW).expect("revoked");
        let revoked = store.change(&one, abilities, None);
        assert_eq!(revoked.expect_err("refused").code, NetworkCode::PeerRevoked);
    }

    #[test]
    fn a_list_from_before_there_were_domains_is_read() {
        let text = store().to_json().expect("written");
        let old = text.replace(",\n      \"domain\": null", "");
        assert_ne!(old, text);
        assert_eq!(TrustStore::from_json(&old), Ok(store()));
    }

    #[test]
    fn labels_are_limited() {
        let mut long = entry(3);
        long.label = "é".repeat(MAX_LABEL);
        assert_eq!(TrustStore::default().add(long.clone()), Ok(()));
        long.label.push('x');
        let error = TrustStore::default().add(long).expect_err("too long");
        assert_eq!(error.code, NetworkCode::LabelInvalid);
        let mut escape = entry(3);
        escape.label = "a\u{1b}[31m".to_owned();
        let error = TrustStore::default().add(escape).expect_err("control");
        assert_eq!(error.code, NetworkCode::LabelInvalid);

        assert_eq!(clean_label("a\u{1b}b\n"), "ab");
        assert_eq!(clean_label(&"x".repeat(100)).len(), MAX_LABEL);
        assert_eq!(validate_label(&clean_label("\0\0")), Ok(()));
    }

    #[test]
    fn the_file_is_private_and_reads_back() {
        let scratch = Scratch::new("trust-file");
        let path = scratch.path().join(TRUST_FILE);
        assert_eq!(TrustStore::load(&path), Ok(TrustStore::default()));
        let mut store = store();
        store
            .revoke(&secret(2).node_id(), NOW + 1)
            .expect("revoked");
        store.save(&path).expect("saved");
        assert_eq!(TrustStore::load(&path), Ok(store));
        let metadata = std::fs::metadata(&path).expect("exists");
        assert_eq!(metadata.permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn a_document_is_accepted_as_a_whole_or_not_at_all() {
        let good = store().to_json().expect("written");
        assert!(TrustStore::from_json(&good).is_ok());
        let one = secret(1).node_id().to_string();
        let two = secret(2).node_id().to_string();
        let cases = [
            good.replace("\"schema_version\": 1", "\"schema_version\": 2"),
            good.replace(TRUST_KIND, "tur-network-other"),
            good.replace("\"label\"", "\"more\": 1, \"label\""),
            good.replace("\"peer\"", "\"friend\""),
            good.replace("node 1", "node\\u0007 1"),
            // The same node twice.
            good.replace(&two, &one),
        ];
        for text in cases {
            assert_ne!(text, good);
            let error = TrustStore::from_json(&text).expect_err("refused");
            assert_eq!(error.code, NetworkCode::StateInvalid, "{text}");
        }
    }
}
