// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The gate: who may open which protocol.
//!
//! | Protocol | unknown node | trusted node | revoked node |
//! |---|---|---|---|
//! | `tur/pair/1` | while an invitation is open | while an invitation is open | no |
//! | `tur/ping/1`, `tur/addr/1`, `tur/site/1`, `tur/revoke/1`, `tur/key/1` | no | with `connect` | no |
//! | `tur/msg/1` | no | with `connect` and `message` | no |
//! | `tur/blob/1` | no | with `connect` and `blob-fetch` | no |
//! | `tur/host/1` | no | with `connect` and `blob-store` | no |
//!
//! Every other protocol is refused to everybody.
//!
//! `tur/site/1` needs no more than `connect`, because a publisher that may
//! only store here has to be able to announce a new version or a withdrawal,
//! and both prove themselves by their signatures. What can be asked for there
//! is answered to nodes with `blob-fetch` only; to every other node the
//! answer is that nothing is known. Whether hosting is switched on, and how
//! much space is left, is decided for each offer.
//!
//! `tur/revoke/1` is acted on only if it comes from a node of the same person.
//! The node decides that for each revocation and not here, so that one from
//! anybody else can be answered, and reported once instead of again and again.
//!
//! `tur/key/1` needs no more than `connect` either: who is given a read key is
//! decided for each question, by the readers of the site and the ability
//! `seal-keys`, and not when the stream is opened.
//!
//! A trusted node may pair again while an invitation is open. Without that, a
//! pairing whose last answer was lost could never be repaired: this side
//! would trust the other node, and the other side would not know.

use std::collections::BTreeMap;

use crate::codes::NetworkCode;
use crate::identity::NodeId;
use crate::record::Ability;
use crate::trust::TrustStore;
use crate::wire::Protocol;

/// The answer of the gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admission {
    /// The stream is accepted.
    Admit,
    /// The stream is refused. The code is for this computer only and is never
    /// sent to the other node.
    Refuse(NetworkCode),
}

/// Decides whether `remote` may open a stream of `protocol`.
///
/// `open_invitations` says whether an invitation is open that this node
/// could use. `now` is in Unix seconds.
pub fn decide(
    remote: &NodeId,
    protocol: &str,
    trust: &TrustStore,
    open_invitations: bool,
    now: u64,
) -> Admission {
    let entry = trust.get(remote);
    if entry.is_some_and(|entry| entry.revoked_at.is_some()) {
        return Admission::Refuse(NetworkCode::PeerRevoked);
    }
    let protocol = Protocol::from_text(protocol);
    if protocol == Some(Protocol::Pair) {
        return if open_invitations {
            Admission::Admit
        } else {
            Admission::Refuse(NetworkCode::InvitationNone)
        };
    }
    if entry.is_none() {
        return Admission::Refuse(NetworkCode::PeerUnknown);
    }
    let needed = match protocol {
        Some(Protocol::Message) => Ability::Message,
        Some(Protocol::Blob) => Ability::BlobFetch,
        Some(Protocol::Host) => Ability::BlobStore,
        Some(
            Protocol::Ping
            | Protocol::Address
            | Protocol::Site
            | Protocol::Revoke
            | Protocol::Key
            | Protocol::Pair,
        ) => Ability::Connect,
        None => return Admission::Refuse(NetworkCode::ProtocolUnknown),
    };
    if trust.allows(remote, Ability::Connect, now) && trust.allows(remote, needed, now) {
        Admission::Admit
    } else {
        Admission::Refuse(NetworkCode::AbilityMissing)
    }
}

/// The limits of a [`RateLimiter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimits {
    /// How many attempts one node may make at once.
    pub node_burst: u32,
    /// How long until one node may make one more attempt, in milliseconds.
    pub node_refill_ms: u64,
    /// How many attempts all nodes together may make at once.
    pub total_burst: u32,
    /// How long until all nodes together may make one more, in milliseconds.
    pub total_refill_ms: u64,
    /// How many nodes are remembered.
    pub max_nodes: usize,
}

impl Default for RateLimits {
    fn default() -> RateLimits {
        RateLimits {
            node_burst: 5,
            node_refill_ms: 10_000,
            total_burst: 20,
            total_refill_ms: 3_000,
            max_nodes: 1024,
        }
    }
}

/// A token bucket. It is counted in milliseconds of waiting, so that it needs
/// no fractions: an attempt costs `refill_ms`, and each millisecond gives one
/// back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Bucket {
    credit_ms: u64,
    updated_ms: u64,
}

impl Bucket {
    fn full(burst: u32, refill_ms: u64, now_ms: u64) -> Bucket {
        Bucket {
            credit_ms: u64::from(burst).saturating_mul(refill_ms),
            updated_ms: now_ms,
        }
    }

