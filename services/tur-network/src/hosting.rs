// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Copies of a site on other computers: how many are asked for, and how many
//! are really there.
//!
//! The publisher sets a [`ReplicationGoal`] for a site. The node offers the
//! site to other nodes until enough of them keep it, and then checks them,
//! each once an hour, by asking for proof that they have a blob chosen at
//! random ([`crate::exchange`] says what such a proof shows and what not).
//!
//! # What counts as a copy
//!
//! What a host says it does counts for nothing. A copy **counts only** if the
//! host passed a check for the present version within the last
//! [`AUDIT_FRESH`] seconds. So after a new version is published the number
//! begins at zero again, and it falls by itself when a host is not seen for a
//! day.
//!
//! The publisher's own copy is reported apart and never counted: the question
//! is what is left when this computer is off.
//!
//! # Failure domains
//!
//! Two computers in one house burn together. The person can write a failure
//! domain into the trust list ([`crate::trust::TrustEntry::domain`]), and
//! copies on nodes with the same one count as **one**. The text is the
//! person's own knowledge. No software can verify that two computers are in
//! different places, and a node without a domain counts as a place of its own
//! only because nobody has said otherwise.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::SCHEMA_VERSION;
use crate::blobstore::{BlobStore, PinReason, Pins};
use crate::codes::{NetworkCode, NetworkError};
use crate::content::{ContentId, sha_256};
use crate::files::{check_header, from_document, to_document};
use crate::identity::NodeId;
use crate::settings::Settings;
use crate::site::SiteId;

/// How long a passed check counts, in seconds.
pub const AUDIT_FRESH: u64 = 24 * 60 * 60;

/// The time between two checks of one host for one site, in seconds.
pub const AUDIT_EVERY: u64 = 60 * 60;

/// After this many failed checks in a row another host is looked for.
pub const AUDIT_FAILS_BEFORE_REPLACING: u32 = 3;

/// How long a host may take to answer a challenge, in seconds.
pub const AUDIT_PATIENCE: u64 = 60;

/// How long an offer may go without the host fetching anything, in seconds.
pub const OFFER_PATIENCE: u64 = 60 * 60;

/// How long after a refusal a node is asked again, in seconds.
pub const OFFER_AGAIN: u64 = 60 * 60;

/// How long after it said that it lost a blob a host is offered the site
/// again, in seconds.
const REPAIR_AFTER: u64 = 10 * 60;

/// How long a host that was replaced is not asked again, in seconds.
const REPLACED_FOR: u64 = 24 * 60 * 60;

/// The most copies that can be asked for.
pub const MAX_COPIES: u8 = 32;

/// The most sites that are hosted for one node.
pub const MAX_SITES_PER_PEER: usize = 256;

/// The `kind` of the file that holds the replication state.
pub const REPLICATION_KIND: &str = "tur-network-replication";

/// How many copies on other computers the person wants of a site.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplicationGoal {
    /// The number of copies, at most [`MAX_COPIES`]. Zero asks for none.
    pub copies: u8,
}

/// What is known of the copy on one host.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostCopy {
    /// The version the host said it has stored. None if it has none, as far
    /// as is known.
    pub root: Option<ContentId>,
    /// When it said so, in Unix seconds.
    pub stored_at: u64,
    /// When it last passed a check for that version.
    pub last_verified_at: Option<u64>,
    /// When it last failed one.
    pub last_failed_at: Option<u64>,
    /// How many checks it has failed since it last passed one.
    pub failures: u32,
    /// It is not offered anything before this time.
    pub offer_after: u64,
    /// It is not checked before this time.
    pub audit_after: u64,
}

impl HostCopy {
    /// Whether the copy counts: a check for this version was passed lately.
    fn is_verified(&self, root: &ContentId, now: u64) -> bool {
        self.root == Some(*root)
            && self
                .last_verified_at
                .is_some_and(|at| now < at.saturating_add(AUDIT_FRESH))
    }

    /// Whether the host is relied on, so that no other is needed: it has some
    /// version, and stored or proved it lately.
    fn is_holding(&self, now: u64) -> bool {
        let seen = self.stored_at.max(self.last_verified_at.unwrap_or(0));
        self.root.is_some() && now < seen.saturating_add(AUDIT_FRESH)
    }
}

