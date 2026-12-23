// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Revocations between the nodes of one person.
//!
//! When a person revokes a node on one of their computers, that computer
//! signs a [`Revocation`] and gives it to every other node of theirs: at once
//! to those that are connected, and to the others when they are connected
//! next, however long that takes. [`RevocationBook`] holds what has not
//! arrived yet and survives a restart.
//!
//! # Who is believed
//!
//! A node acts on a revocation only if it came from, and was signed by, a node
//! that is one of the same person's **in its own trust list**
//! ([`crate::trust::Role::OwnNode`]). Of anybody else it is not acted on and is
//! reported ([`NetworkCode::RevocationRefused`]). Revocations are not passed
//! on: the nodes of a person have to be paired with each other to hear of
//! them.
//!
//! # Old revocations
//!
//! A revocation holds until the person pairs with the node again. One that was
//! made before that pairing must not undo it. Two things tell them apart:
//!
//! * For each issuer and revoked node the time of the last revocation that was
//!   dealt with is remembered, and no revocation with that time or an earlier
//!   one is acted on again. The times of one issuer always grow, whatever its
//!   clock does. So nothing that arrived before the new pairing can come back.
//! * One that arrives for the first time is not acted on if it was made before
//!   the node was paired here. The clocks of two computers are compared for
//!   this, so [`MAX_CLOCK_LEAD`] is allowed for, on the side of revoking: a
//!   node that was paired again within ten minutes of a revocation that is
//!   still on its way may be revoked once more.
//!
//! # A stolen computer
//!
//! A stolen computer that is still trusted is a node of the person like any
//! other, and nothing here can tell which of two nodes the thief has. It can
//! revoke the others before they revoke it. What arrives first counts. This
//! module does not solve that; it makes it visible: a node that loses its
//! trust in another one of the same person says so
//! ([`crate::node::Notice::RevokedByOwnNode`]). The person puts it right at a
//! computer they have in their hands, by revoking the stolen one there and
//! pairing the others again. Only a key that ranks above the nodes could do
//! better, and there is none.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::SCHEMA_VERSION;
use crate::codes::{NetworkCode, NetworkError};
use crate::content::ContentId;
use crate::envelope::Envelope;
use crate::files::{check_header, from_document, to_document};
use crate::identity::{NodeId, NodeSecret};
use crate::record::{MAX_CLOCK_LEAD, Revocation};

/// The `kind` of the file of the revocations.
pub const REVOCATIONS_KIND: &str = "tur-network-revocations";