    fn take(&mut self, burst: u32, refill_ms: u64, now_ms: u64) -> bool {
        // A clock that was set back gives nothing and takes nothing.
        let waited = now_ms.saturating_sub(self.updated_ms);
        let most = u64::from(burst).saturating_mul(refill_ms);
        self.credit_ms = self.credit_ms.saturating_add(waited).min(most);
        self.updated_ms = now_ms;
        if self.credit_ms < refill_ms {
            return false;
        }
        self.credit_ms -= refill_ms;
        true
    }
}

/// Limits how often unknown nodes may try to pair: each of them, and all of
/// them together.
///
/// A node identifier costs nothing to make, so the limit for each node alone
/// would stop nobody. The table is bounded; the node that tried longest ago
/// is forgotten first.
#[derive(Debug, Clone)]
pub struct RateLimiter {
    limits: RateLimits,
    total: Option<Bucket>,
    nodes: BTreeMap<NodeId, Bucket>,
}

impl Default for RateLimiter {
    fn default() -> RateLimiter {
        RateLimiter::new(RateLimits::default())
    }
}

impl RateLimiter {
    /// A limiter with these limits and nothing used up.
    pub fn new(limits: RateLimits) -> RateLimiter {
        RateLimiter {
            limits,
            total: None,
            nodes: BTreeMap::new(),
        }
    }

    /// Counts an attempt of an unknown node. Returns whether it is within the
    /// limits. An attempt that one node may not make does not use up what all
    /// nodes have together.
    pub fn allow(&mut self, remote: &NodeId, now_ms: u64) -> bool {
        let limits = self.limits;
        if !self.nodes.contains_key(remote) {
            self.make_room();
        }
        let node = self
            .nodes
            .entry(*remote)
            .or_insert_with(|| Bucket::full(limits.node_burst, limits.node_refill_ms, now_ms));
        if !node.take(limits.node_burst, limits.node_refill_ms, now_ms) {
            return false;
        }
        let total = self.total.get_or_insert_with(|| {
            Bucket::full(limits.total_burst, limits.total_refill_ms, now_ms)
        });
        total.take(limits.total_burst, limits.total_refill_ms, now_ms)
    }

    /// How many nodes are remembered.
    pub fn remembered(&self) -> usize {
        self.nodes.len()
    }