/// What the person is told about the copies of a site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ReplicationReport {
    /// How many copies were asked for.
    pub asked: u8,
    /// How many are verified, those in one failure domain counted as one.
    pub verified: u8,
    /// Whether this computer has a complete copy. It is not in the number.
    pub own_copy: bool,
}

/// A computer or a group of computers that fail together.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    Domain(String),
    Alone(NodeId),
}

fn place_of(node: &NodeId, domains: &BTreeMap<NodeId, String>) -> Place {
    match domains.get(node) {
        Some(domain) => Place::Domain(domain.clone()),
        None => Place::Alone(*node),
    }
}

/// The copies of one site.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReplicationStatus {
    /// What is asked for.
    pub goal: ReplicationGoal,
    hosts: BTreeMap<NodeId, HostCopy>,
}

impl ReplicationStatus {
    /// Every node that has ever been asked, and what is known of its copy.
    pub fn hosts(&self) -> impl Iterator<Item = (&NodeId, &HostCopy)> {
        self.hosts.iter()
    }

    /// What is known of the copy on one node.
    pub fn host(&self, node: &NodeId) -> Option<&HostCopy> {
        self.hosts.get(node)
    }

    /// The number of verified copies of this version. `domains` has the
    /// failure domains the person has noted.
    pub fn verified(&self, root: &ContentId, now: u64, domains: &BTreeMap<NodeId, String>) -> u8 {
        let places: BTreeSet<Place> = self
            .hosts
            .iter()
            .filter(|(_, copy)| copy.is_verified(root, now))
            .map(|(node, _)| place_of(node, domains))
            .collect();
        u8::try_from(places.len()).unwrap_or(u8::MAX)
    }

    /// The nodes to offer this version to now.
    ///
    /// `candidates` are the nodes that could be asked at this moment, and
    /// `offering` those that have an offer they have not answered. Hosts with
    /// an older version come first, then nodes in places where there is no
    /// copy yet, and last nodes that share a place with a copy.
    pub fn to_offer(
        &self,
        root: &ContentId,
        now: u64,
        candidates: &[NodeId],
        offering: &BTreeSet<NodeId>,
        domains: &BTreeMap<NodeId, String>,
    ) -> Vec<NodeId> {
        let wanted = usize::from(self.goal.copies);
        if wanted == 0 {
            return Vec::new();
        }
        let mut places: BTreeSet<Place> = BTreeSet::new();
        let mut count: usize = 0;
        for (node, copy) in &self.hosts {
            if copy.is_holding(now) || offering.contains(node) {
                places.insert(place_of(node, domains));
                count += 1;
            }
        }
        let mut offers: Vec<NodeId> = Vec::new();
        let mut others: Vec<NodeId> = Vec::new();
        for node in candidates {
            if offering.contains(node) {
                continue;
            }
            match self.hosts.get(node) {
                Some(copy) if now < copy.offer_after => {}
                Some(copy) if copy.is_holding(now) => {
                    if copy.root != Some(*root) {
                        offers.push(*node);
                    }
                }
                _ => others.push(*node),
            }
        }
        let mut sharing: Vec<NodeId> = Vec::new();
        for node in others {
            let place = place_of(&node, domains);
            if places.contains(&place) {
                sharing.push(node);
            } else if places.len() < wanted {
                places.insert(place);
                count += 1;
                offers.push(node);
            }
        }
        // They do not raise the number, and are still better than nothing.
        if places.len() < wanted {
            offers.extend(sharing.into_iter().take(wanted.saturating_sub(count)));
        }
        offers
    }

    /// The hosts that are due for a check of this version.
    pub fn to_audit(&self, root: &ContentId, now: u64) -> Vec<NodeId> {
        if self.goal.copies == 0 {
            return Vec::new();
        }
        self.hosts
            .iter()
            .filter(|(_, copy)| copy.root == Some(*root) && now >= copy.audit_after)
            .map(|(node, _)| *node)
            .collect()
    }

    /// A node was offered the site. It is remembered from now on, to be told
    /// of a withdrawal.
    pub fn offered(&mut self, node: NodeId) {
        self.hosts.entry(node).or_default();
    }

    /// A host says that it has stored this version. That does not count yet;
    /// it is checked at once.
    pub fn stored(&mut self, node: NodeId, root: ContentId, now: u64) {
        let copy = self.hosts.entry(node).or_default();
        copy.root = Some(root);
        copy.stored_at = now;
        copy.last_verified_at = None;
        copy.audit_after = now;
    }

