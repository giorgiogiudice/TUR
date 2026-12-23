// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Copies of a site on other computers: how many are asked for, and how many
//! of the hosts have lately shown that they can read theirs.
//!
//! The publisher sets a [`ReplicationGoal`] for a site. The node offers the
//! site to other nodes until enough of them keep it, and then audits them,
//! each once an hour.
//!
//! # What an audit is
//!
//! The host is challenged for up to [`AUDIT_BLOBS`] different blobs of the
//! site, chosen at random, or all of them if there are fewer. It passes only
//! if it answers every one of them. The first audit after it stored a version,
//! or after it failed, includes the tree manifest, without which the rest is
//! of no use to anybody.
//!
//! A host has to read each of these blobs as a whole. So that this has an end,
//! no blob is added that would bring one audit above [`AUDIT_BYTES`]. The
//! chunks of files are 256 KiB, so in most sites the number of blobs is the
//! limit and not their size.
//!
//! A host that has lost one blob in a hundred of a large site passes one audit
//! in most cases (0.99 to the power of 8 is 92 %), and all 24 of a day in few
//! (15 %). A host that has lost a single chunk of a large site may go
//! unnoticed for long.
//!
//! # What is counted
//!
//! What a host says it does counts for nothing. A host is counted only if it
//! **answered** an audit of the present version within the last
//! [`AUDIT_FRESH`] seconds. So after a new version is published the number
//! begins at zero again, and it falls by itself when a host is not seen for a
//! day.
//!
//! The number says how many hosts could read what they were asked for when they
//! were asked. It is not the number of copies there are: [`crate::exchange`]
//! says why no audit can show that two hosts keep separate copies, or that a
//! copy will be there tomorrow.
//!
//! The publisher's own copy is reported apart and never counted: the question
//! is what is left when this computer is off.
//!
//! # Failure domains
//!
//! Two computers in one house burn together. The person can write a failure
//! domain into the trust list ([`crate::trust::TrustEntry::domain`]), and
//! hosts with the same one count as **one**. The text is the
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

/// The most blobs a host is challenged for in one audit.
pub const AUDIT_BLOBS: usize = 8;

/// The most bytes one audit makes a host read: 4 MiB.
pub const AUDIT_BYTES: u64 = 4 * 1024 * 1024;

/// How long an answered audit counts, in seconds.
pub const AUDIT_FRESH: u64 = 24 * 60 * 60;

/// The time between two audits of one host for one site, in seconds.
pub const AUDIT_EVERY: u64 = 60 * 60;

/// After this many failed audits in a row another host is looked for.
pub const AUDIT_FAILS_BEFORE_REPLACING: u32 = 3;

/// How long a host may take to answer an audit, in seconds.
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
    /// When it last answered an audit of that version. Older files call it
    /// `last_verified_at`.
    #[serde(alias = "last_verified_at")]
    pub last_answered_at: Option<u64>,
    /// When it last failed one.
    pub last_failed_at: Option<u64>,
    /// How many audits it has failed since it last passed one.
    pub failures: u32,
    /// It is not offered anything before this time.
    pub offer_after: u64,
    /// It is not audited before this time.
    pub audit_after: u64,
}

impl HostCopy {
    /// Whether the host counts: it answered an audit of this version lately.
    fn has_answered(&self, root: &ContentId, now: u64) -> bool {
        self.root == Some(*root)
            && self
                .last_answered_at
                .is_some_and(|at| now < at.saturating_add(AUDIT_FRESH))
    }

    /// Whether the host is relied on, so that no other is needed: it has some
    /// version, and stored it or answered an audit lately.
    fn is_holding(&self, now: u64) -> bool {
        let seen = self.stored_at.max(self.last_answered_at.unwrap_or(0));
        self.root.is_some() && now < seen.saturating_add(AUDIT_FRESH)
    }
}