    /// Forgets the nodes that tried longest ago until one more fits.
    fn make_room(&mut self) {
        while !self.nodes.is_empty() && self.nodes.len() >= self.limits.max_nodes {
            let oldest = self
                .nodes
                .iter()
                .min_by_key(|(_, bucket)| bucket.updated_ms)
                .map(|(node, _)| *node);
            if let Some(node) = oldest {
                self.nodes.remove(&node);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::secret;
    use crate::trust::{Role, TrustEntry};

    const NOW: u64 = 1_800_000_000;
    const NOW_MS: u64 = NOW * 1000;

    fn trust(abilities: &[Ability]) -> TrustStore {
        let mut store = TrustStore::default();
        let entry = TrustEntry {
            node: node(1),
            label: String::new(),
            role: Role::Peer,
            abilities: abilities.to_vec(),
            added_at: NOW,
            revoked_at: None,
            domain: None,
        };
        store.add(entry).expect("added");
        store
    }

    fn node(number: u8) -> NodeId {
        secret(number).node_id()
    }

    fn ask(remote: u8, trust: &TrustStore, open: bool) -> Vec<Admission> {
        Protocol::all()
            .iter()
            .map(|protocol| decide(&node(remote), protocol.as_str(), trust, open, NOW))
            .collect()
    }

    const ADMIT: Admission = Admission::Admit;
    const UNKNOWN: Admission = Admission::Refuse(NetworkCode::PeerUnknown);
    const REVOKED: Admission = Admission::Refuse(NetworkCode::PeerRevoked);
    const MISSING: Admission = Admission::Refuse(NetworkCode::AbilityMissing);
    const NO_INVITATION: Admission = Admission::Refuse(NetworkCode::InvitationNone);

    // Each row below is in the order pair, msg, ping, addr, blob, site, host,
    // revoke, key.

    #[test]
    fn the_order_of_the_rows() {
        let order = [
            Protocol::Pair,
            Protocol::Message,
            Protocol::Ping,
            Protocol::Address,
            Protocol::Blob,
            Protocol::Site,
            Protocol::Host,
            Protocol::Revoke,
            Protocol::Key,
        ];
        assert_eq!(Protocol::all(), order);
    }

    #[test]
    fn an_unknown_node_may_pair_while_an_invitation_is_open() {
        let trust = trust(&[Ability::Connect]);
        let mut expected = [UNKNOWN; 9];
        expected[0] = ADMIT;
        assert_eq!(ask(2, &trust, true), expected);
        expected[0] = NO_INVITATION;
        assert_eq!(ask(2, &trust, false), expected);
    }

    #[test]
    fn a_trusted_node_may_do_what_its_abilities_say() {
        let usual = trust(&[Ability::Connect, Ability::Message]);
        assert_eq!(
            ask(1, &usual, false),
            [
                NO_INVITATION,
                ADMIT,
                ADMIT,
                ADMIT,
                MISSING,
                ADMIT,
                MISSING,
                ADMIT,
                ADMIT
            ]
        );
        let full = trust(Ability::all());
        assert_eq!(ask(1, &full, true), [ADMIT; 9]);
        let connect = trust(&[Ability::Connect]);
        assert_eq!(
            ask(1, &connect, false),
            [
                NO_INVITATION,
                MISSING,
                ADMIT,
                ADMIT,
                MISSING,
                ADMIT,
                MISSING,
                ADMIT,
                ADMIT
            ]
        );
        let fetch = trust(&[Ability::Connect, Ability::BlobFetch]);
        assert_eq!(ask(1, &fetch, false)[4..7], [ADMIT, ADMIT, MISSING]);
        let store = trust(&[Ability::Connect, Ability::BlobStore]);
        assert_eq!(ask(1, &store, false)[4..7], [MISSING, ADMIT, ADMIT]);
        // Everything needs connect.
        let rest = trust(&[Ability::Message, Ability::BlobFetch, Ability::BlobStore]);
        let mut expected = [MISSING; 9];
        expected[0] = NO_INVITATION;
        assert_eq!(ask(1, &rest, false), expected);
    }

    #[test]
    fn a_revoked_node_may_do_nothing() {
        let mut trust = trust(Ability::all());
        trust.revoke(&node(1), NOW).expect("revoked");
        for open in [true, false] {
            assert_eq!(ask(1, &trust, open), [REVOKED; 9]);
        }
        let other = decide(&node(1), "tur/other/1", &trust, true, NOW);
        assert_eq!(other, REVOKED);
    }

    #[test]
    fn an_unknown_protocol_is_refused_to_everybody() {
        let trust = trust(Ability::all());
        for name in ["", "tur/msg/2", "tur/MSG/1", "tur/msg/1 "] {
            assert_eq!(
                decide(&node(1), name, &trust, true, NOW),
                Admission::Refuse(NetworkCode::ProtocolUnknown)
            );
            assert_eq!(decide(&node(2), name, &trust, true, NOW), UNKNOWN);
        }
    }

    fn limits() -> RateLimits {
        RateLimits {
            node_burst: 2,
            node_refill_ms: 1000,
            total_burst: 3,
            total_refill_ms: 500,
            max_nodes: 2,
        }
    }

    #[test]
    fn one_node_is_limited() {
        let mut limiter = RateLimiter::new(limits());
        assert!(limiter.allow(&node(1), NOW_MS));
        assert!(limiter.allow(&node(1), NOW_MS));
        assert!(!limiter.allow(&node(1), NOW_MS));
        assert!(!limiter.allow(&node(1), NOW_MS + 999));
        assert!(limiter.allow(&node(1), NOW_MS + 1000));
        assert!(!limiter.allow(&node(1), NOW_MS + 1000));
        // Waiting longer gives the burst back and no more.
        let later = NOW_MS + 1_000_000;
        assert!(limiter.allow(&node(1), later));
        assert!(limiter.allow(&node(1), later));
        assert!(!limiter.allow(&node(1), later));
        // A clock that is set back gives nothing.
        assert!(!limiter.allow(&node(1), NOW_MS));
    }

    #[test]
    fn all_nodes_together_are_limited() {
        let mut roomy = limits();
        roomy.max_nodes = 100;
        let mut limiter = RateLimiter::new(roomy);
        for number in 1..=3 {
            assert!(limiter.allow(&node(number), NOW_MS));
        }
        assert!(!limiter.allow(&node(4), NOW_MS));
        assert!(limiter.allow(&node(5), NOW_MS + 500));
    }

    #[test]
    fn the_table_is_bounded() {
        let mut limiter = RateLimiter::new(limits());
        for number in 1..=10 {
            limiter.allow(&node(number), NOW_MS + u64::from(number));
            assert!(limiter.remembered() <= 2);
        }
        // The two that tried last are the ones remembered.
        assert!(limiter.nodes.contains_key(&node(9)));
        assert!(limiter.nodes.contains_key(&node(10)));
    }
}