    /// A node refused an offer, gave up or did not answer.
    pub fn refused(&mut self, node: NodeId, now: u64) {
        let copy = self.hosts.entry(node).or_default();
        copy.offer_after = now.saturating_add(OFFER_AGAIN);
    }

    /// An offer or a check could not be finished, because the connection
    /// broke. That says nothing about the host.
    pub fn interrupted(&mut self, node: &NodeId, now: u64) {
        if let Some(copy) = self.hosts.get_mut(node) {
            let later = now.saturating_add(AUDIT_PATIENCE);
            copy.offer_after = copy.offer_after.max(later);
            copy.audit_after = copy.audit_after.max(later);
        }
    }

    /// A check had no result for a reason on this side. The next one is made at
    /// the usual time.
    pub fn postpone(&mut self, node: &NodeId) {
        if let Some(copy) = self.hosts.get_mut(node) {
            copy.audit_after = copy.audit_after.saturating_add(AUDIT_EVERY);
        }
    }

    /// A host passed a check.
    pub fn passed(&mut self, node: &NodeId, now: u64) {
        if let Some(copy) = self.hosts.get_mut(node) {
            copy.last_verified_at = Some(now);
            copy.failures = 0;
            copy.audit_after = now.saturating_add(AUDIT_EVERY);
        }
    }