/// What the person is told about the copies of a site. No field says more than
/// was shown: how many copies exist cannot be known from here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ReplicationReport {
    /// How many copies were asked for.
    pub asked: u8,
    /// How many hosts answered an audit of the newest version within the last
    /// [`AUDIT_FRESH`] seconds and have failed none since, those in one failure
    /// domain counted as one.
    pub answered: u8,
    /// Whether every blob of the newest version is in the store of this
    /// computer. It is not in the number.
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

    /// How many hosts answered an audit of this version lately
    /// ([`ReplicationReport::answered`]). `domains` has the failure domains the
    /// person has noted.
    pub fn answered(&self, root: &ContentId, now: u64, domains: &BTreeMap<NodeId, String>) -> u8 {
        let places: BTreeSet<Place> = self
            .hosts
            .iter()
            .filter(|(_, copy)| copy.has_answered(root, now))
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

    /// The hosts that are due for an audit of this version.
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
    /// it is audited at once.
    pub fn stored(&mut self, node: NodeId, root: ContentId, now: u64) {
        let copy = self.hosts.entry(node).or_default();
        copy.root = Some(root);
        copy.stored_at = now;
        copy.last_answered_at = None;
        copy.audit_after = now;
    }

    /// A node refused an offer, gave up or did not answer.
    pub fn refused(&mut self, node: NodeId, now: u64) {
        let copy = self.hosts.entry(node).or_default();
        copy.offer_after = now.saturating_add(OFFER_AGAIN);
    }

    /// An offer or an audit could not be finished, because the connection
    /// broke. That says nothing about the host.
    pub fn interrupted(&mut self, node: &NodeId, now: u64) {
        if let Some(copy) = self.hosts.get_mut(node) {
            let later = now.saturating_add(AUDIT_PATIENCE);
            copy.offer_after = copy.offer_after.max(later);
            copy.audit_after = copy.audit_after.max(later);
        }
    }

    /// An audit had no result for a reason on this side. The next one is made at
    /// the usual time.
    pub fn postpone(&mut self, node: &NodeId) {
        if let Some(copy) = self.hosts.get_mut(node) {
            copy.audit_after = copy.audit_after.saturating_add(AUDIT_EVERY);
        }
    }

    /// A host answered every challenge of an audit.
    pub fn passed(&mut self, node: &NodeId, now: u64) {
        if let Some(copy) = self.hosts.get_mut(node) {
            copy.last_answered_at = Some(now);
            copy.failures = 0;
            copy.audit_after = now.saturating_add(AUDIT_EVERY);
        }
    }

    /// A host failed an audit. `admitted` says that it answered that it does
    /// not have a blob; it is then offered the site again soon, to repair
    /// its copy. Returns whether the host is given up.
    pub fn failed(&mut self, node: &NodeId, admitted: bool, now: u64) -> bool {
        let Some(copy) = self.hosts.get_mut(node) else {
            return false;
        };
        copy.last_failed_at = Some(now);
        copy.last_answered_at = None;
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

/// One question of an audit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Challenge {
    /// The blob the host has to read.
    pub blob: ContentId,
    /// The number the proof depends on.
    pub nonce: [u8; 16],
}

/// Chooses the blobs for an audit and the number to send with each.
///
/// `blobs` are those of the site, with their sizes. `first` is one that is to
/// be among them in any case. The others are different from each other, and
/// each is as likely as any other. There are at most [`AUDIT_BLOBS`], and no
/// more than fit in [`AUDIT_BYTES`]; no blob is so large that not even one
/// would fit.
///
/// `random` is new random data. Everything is drawn from it together with the
/// site and the host, so that one supply is enough for many audits, and no
/// host can tell from its own numbers what another one is asked.
pub fn draw_challenges(
    random: &[u8; 32],
    site: &SiteId,
    host: &NodeId,
    first: Option<ContentId>,
    blobs: &BTreeMap<ContentId, u64>,
) -> Vec<Challenge> {
    let mut left: Vec<(ContentId, u64)> = blobs.iter().map(|(blob, size)| (*blob, *size)).collect();
    let mut first = first.and_then(|first| left.iter().position(|(blob, _)| *blob == first));
    let mut challenges: Vec<Challenge> = Vec::new();
    let mut bytes: u64 = 0;
    for turn in 0u8..=u8::MAX {
        if left.is_empty() || challenges.len() >= AUDIT_BLOBS {
            break;
        }
        let drawn = sha_256(&[random, site.as_bytes(), host.as_bytes(), &[turn]]);
        let mut nonce = [0u8; 16];
        nonce.copy_from_slice(&drawn[..16]);
        let mut number = [0u8; 8];
        number.copy_from_slice(&drawn[16..24]);
        // The remainder is below the number of blobs, so it fits.
        let position = (u64::from_be_bytes(number) % left.len() as u64) as usize;
        let (blob, size) = left.swap_remove(first.take().unwrap_or(position));
        bytes = bytes.saturating_add(size);
        if bytes > AUDIT_BYTES {
            // Trying others until one fits would spare the large ones.
            break;
        }
        challenges.push(Challenge { blob, nonce });
    }
    challenges
}

/// How many more bytes may be stored here for a node.
///
/// What is hosted never takes more space than the limits, not even while a new
/// version takes the place of an old one: the old one stays complete until the
/// new one is, and what they do not share has to fit next to it. A host that
/// is more than half full may therefore have to refuse an update that changes
/// most of a site. It keeps the old version then.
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
    fn a_host_counts_only_after_an_answered_audit() {
        let none = BTreeMap::new();
        let mut status = status(2);
        status.stored(node(1), root(), NOW);
        assert_eq!(status.answered(&root(), NOW, &none), 0);
        assert_eq!(status.to_audit(&root(), NOW), vec![node(1)]);
        status.passed(&node(1), NOW);
        assert_eq!(status.answered(&root(), NOW, &none), 1);
        assert_eq!(status.to_audit(&root(), NOW + AUDIT_EVERY - 1), Vec::new());
        assert_eq!(status.to_audit(&root(), NOW + AUDIT_EVERY), vec![node(1)]);
        // Not for ever, and not for another version.
        assert_eq!(status.answered(&root(), NOW + AUDIT_FRESH - 1, &none), 1);
        assert_eq!(status.answered(&root(), NOW + AUDIT_FRESH, &none), 0);
        let newer = ContentId::of(b"newer");
        assert_eq!(status.answered(&newer, NOW, &none), 0);
        status.stored(node(1), newer, NOW + 1);
        assert_eq!(status.answered(&newer, NOW + 1, &none), 0);
        // A failed audit takes the host out at once.
        status.passed(&node(1), NOW + 1);
        assert_eq!(status.answered(&newer, NOW + 1, &none), 1);
        assert!(!status.failed(&node(1), false, NOW + 2));
        assert_eq!(status.answered(&newer, NOW + 2, &none), 0);
    }

    #[test]
    fn copies_in_one_domain_count_as_one() {
        let mut status = status(3);
        for number in 1..=3 {
            status.stored(node(number), root(), NOW);
            status.passed(&node(number), NOW);
        }
        let mut domains = BTreeMap::new();
        assert_eq!(status.answered(&root(), NOW, &domains), 3);
        domains.insert(node(1), "home".to_owned());
        assert_eq!(status.answered(&root(), NOW, &domains), 3);
        domains.insert(node(2), "home".to_owned());
        assert_eq!(status.answered(&root(), NOW, &domains), 2);
        domains.insert(node(3), "office".to_owned());
        assert_eq!(status.answered(&root(), NOW, &domains), 2);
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

    /// This many blobs of this size.
    fn blobs(count: u8, size: u64) -> BTreeMap<ContentId, u64> {
        (0..count)
            .map(|number| (ContentId::of(&[number]), size))
            .collect()
    }

    fn draw(random: u8, host: u8, blobs: &BTreeMap<ContentId, u64>) -> Vec<Challenge> {
        let site = site_secret(1).site_id();
        draw_challenges(&[random; 32], &site, &node(host), None, blobs)
    }

    #[test]
    fn an_audit_asks_for_different_blobs_drawn_from_everything() {
        let many = blobs(50, 1000);
        let one = draw(1, 1, &many);
        assert_eq!(one.len(), AUDIT_BLOBS);
        let different: BTreeSet<ContentId> = one.iter().map(|asked| asked.blob).collect();
        assert_eq!(different.len(), AUDIT_BLOBS);
        let nonces: BTreeSet<[u8; 16]> = one.iter().map(|asked| asked.nonce).collect();
        assert_eq!(nonces.len(), AUDIT_BLOBS);
        assert_eq!(one, draw(1, 1, &many));
        assert_ne!(one[0].nonce, draw(1, 2, &many)[0].nonce);
        assert_ne!(one[0].nonce, draw(2, 1, &many)[0].nonce);
        // Sooner or later every blob is asked for.
        let all: BTreeSet<ContentId> = (0..100)
            .flat_map(|random| draw(random, 1, &many))
            .map(|asked| asked.blob)
            .collect();
        assert_eq!(all.len(), 50);
    }

    #[test]
    fn an_audit_has_limits() {
        // All of them if there are few.
        let few = draw(1, 1, &blobs(3, 1000));
        let asked: BTreeSet<ContentId> = few.iter().map(|asked| asked.blob).collect();
        assert!(asked.iter().eq(blobs(3, 1000).keys()));
        assert!(draw(1, 1, &BTreeMap::new()).is_empty());
        // The host does not read more than this for one audit.
        let largest = crate::content::MAX_BLOB as u64;
        let large = draw(1, 1, &blobs(50, largest));
        assert_eq!(large.len() as u64, AUDIT_BYTES / largest);

        // The one that is asked for in any case is asked for once.
        let site = site_secret(1).site_id();
        let few = blobs(9, 1000);
        for number in 0..9 {
            let first = ContentId::of(&[number]);
            let drawn = draw_challenges(&[7; 32], &site, &node(1), Some(first), &few);
            assert_eq!(drawn.len(), AUDIT_BLOBS);
            assert_eq!(drawn[0].blob, first);
            let same = drawn.iter().filter(|asked| asked.blob == first).count();
            assert_eq!(same, 1);
        }
    }

    #[test]
    fn a_file_from_before_the_names_changed_is_read() {
        let mut replication = Replication::default();
        let site = site_secret(1).site_id();
        replication.set_goal(site, 1).expect("set");
        let status = replication.get_mut(&site).expect("there");
        status.stored(node(1), root(), NOW);
        status.passed(&node(1), NOW);
        let text = replication.to_json().expect("written");
        let older = text.replace("last_answered_at", "last_verified_at");
        assert_ne!(older, text);
        assert_eq!(Replication::from_json(&older), Ok(replication));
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
                sealed: false,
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