/// The answer to a revocation on `tur/revoke/1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevocationAck {
    /// The signed revocation it is about ([`Envelope::id`]).
    pub id: ContentId,
    /// Whether the revoked node is not, or no longer, trusted at the node that
    /// answers. Why it is still trusted is not told.
    pub applied: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Outgoing {
    envelope: Envelope,
    /// The nodes that have not answered yet.
    waiting: BTreeSet<NodeId>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredOutgoing {
    envelope: Envelope,
    waiting: Vec<NodeId>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredHandled {
    issuer: NodeId,
    subject: NodeId,
    at: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RevocationFile {
    schema_version: u32,
    kind: String,
    outgoing: Vec<StoredOutgoing>,
    handled: Vec<StoredHandled>,
}

/// The revocations of this node that others have yet to hear of, and which
/// revocations have been dealt with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RevocationBook {
    /// By the revoked node; a newer one takes the place of an older one.
    outgoing: BTreeMap<NodeId, Outgoing>,
    /// The time of the last one, by issuer and revoked node.
    handled: BTreeMap<(NodeId, NodeId), u64>,
}

impl RevocationBook {
    /// Signs the revocation of a node, to be given to these nodes. `now` is in
    /// Unix seconds.
    ///
    /// # Errors
    ///
    /// Those of [`Envelope::seal`], which no revocation causes.
    pub fn issue(
        &mut self,
        secret: &NodeSecret,
        subject: NodeId,
        to: BTreeSet<NodeId>,
        now: u64,
    ) -> Result<(), NetworkError> {
        let issuer = secret.node_id();
        let last = self.handled.get(&(issuer, subject)).copied();
        let at = last.map_or(now, |last| now.max(last.saturating_add(1)));
        let revocation = Revocation {
            issuer,
            subject,
            at,
        };
        let envelope = Envelope::seal(secret, Revocation::KIND, &revocation)?;
        self.handled.insert((issuer, subject), at);
        self.outgoing.remove(&subject);
        if !to.is_empty() {
            let outgoing = Outgoing {
                envelope,
                waiting: to,
            };
            self.outgoing.insert(subject, outgoing);
        }
        Ok(())
    }

    /// The next revocation this node has to be given, if there is one.
    pub fn next_for(&self, peer: &NodeId) -> Option<&Envelope> {
        self.outgoing
            .values()
            .find(|outgoing| outgoing.waiting.contains(peer))
            .map(|outgoing| &outgoing.envelope)
    }

    /// A node has answered. Returns the revoked node, or nothing if the answer
    /// is about no revocation that waits for this node.
    pub fn answered(&mut self, peer: &NodeId, id: &ContentId) -> Option<NodeId> {
        let subject = self
            .outgoing
            .iter()
            .find(|(_, outgoing)| outgoing.waiting.contains(peer) && outgoing.envelope.id() == *id)
            .map(|(subject, _)| *subject)?;
        self.stop_waiting(&subject, peer);
        Some(subject)
    }

    fn stop_waiting(&mut self, subject: &NodeId, peer: &NodeId) {
        if let Some(outgoing) = self.outgoing.get_mut(subject) {
            outgoing.waiting.remove(peer);
            if outgoing.waiting.is_empty() {
                self.outgoing.remove(subject);
            }
        }
    }

    /// This node is to hear of nothing any more: it was revoked, or is not the
    /// same person's. Returns whether something waited for it.
    pub fn forget_node(&mut self, peer: &NodeId) -> bool {
        let subjects: Vec<NodeId> = self
            .outgoing
            .iter()
            .filter(|(_, outgoing)| outgoing.waiting.contains(peer))
            .map(|(subject, _)| *subject)
            .collect();
        for subject in &subjects {
            self.stop_waiting(subject, peer);
        }
        !subjects.is_empty()
    }

    /// The person trusts this node again, so nobody is told any more that it
    /// was revoked. Returns whether somebody was still to be told.
    pub fn withdraw(&mut self, subject: &NodeId) -> bool {
        self.outgoing.remove(subject).is_some()
    }

    /// Whether a revocation is about the pairing there is now: it was not
    /// dealt with before, and the node was not paired after it. `added_at` is
    /// when the revoked node was paired here.
    pub fn is_current(&self, revocation: &Revocation, added_at: u64) -> bool {
        let last = self
            .handled
            .get(&(revocation.issuer, revocation.subject))
            .copied();
        last.is_none_or(|last| revocation.at > last)
            && added_at <= revocation.at.saturating_add(MAX_CLOCK_LEAD)
    }

    /// Remembers that a revocation was dealt with. Returns whether it is newer
    /// than the last one.
    pub fn remember(&mut self, revocation: &Revocation) -> bool {
        let last = self
            .handled
            .entry((revocation.issuer, revocation.subject))
            .or_default();
        let is_newer = revocation.at > *last;
        if is_newer {
            *last = revocation.at;
        }
        is_newer
    }

    /// The JSON document of the revocations.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInvalid`], which no revocation causes.
    pub fn to_json(&self) -> Result<String, NetworkError> {
        let outgoing = self
            .outgoing
            .values()
            .map(|outgoing| StoredOutgoing {
                envelope: outgoing.envelope.clone(),
                waiting: outgoing.waiting.iter().copied().collect(),
            })
            .collect();
        let handled = self
            .handled
            .iter()
            .map(|((issuer, subject), at)| StoredHandled {
                issuer: *issuer,
                subject: *subject,
                at: *at,
            })
            .collect();
        to_document(&RevocationFile {
            schema_version: SCHEMA_VERSION,
            kind: REVOCATIONS_KIND.to_owned(),
            outgoing,
            handled,
        })
    }

    /// Reads the document of [`RevocationBook::to_json`]. Every signature is
    /// verified again.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInvalid`].
    pub fn from_json(text: &str) -> Result<RevocationBook, NetworkError> {
        let file: RevocationFile = from_document(text)?;
        check_header(file.schema_version, &file.kind, REVOCATIONS_KIND)?;
        let mut book = RevocationBook::default();
        for stored in file.outgoing {
            let revocation = open_revocation(&stored.envelope)
                .map_err(|error| NetworkError::new(NetworkCode::StateInvalid, error.detail))?;
            let outgoing = Outgoing {
                envelope: stored.envelope,
                waiting: stored.waiting.into_iter().collect(),
            };
            book.outgoing.insert(revocation.subject, outgoing);
        }
        for stored in file.handled {
            book.handled
                .insert((stored.issuer, stored.subject), stored.at);
        }
        Ok(book)
    }
}

/// Verifies a signed revocation: the signature, and that its issuer signed it.
///
/// Whether the issuer may revoke anything here is for the caller to decide.
///
/// # Errors
///
/// Those of [`Envelope::open`], and [`NetworkCode::RecordSigner`].
pub fn open_revocation(envelope: &Envelope) -> Result<Revocation, NetworkError> {
    let (signer, revocation) = envelope.open::<Revocation>(Revocation::KIND)?;
    revocation.validate(&signer)?;
    Ok(revocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::secret;

    const NOW: u64 = 1_800_000_000;

    fn node(number: u8) -> NodeId {
        secret(number).node_id()
    }

    /// Node 1 has revoked node 9, and nodes 2 and 3 are to be told.
    fn book() -> RevocationBook {
        let mut book = RevocationBook::default();
        let to = BTreeSet::from([node(2), node(3)]);
        book.issue(&secret(1), node(9), to, NOW).expect("signed");
        book
    }

    fn next(book: &RevocationBook, peer: &NodeId) -> Envelope {
        book.next_for(peer).cloned().expect("one waits")
    }

    #[test]
    fn a_revocation_waits_for_each_node() {
        let mut book = book();
        let envelope = next(&book, &node(2));
        let revocation = open_revocation(&envelope).expect("verified");
        assert_eq!(revocation.issuer, node(1));
        assert_eq!(revocation.subject, node(9));
        assert_eq!(revocation.at, NOW);
        assert_eq!(book.next_for(&node(4)), None);

        let id = envelope.id();
        assert_eq!(book.answered(&node(4), &id), None);
        assert_eq!(book.answered(&node(2), &ContentId::of(b"other")), None);
        assert_eq!(book.answered(&node(2), &id), Some(node(9)));
        assert_eq!(book.answered(&node(2), &id), None);
        assert_eq!(book.next_for(&node(2)), None);
        assert_eq!(next(&book, &node(3)), envelope);
        assert!(book.forget_node(&node(3)));
        assert!(!book.forget_node(&node(3)));
        assert!(!book.withdraw(&node(9)));
    }

    #[test]
    fn the_times_of_an_issuer_grow() {
        let mut book = book();
        // The clock was set back.
        let to = BTreeSet::from([node(2)]);
        book.issue(&secret(1), node(9), to, NOW - 5000)
            .expect("signed");
        let revocation = open_revocation(&next(&book, &node(2))).expect("verified");
        assert_eq!(revocation.at, NOW + 1);
        // The newer one took the place of the older one.
        assert_eq!(book.next_for(&node(3)), None);
        assert!(book.withdraw(&node(9)));
        assert_eq!(book.next_for(&node(2)), None);
    }

    #[test]
    fn a_revocation_is_about_the_pairing_it_was_made_for() {
        let mut here = RevocationBook::default();
        let revocation = Revocation {
            issuer: node(1),
            subject: node(9),
            at: NOW,
        };
        // Paired before it, or so soon after it that the clocks may differ.
        assert!(here.is_current(&revocation, NOW - 1));
        assert!(here.is_current(&revocation, NOW + MAX_CLOCK_LEAD));
        assert!(!here.is_current(&revocation, NOW + MAX_CLOCK_LEAD + 1));

        assert!(here.remember(&revocation));
        assert!(!here.remember(&revocation));
        // It never counts again, whatever the clocks say.
        assert!(!here.is_current(&revocation, NOW - 1));
        let mut older = revocation.clone();
        older.at -= 1;
        assert!(!here.is_current(&older, 0));
        let mut newer = revocation;
        newer.at += 1;
        assert!(here.is_current(&newer, NOW));
    }

    #[test]
    fn the_revocations_survive_a_restart_and_are_verified_again() {
        let mut before = book();
        let foreign = Revocation {
            issuer: node(2),
            subject: node(8),
            at: NOW,
        };
        before.remember(&foreign);
        let text = before.to_json().expect("written");
        assert_eq!(RevocationBook::from_json(&text), Ok(before));
        for wrong in [
            text.replace("\"handled\"", "\"more\""),
            text.replace("\"sig\": \"", "\"sig\": \"0"),
            text.replace("\"schema_version\": 1", "\"schema_version\": 2"),
        ] {
            assert_ne!(wrong, text);
            let error = RevocationBook::from_json(&wrong).expect_err("refused");
            assert_eq!(error.code, NetworkCode::StateInvalid);
        }
    }
}