    /// A host failed a check. `admitted` says that it answered that it does
    /// not have the blob; it is then offered the site again soon, to repair
    /// its copy. Returns whether the host is given up.
    pub fn failed(&mut self, node: &NodeId, admitted: bool, now: u64) -> bool {
        let Some(copy) = self.hosts.get_mut(node) else {
            return false;
        };
        copy.last_failed_at = Some(now);
        copy.last_verified_at = None;
        copy.failures = copy.failures.saturating_add(1);
        copy.audit_after = now.saturating_add(AUDIT_EVERY);
        if copy.failures >= AUDIT_FAILS_BEFORE_REPLACING {
            copy.root = None;
            copy.failures = 0;
            copy.offer_after = now.saturating_add(REPLACED_FOR);
            return true;
        }
        if admitted {
            copy.root = None;
            copy.offer_after = now.saturating_add(REPAIR_AFTER);
        }
        false
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct HostFile {
    node: NodeId,
    copy: HostCopy,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StatusFile {
    site: SiteId,
    goal: ReplicationGoal,
    hosts: Vec<HostFile>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReplicationFile {
    schema_version: u32,
    kind: String,
    sites: Vec<StatusFile>,
}

/// The goals and copies of every site this computer publishes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Replication {
    sites: BTreeMap<SiteId, ReplicationStatus>,
}

impl Replication {
    /// Sets how many copies of a site are wanted.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::GoalInvalid`] above [`MAX_COPIES`].
    pub fn set_goal(&mut self, site: SiteId, copies: u8) -> Result<(), NetworkError> {
        if copies > MAX_COPIES {
            return Err(NetworkError::new(
                NetworkCode::GoalInvalid,
                format!("{copies} copies, the limit is {MAX_COPIES}"),
            ));
        }
        self.sites.entry(site).or_default().goal = ReplicationGoal { copies };
        Ok(())
    }

    /// The copies of a site.
    pub fn get(&self, site: &SiteId) -> Option<&ReplicationStatus> {
        self.sites.get(site)
    }

    /// The copies of a site, to change.
    pub fn get_mut(&mut self, site: &SiteId) -> Option<&mut ReplicationStatus> {
        self.sites.get_mut(site)
    }

    /// Every site with a goal or a host.
    pub fn iter(&self) -> impl Iterator<Item = (&SiteId, &ReplicationStatus)> {
        self.sites.iter()
    }

    /// Forgets a node that is not trusted any more. Returns whether it was
    /// known.
    pub fn forget_node(&mut self, node: &NodeId) -> bool {
        let mut known = false;
        for status in self.sites.values_mut() {
            known |= status.hosts.remove(node).is_some();
        }
        known
    }

    /// The JSON document of the replication state.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInvalid`], which no state causes.
    pub fn to_json(&self) -> Result<String, NetworkError> {
        let sites: Vec<StatusFile> = self
            .sites
            .iter()
            .map(|(site, status)| StatusFile {
                site: *site,
                goal: status.goal,
                hosts: status
                    .hosts
                    .iter()
                    .map(|(node, copy)| HostFile {
                        node: *node,
                        copy: *copy,
                    })
                    .collect(),
            })
            .collect();
        to_document(&ReplicationFile {
            schema_version: SCHEMA_VERSION,
            kind: REPLICATION_KIND.to_owned(),
            sites,
        })
    }

    /// Reads the document of [`Replication::to_json`].
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInvalid`].
    pub fn from_json(text: &str) -> Result<Replication, NetworkError> {
        let file: ReplicationFile = from_document(text)?;
        check_header(file.schema_version, &file.kind, REPLICATION_KIND)?;
        let bad = |detail: String| NetworkError::new(NetworkCode::StateInvalid, detail);
        let mut replication = Replication::default();
        for entry in file.sites {
            let site = entry.site;
            if replication.sites.contains_key(&site) {
                return Err(bad(format!("{site} is there twice")));
            }
            replication
                .set_goal(site, entry.goal.copies)
                .map_err(|error| bad(error.detail))?;
            let status = replication.sites.entry(site).or_default();
            for host in entry.hosts {
                if status.hosts.insert(host.node, host.copy).is_some() {
                    return Err(bad(format!("node {} is there twice", host.node)));
                }
            }
        }
        Ok(replication)
    }
}

/// Chooses the blob for a check and the number to send with it.
///
/// `random` is new random data. Both results are drawn from it together with
/// the site and the host, so that one supply is enough for many checks, and no
/// host can tell from its own number what another one is asked.
pub fn draw_challenge(
    random: &[u8; 32],
    site: &SiteId,
    host: &NodeId,
    blobs: &BTreeSet<ContentId>,
) -> Option<(ContentId, [u8; 16])> {
    let drawn = sha_256(&[random, site.as_bytes(), host.as_bytes()]);
    let mut nonce = [0u8; 16];
    nonce.copy_from_slice(&drawn[..16]);
    let mut number = [0u8; 8];
    number.copy_from_slice(&drawn[16..24]);
    // The remainder is below the number of blobs, so it fits.
    let count = blobs.len() as u64;
    let position = u64::from_be_bytes(number).checked_rem(count)? as usize;
    blobs.iter().nth(position).map(|blob| (*blob, nonce))
}

/// How many more bytes may be stored here for a node.
///
/// Each blob counts once for every node that has it hosted. `reserved` is what
/// downloads that are not finished may still take, for this node and for all
/// nodes together.
///
/// # Errors
///
/// [`NetworkCode::StateUnreadable`].
pub fn room_for(
    peer: &NodeId,
    settings: &Settings,
    pins: &Pins,
    store: &dyn BlobStore,
    reserved: (u64, u64),
) -> Result<u64, NetworkError> {
    if !settings.hosting_enabled {
        return Ok(0);
    }
    let mut peers: BTreeSet<NodeId> = BTreeSet::new();
    for pin in pins.iter() {
        if let PinReason::Hosted { for_peer, .. } = pin.reason {
            peers.insert(for_peer);
        }
    }
    let mut used: u64 = 0;
    let mut used_by_peer: u64 = 0;
    for other in peers {
        let size = pins.walk_hosted(store, &other)?.size(store);
        used = used.saturating_add(size);
        if other == *peer {
            used_by_peer = size;
        }
    }
    let (reserved_by_peer, reserved_by_all) = reserved;
    let for_peer = settings
        .hosting_quota_per_peer_bytes
        .saturating_sub(used_by_peer)
        .saturating_sub(reserved_by_peer);
    let for_all = settings
        .hosting_quota_bytes
        .saturating_sub(used)
        .saturating_sub(reserved_by_all);
    Ok(for_peer.min(for_all))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blobstore::{MemoryStore, Pin};
    use crate::site::TreeBuilder;
    use crate::testing::{secret, site_secret};

    const NOW: u64 = 1_800_000_000;

    fn node(number: u8) -> NodeId {
        secret(number).node_id()
    }

    fn root() -> ContentId {
        ContentId::of(b"root")
    }

    fn status(copies: u8) -> ReplicationStatus {
        ReplicationStatus {
            goal: ReplicationGoal { copies },
            hosts: BTreeMap::new(),
        }
    }

    fn offers(
        status: &ReplicationStatus,
        now: u64,
        candidates: &[NodeId],
        domains: &BTreeMap<NodeId, String>,
    ) -> Vec<NodeId> {
        status.to_offer(&root(), now, candidates, &BTreeSet::new(), domains)
    }

    #[test]
    fn a_copy_counts_only_after_a_passed_check() {
        let none = BTreeMap::new();
        let mut status = status(2);
        status.stored(node(1), root(), NOW);
        assert_eq!(status.verified(&root(), NOW, &none), 0);
        assert_eq!(status.to_audit(&root(), NOW), vec![node(1)]);
        status.passed(&node(1), NOW);
        assert_eq!(status.verified(&root(), NOW, &none), 1);
        assert_eq!(status.to_audit(&root(), NOW + AUDIT_EVERY - 1), Vec::new());
        assert_eq!(status.to_audit(&root(), NOW + AUDIT_EVERY), vec![node(1)]);
        // Not for ever, and not for another version.
        assert_eq!(status.verified(&root(), NOW + AUDIT_FRESH - 1, &none), 1);
        assert_eq!(status.verified(&root(), NOW + AUDIT_FRESH, &none), 0);
        let newer = ContentId::of(b"newer");
        assert_eq!(status.verified(&newer, NOW, &none), 0);
        status.stored(node(1), newer, NOW + 1);
        assert_eq!(status.verified(&newer, NOW + 1, &none), 0);
        // A failed check takes the copy out at once.
        status.passed(&node(1), NOW + 1);
        assert_eq!(status.verified(&newer, NOW + 1, &none), 1);
        assert!(!status.failed(&node(1), false, NOW + 2));
        assert_eq!(status.verified(&newer, NOW + 2, &none), 0);
    }

    #[test]
    fn copies_in_one_domain_count_as_one() {
        let mut status = status(3);
        for number in 1..=3 {
            status.stored(node(number), root(), NOW);
            status.passed(&node(number), NOW);
        }
        let mut domains = BTreeMap::new();
        assert_eq!(status.verified(&root(), NOW, &domains), 3);
        domains.insert(node(1), "home".to_owned());
        assert_eq!(status.verified(&root(), NOW, &domains), 3);
        domains.insert(node(2), "home".to_owned());
        assert_eq!(status.verified(&root(), NOW, &domains), 2);
        domains.insert(node(3), "office".to_owned());
        assert_eq!(status.verified(&root(), NOW, &domains), 2);
    }

    #[test]
    fn offers_go_to_new_places_first() {
        let all = [node(1), node(2), node(3)];
        let none = BTreeMap::new();
        assert_eq!(offers(&status(0), NOW, &all, &none), Vec::new());
        assert_eq!(offers(&status(2), NOW, &all, &none), all[..2].to_vec());
        assert_eq!(offers(&status(9), NOW, &all, &none), all.to_vec());

        let home = BTreeMap::from([(node(1), "home".to_owned()), (node(2), "home".to_owned())]);
        assert_eq!(offers(&status(2), NOW, &all, &home), [node(1), node(3)]);
        // Nobody else is left: a second copy in the same place.
        assert_eq!(
            offers(&status(3), NOW, &all, &home),
            [node(1), node(3), node(2)]
        );
        assert_eq!(offers(&status(1), NOW, &all, &home), [node(1)]);

        // One that is asked already, and one that refused.
        let mut busy = status(1);
        busy.offered(node(1));
        let offering = BTreeSet::from([node(1)]);
        let more = busy.to_offer(&root(), NOW, &all, &offering, &none);
        assert_eq!(more, Vec::new());
        busy.refused(node(1), NOW);
        assert_eq!(offers(&busy, NOW, &all, &none), [node(2)]);
        assert_eq!(offers(&busy, NOW + OFFER_AGAIN, &all, &none), [node(1)]);
    }

    #[test]
    fn a_host_is_kept_up_to_date_and_replaced() {
        let none = BTreeMap::new();
        let all = [node(1), node(2)];
        let mut status = status(1);
        status.stored(node(1), ContentId::of(b"older"), NOW);
        assert_eq!(offers(&status, NOW, &all, &none), [node(1)]);
        status.stored(node(1), root(), NOW);
        assert_eq!(offers(&status, NOW, &all, &none), Vec::new());
        // One that has not been seen for a day is not relied on.
        assert_eq!(
            offers(&status, NOW + AUDIT_FRESH, &all[1..], &none),
            [node(2)]
        );

        assert!(!status.failed(&node(1), false, NOW));
        assert!(!status.failed(&node(1), false, NOW));
        assert_eq!(offers(&status, NOW, &all, &none), Vec::new());
        assert!(status.failed(&node(1), false, NOW));
        assert_eq!(offers(&status, NOW, &all, &none), [node(2)]);
        assert!(status.to_audit(&root(), NOW + AUDIT_EVERY).is_empty());

        // One that says it lost something may repair it a little later.
        status.stored(node(2), root(), NOW);
        assert!(!status.failed(&node(2), true, NOW));
        assert_eq!(offers(&status, NOW, &all, &none), Vec::new());
        assert_eq!(offers(&status, NOW + REPAIR_AFTER, &all, &none), [node(2)]);
        // Three times in a row is too often, repaired or not.
        status.stored(node(2), root(), NOW);
        assert!(!status.failed(&node(2), true, NOW));
        status.stored(node(2), root(), NOW);
        assert!(status.failed(&node(2), true, NOW));
    }

    #[test]
    fn the_state_reads_back() {
        let site = site_secret(1).site_id();
        let mut replication = Replication::default();
        let error = replication
            .set_goal(site, MAX_COPIES + 1)
            .expect_err("too many");
        assert_eq!(error.code, NetworkCode::GoalInvalid);
        replication.set_goal(site, 3).expect("set");
        let status = replication.get_mut(&site).expect("there");
        status.stored(node(1), root(), NOW);
        status.passed(&node(1), NOW);
        status.offered(node(2));
        let text = replication.to_json().expect("written");
        assert_eq!(Replication::from_json(&text), Ok(replication.clone()));
        for wrong in [
            text.replace("\"copies\": 3", "\"copies\": 33"),
            text.replace(REPLICATION_KIND, "tur-network-other"),
            text.replace(&node(2).to_string(), &node(1).to_string()),
        ] {
            assert_ne!(wrong, text);
            let error = Replication::from_json(&wrong).expect_err("refused");
            assert_eq!(error.code, NetworkCode::StateInvalid);
        }
        assert!(replication.forget_node(&node(1)));
        assert!(!replication.forget_node(&node(1)));
    }

    #[test]
    fn a_challenge_is_drawn_from_everything() {
        let site = site_secret(1).site_id();
        let blobs: BTreeSet<ContentId> = (0u8..50).map(|number| ContentId::of(&[number])).collect();
        let draw = |random: u8, host: u8| {
            draw_challenge(&[random; 32], &site, &node(host), &blobs).expect("drawn")
        };
        assert_eq!(draw(1, 1), draw(1, 1));
        assert_ne!(draw(1, 1).1, draw(1, 2).1);
        assert_ne!(draw(1, 1).1, draw(2, 1).1);
        let chosen: BTreeSet<ContentId> = (0u8..200).map(|random| draw(random, 1).0).collect();
        assert!(chosen.len() > 25, "{}", chosen.len());
        let empty = draw_challenge(&[1; 32], &site, &node(1), &BTreeSet::new());
        assert_eq!(empty, None);
    }

    #[test]
    fn the_room_has_two_limits() {
        let mut store = MemoryStore::new();
        let mut builder = TreeBuilder::default();
        builder
            .add_bytes(&mut store, "a", &[1u8; 1000])
            .expect("added");
        let root = builder.finish(&mut store).expect("a tree");
        let size = store.total_bytes().expect("counted");
        let mut pins = Pins::default();
        for number in 1..=2 {
            pins.replace(Pin {
                root,
                reason: PinReason::Hosted {
                    site: site_secret(1).site_id(),
                    for_peer: node(number),
                },
                since: NOW,
            });
        }
        let mut settings = Settings {
            hosting_quota_bytes: 10_000,
            hosting_quota_per_peer_bytes: 6_000,
            ..Settings::default()
        };
        let room = |settings: &Settings, peer: u8, reserved: (u64, u64)| {
            room_for(&node(peer), settings, &pins, &store, reserved)
        };
        assert_eq!(room(&settings, 1, (0, 0)), Ok(0));
        settings.hosting_enabled = true;
        assert_eq!(room(&settings, 1, (0, 0)), Ok(6_000 - size));
        assert_eq!(room(&settings, 1, (500, 500)), Ok(5_500 - size));
        assert_eq!(room(&settings, 3, (0, 0)), Ok(6_000));
        assert_eq!(room(&settings, 3, (0, 5_000)), Ok(5_000 - 2 * size));
        settings.hosting_quota_bytes = size;
        assert_eq!(room(&settings, 3, (0, 0)), Ok(0));
    }
}
