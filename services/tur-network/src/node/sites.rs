// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! What a [`Node`] does about sites: fetching, serving, hosting for others and
//! having copies kept by others.
//!
//! The decisions are made elsewhere: [`crate::fetch`] says which blob to ask
//! of whom, [`crate::hosting`] says who is offered a site and who is checked,
//! and [`crate::site::SiteBook`] says which record counts. This module moves
//! questions and answers between them and the streams.
//!
//! A node *follows* a site if it has fetched it, hosts it for somebody, or is
//! about to do either. It asks for the newest record of every site it follows
//! when a node connects and once an hour, and takes announcements of those
//! sites only.
//!
//! A withdrawal ends the serving of what it covers and deletes what is only
//! hosted. It does not reach into a copy that a person fetched or imported:
//! the key of a site must not be a key to the disks of its readers. Such a
//! copy stays until its person gives it up, and no later version takes its
//! place unless that person asks for one.
//!
//! A sealed site goes the same ways, as ciphertext. What concerns its keys is in
//! the private module `sealed` below this one.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::{Action, Node, Notice, StateFile, send};
use crate::blobstore::{BlobStore, Pin, PinReason, Walk, collect_garbage_except};
use crate::budget::Budget;
use crate::codes::{NetworkCode, NetworkError};
use crate::content::{ContentId, MAX_BLOB};
use crate::encoding::{hex_decode_array, hex_encode};
use crate::envelope::Envelope;
use crate::exchange::{
    BlobReply, BlobRequest, HostReply, HostRequest, MAX_PROVIDERS, SiteReply, SiteRequest,
    proof_digest,
};
use crate::fetch::{Arrival, Download, MAX_IN_FLIGHT};
use crate::hosting::{
    AUDIT_PATIENCE, Challenge, MAX_SITES_PER_PEER, OFFER_PATIENCE, ReplicationReport,
    ReplicationStatus, draw_challenges, room_for,
};
use crate::identity::NodeId;
use crate::record::Ability;
use crate::site::{SiteId, SiteRecord, SiteWithdrawal, Standing, check_sealing};
use crate::wire::{Protocol, decode_body};
use sealed::{KeyLine, takes_sealed};

mod sealed;

/// How often a connected node is asked for newer versions, in milliseconds.
const REFRESH_MS: u64 = 60 * 60 * 1000;

/// How often a download that stands still asks again, in milliseconds.
const RETRY_MS: u64 = 60 * 1000;

/// How long a node may take to answer when it is asked for a blob, in
/// milliseconds.
const BLOB_PATIENCE_MS: u64 = 60 * 1000;

/// After this time without a node that knows the site, a search is given up,
/// in milliseconds.
const SEARCH_PATIENCE_MS: u64 = 10 * 60 * 1000;

/// After this time without a new blob a download is given up, in milliseconds.
/// It is much longer than the hour after which a node that has served all it
/// may serve to this one goes on ([`Budget::BlobBytes`]).
const FETCH_PATIENCE_MS: u64 = 3 * 60 * 60 * 1000;

/// Why a site is being fetched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Purpose {
    /// The person wants it.
    Own,
    /// This node offered it for keeping.
    Host(NodeId),
}

type Key = (SiteId, Purpose);

/// The version a fetch is after.
#[derive(Debug)]
struct Target {
    record: SiteRecord,
    envelope: Envelope,
    download: Download,
}

#[derive(Debug)]
struct Fetch {
    /// None until somebody has told of a version.
    target: Option<Target>,
    /// The one node to ask, if the person named one.
    from: Option<NodeId>,
    /// For hosting: how many bytes are set aside for it.
    reserved: u64,
    started_ms: u64,
    retry_ms: u64,
}

impl Fetch {
    fn new(from: Option<NodeId>, now_ms: u64) -> Fetch {
        Fetch {
            target: None,
            from,
            reserved: 0,
            started_ms: now_ms,
            retry_ms: now_ms.saturating_add(RETRY_MS),
        }
    }
}

/// A version whose key has to be here before it is fetched.
#[derive(Debug)]
struct Awaited {
    record: SiteRecord,
    envelope: Envelope,
    /// The nodes that have told of it.
    sources: BTreeSet<NodeId>,
}

/// A question on a site stream that has no answer yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    Latest,
    Providers(SiteId),
}

/// An offer of this node to a host.
#[derive(Debug)]
struct Offer {
    site: SiteId,
    record: Envelope,
    bytes: u64,
    sent: bool,
    /// When it was made, or the host last fetched something.
    active_ms: u64,
}

/// An audit of a host by this node.
#[derive(Debug)]
struct Audit {
    site: SiteId,
    root: ContentId,
    challenges: Vec<Challenge>,
    /// How many of them were answered, in their order.
    answers: usize,
    sent: bool,
    since_ms: u64,
    /// The host gave a wrong proof.
    wrong: bool,
    /// The host said that it does not have a blob.
    missing: bool,
    /// This node could not read a blob itself, and so not check the proof.
    unreadable: Option<NetworkCode>,
}

/// What is under way with one connected node.
#[derive(Debug, Default)]
struct Line {
    /// The newest records are asked for at this time.
    refresh_ms: u64,
    site_queue: VecDeque<SiteRequest>,
    site_waiting: VecDeque<Asked>,
    blob_waiting: VecDeque<(Key, ContentId)>,
    /// The next frame is a blob of this length.
    blob_body: Option<u64>,
    /// When the oldest question for a blob began to wait.
    blob_since_ms: u64,
    offer: Option<Offer>,
    audit: Option<Audit>,
    /// The site the other node has offered and waits to hear about.
    offered: Option<SiteId>,
    /// The keys of sealed sites.
    keys: KeyLine,
}

/// What the pins reach, kept so that it is not read for every question.
#[derive(Debug)]
struct Reach {
    all: BTreeSet<ContentId>,
    hosted: BTreeMap<NodeId, BTreeSet<ContentId>>,
}

/// Everything about sites that is under way. None of it survives a restart:
/// what is not finished begins again.
#[derive(Debug, Default)]
pub(super) struct Work {
    lines: BTreeMap<NodeId, Line>,
    fetches: BTreeMap<Key, Fetch>,
    /// Who has asked for a site, to be told of a new version.
    interested: BTreeMap<SiteId, BTreeSet<NodeId>>,
    /// How many wrong blobs each node has sent.
    wrong: BTreeMap<NodeId, u32>,
    reach: Option<Reach>,
    /// The numbers the person was last told.
    reported: BTreeMap<SiteId, (u8, u8)>,
    /// Something is not needed any more. It is deleted at the next tick, when
    /// the shell has written the new pins to the disk.
    garbage: bool,
    /// The sealed sites the person was told of, and which node offered them.
    told_of: BTreeSet<(SiteId, NodeId)>,
    /// The newest version of a site, if it does not open with its key. It is
    /// not fetched again.
    broken: BTreeMap<SiteId, ContentId>,
    /// The newest version of a sealed site that is not fetched, because there
    /// is no key for it and the version that is kept can be read.
    awaited: BTreeMap<SiteId, Awaited>,
}

fn unexpected(detail: &str) -> NetworkError {
    NetworkError::new(NetworkCode::FrameInvalid, detail)
}

impl Node {
    /// The blobs of this node.
    pub fn store(&self) -> &dyn BlobStore {
        &*self.store
    }

    /// How many wrong blobs a node has sent since this one was started.
    pub fn wrong_blobs(&self, peer: &NodeId) -> u32 {
        self.work.wrong.get(peer).copied().unwrap_or(0)
    }

    /// How many copies of a site were asked for and how many hosts answer for
    /// theirs.
    /// `None` if none were ever asked for. `now` is in Unix seconds.
    pub fn replication(&self, site: &SiteId, now: u64) -> Option<ReplicationReport> {
        let status = self.state.replication.get(site)?;
        let record = self.state.sites.current(site).map(|(record, _)| record);
        let root = record.map(|record| record.root);
        let own_copy = record.is_some_and(|record| {
            self.state.pins.holds(site, &record.root)
                && Walk::of_version(&*self.store, record)
                    .is_ok_and(|walk| walk.first_missing(&*self.store).is_none())
        });
        Some(ReplicationReport {
            asked: status.goal.copies,
            answered: self.count_answered(status, root, now),
            own_copy,
        })
    }

    fn count_answered(&self, status: &ReplicationStatus, root: Option<ContentId>, now: u64) -> u8 {
        root.map_or(0, |root| status.answered(&root, now, &self.domains()))
    }

    /// The failure domains of the trusted nodes that have one.
    fn domains(&self) -> BTreeMap<NodeId, String> {
        self.state
            .trust
            .iter()
            .filter_map(|entry| entry.domain.clone().map(|domain| (entry.node, domain)))
            .collect()
    }

    // ----- Requests of this computer ------------------------------------

    /// A version of a site of this computer is in the store.
    pub(super) fn published_site(
        &mut self,
        envelope: &Envelope,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let now = now_ms / 1000;
        let (record, standing) = self.state.sites.check(envelope, now)?;
        if standing == Standing::Older {
            return Err(NetworkError::new(
                NetworkCode::SiteRecordOld,
                format!("version {} is not the newest", record.seq),
            ));
        }
        self.check_publishable(&record)?;
        let walk = Walk::of_version(&*self.store, &record)?;
        if let Some(missing) = walk.first_missing(&*self.store) {
            return Err(NetworkError::new(
                NetworkCode::BlobMissing,
                format!("the blob {missing} is not in the store"),
            ));
        }
        self.state.sites.insert(envelope, now)?;
        let site = record.site;
        self.sealed_published(&record, out);
        self.keep(PinReason::Published { site }, &record, now, out);
        self.announce(&site, None);
        self.pump_lines(now_ms, out);
        Ok(())
    }

    /// The person wants this many copies of a site.
    pub(super) fn set_replication(
        &mut self,
        site: SiteId,
        copies: u8,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        if self
            .state
            .pins
            .get(&PinReason::Published { site })
            .is_none()
        {
            return Err(NetworkError::new(
                NetworkCode::GoalInvalid,
                format!("{site} is not published here"),
            ));
        }
        self.state.replication.set_goal(site, copies)?;
        out.push(Action::Persist(StateFile::Replication));
        self.report(&site, now_ms / 1000, out);
        Ok(())
    }

    /// The person wants a site.
    pub(super) fn fetch_site(
        &mut self,
        site: SiteId,
        from: Option<NodeId>,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        if let Some(node) = from
            && self.state.trust.active(&node).is_none()
        {
            return Err(NetworkError::new(
                NetworkCode::PeerUnknown,
                format!("node {node} is not trusted"),
            ));
        }
        // An earlier request for the same site is replaced; what it has
        // fetched is in the store.
        self.work.broken.remove(&site);
        self.work
            .fetches
            .insert((site, Purpose::Own), Fetch::new(from, now_ms));
        self.search(&site);
        self.pump_lines(now_ms, out);
        Ok(())
    }

    /// Withdraws versions of a site of this computer.
    pub(super) fn withdraw_site(
        &mut self,
        envelope: &Envelope,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let now = now_ms / 1000;
        let site = SiteWithdrawal::open(envelope, now)?.site;
        if self.state.sites.newest(&site).is_none() {
            return Err(NetworkError::new(
                NetworkCode::SiteUnknown,
                format!("no version of {site} is here"),
            ));
        }
        self.take_withdrawal(envelope, None, now_ms, out)
    }

    /// The person gives up their copy of a site.
    pub(super) fn unpin_site(
        &mut self,
        site: SiteId,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let reason = PinReason::Fetched { site };
        let dropped = self.state.pins.drop_where(|pin| pin.reason == reason);
        let searched = self.work.fetches.remove(&(site, Purpose::Own)).is_some();
        if !dropped && !searched {
            return Err(NetworkError::new(
                NetworkCode::SiteUnknown,
                format!("{site} was not fetched or imported here"),
            ));
        }
        self.stop_waiting(&site, u64::MAX);
        self.state.sites.release(&site);
        self.pins_changed(out);
        self.prune_keys(&site, out);
        out.push(Action::Notify(Notice::SiteUnpinned { site }));
        Ok(())
    }

    /// Changes whether and how much is kept for others.
    pub(super) fn set_hosting(
        &mut self,
        enabled: bool,
        quota_bytes: u64,
        per_peer_bytes: u64,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) {
        let settings = &mut self.state.settings;
        settings.hosting_enabled = enabled;
        settings.hosting_quota_bytes = quota_bytes;
        settings.hosting_quota_per_peer_bytes = per_peer_bytes;
        out.push(Action::Persist(StateFile::Settings));
        self.drop_unentitled(now_ms, out);
        // What is under way may not fit any more. What is complete stays, also
        // when it is above a lower limit.
        let reserved: Vec<(Key, NodeId, u64)> = self
            .work
            .fetches
            .iter()
            .filter_map(|(key, fetch)| match key.1 {
                Purpose::Host(peer) => Some((*key, peer, fetch.reserved)),
                Purpose::Own => None,
            })
            .collect();
        for (key, peer, bytes) in reserved {
            let fits = self.room(&key, &peer).is_ok_and(|room| bytes <= room);
            if !fits {
                self.give_up(key, NetworkCode::QuotaExceeded, out);
            }
        }
    }

    /// The person changes what a node may do and where they say it is.
    pub(super) fn change_peer(
        &mut self,
        peer: NodeId,
        abilities: Vec<Ability>,
        domain: Option<String>,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let read_sealed = self.state.trust.reads_sealed(&peer);
        self.state.trust.change(&peer, abilities, domain)?;
        self.trust_changed(&peer, read_sealed, false, out);
        out.push(Action::Persist(StateFile::Trust));
        self.drop_unentitled(now_ms, out);
        let sites: Vec<SiteId> = self
            .state
            .replication
            .iter()
            .map(|(site, _)| *site)
            .collect();
        for site in sites {
            self.report(&site, now_ms / 1000, out);
        }
        Ok(())
    }

    // ----- Keeping and deleting -----------------------------------------

    /// Pins a version and remembers its record. An older version kept for the
    /// same reason is given up. Returns the version that was pinned before.
    fn keep(
        &mut self,
        reason: PinReason,
        record: &SiteRecord,
        now: u64,
        out: &mut Vec<Action>,
    ) -> Option<ContentId> {
        let before = self.state.pins.get(&reason).map(|pin| pin.root);
        self.state.pins.replace(Pin {
            root: record.root,
            reason,
            since: now,
            sealed: record.sealed.is_some(),
        });
        self.pins_changed(out);
        self.prune_keys(&record.site, out);
        before
    }

    fn pins_changed(&mut self, out: &mut Vec<Action>) {
        self.work.reach = None;
        self.work.garbage = true;
        out.push(Action::Persist(StateFile::Sites));
        out.push(Action::Persist(StateFile::Pins));
        // A download for a node does not count what is hosted for that node
        // anyway, and has to as soon as that is not so any more.
        let hosted: Vec<(Key, NodeId)> = self
            .work
            .fetches
            .keys()
            .filter_map(|key| match key.1 {
                Purpose::Host(peer) => Some((*key, peer)),
                Purpose::Own => None,
            })
            .collect();
        for (key, peer) in hosted {
            if let Err(error) = self.recount(&key, &peer) {
                self.give_up(key, error.code, out);
            }
        }
    }

    fn recount(&mut self, key: &Key, peer: &NodeId) -> Result<(), NetworkError> {
        let still = self.state.pins.walk_hosted(&*self.store, peer)?.ids;
        let fetch = self.work.fetches.get_mut(key);
        if let Some(target) = fetch.and_then(|fetch| fetch.target.as_mut()) {
            target.download.unhold(&still, &*self.store)?;
        }
        Ok(())
    }

    /// Deletes what is not needed any more, if there may be something.
    pub(super) fn delete_garbage(&mut self, out: &mut Vec<Action>) {
        if !self.work.garbage {
            return;
        }
        self.work.garbage = false;
        let keep: BTreeSet<ContentId> = self
            .work
            .fetches
            .values()
            .filter_map(|fetch| fetch.target.as_ref())
            .flat_map(|target| target.download.ids())
            .collect();
        let result = collect_garbage_except(&mut *self.store, &self.state.pins, &keep);
        if let Err(error) = result {
            out.push(Action::Notify(Notice::StoreFailed { code: error.code }));
        }
    }

    /// Gives up what is kept for nodes that have no right to it any more:
    /// hosting was switched off, or that of sealed sites for that node, or the
    /// node lost its ability.
    pub(super) fn drop_unentitled(&mut self, now_ms: u64, out: &mut Vec<Action>) {
        let now = now_ms / 1000;
        let enabled = self.state.settings.hosting_enabled;
        let trust = &self.state.trust;
        let settings = &self.state.settings;
        let entitled = |peer: &NodeId, sealed: bool| -> bool {
            enabled
                && trust.allows(peer, Ability::BlobStore, now)
                && (!sealed || takes_sealed(settings, trust, peer))
        };
        let dropped = self.state.pins.drop_where(|pin| match &pin.reason {
            PinReason::Hosted { for_peer, .. } => !entitled(for_peer, pin.sealed),
            PinReason::Published { .. } | PinReason::Fetched { .. } => false,
        });
        let ended: Vec<Key> = self
            .work
            .fetches
            .iter()
            .filter(|((_, purpose), fetch)| match purpose {
                Purpose::Host(peer) => {
                    let target = fetch.target.as_ref();
                    let sealed = target.is_some_and(|target| target.record.sealed.is_some());
                    !entitled(peer, sealed)
                }
                Purpose::Own => false,
            })
            .map(|(key, _)| *key)
            .collect();
        if dropped {
            self.pins_changed(out);
        }
        for key in ended {
            self.give_up(key, NetworkCode::HostingOff, out);
        }
    }

    /// Whether this node keeps a withdrawn version of a site because its
    /// person fetched, imported or published it.
    fn keeps_withdrawn(&self, site: &SiteId) -> bool {
        let withdrawn = |pin: &Pin| self.state.sites.is_withdrawn(site, &pin.root);
        self.state
            .pins
            .iter()
            .any(|pin| pin.reason.site() == *site && withdrawn(pin))
    }

    /// Whether the pins, or only those for one node, reach a blob. What was
    /// withdrawn is kept in some cases and never given out, so its pins do not
    /// count here.
    fn reaches(
        &mut self,
        id: &ContentId,
        hosted_for: Option<&NodeId>,
    ) -> Result<bool, NetworkError> {
        if self.work.reach.is_none() {
            let book = &self.state.sites;
            let served = |pin: &Pin| !book.is_withdrawn(&pin.reason.site(), &pin.root);
            let all = self.state.pins.walk_where(&*self.store, served)?.ids;
            let mut hosted: BTreeMap<NodeId, BTreeSet<ContentId>> = BTreeMap::new();
            for pin in self.state.pins.iter() {
                if let PinReason::Hosted { for_peer, .. } = &pin.reason
                    && !hosted.contains_key(for_peer)
                {
                    let walk = self.state.pins.walk_hosted(&*self.store, for_peer)?;
                    hosted.insert(*for_peer, walk.ids);
                }
            }
            self.work.reach = Some(Reach { all, hosted });
        }
        Ok(self.work.reach.as_ref().is_some_and(|reach| {
            let ids = match hosted_for {
                Some(peer) => reach.hosted.get(peer),
                None => Some(&reach.all),
            };
            ids.is_some_and(|ids| ids.contains(id))
        }))
    }

    /// The bytes of a blob if the pins reach it. A failure of the store is
    /// told to the person and to the other node means that it is not there.
    fn reachable_blob(
        &mut self,
        id: &ContentId,
        hosted_for: Option<&NodeId>,
        out: &mut Vec<Action>,
    ) -> Option<Vec<u8>> {
        let result = self.reaches(id, hosted_for).and_then(|reached| {
            if reached {
                self.store.get(id)
            } else {
                Ok(None)
            }
        });
        match result {
            Ok(bytes) => bytes,
            Err(error) => {
                out.push(Action::Notify(Notice::StoreFailed { code: error.code }));
                None
            }
        }
    }

    // ----- Time and connections -----------------------------------------

    /// There is a new connection to a node.
    pub(super) fn line_opened(&mut self, peer: NodeId) {
        self.work.lines.insert(peer, Line::default());
    }

    /// The connection to a node ended.
    pub(super) fn line_closed(&mut self, peer: &NodeId, now_ms: u64) {
        for protocol in [
            Protocol::Site,
            Protocol::Blob,
            Protocol::Host,
            Protocol::Key,
        ] {
            self.line_broken(peer, protocol, now_ms);
        }
        self.work.lines.remove(peer);
    }

    /// A stream of this node ended, or was refused, and with it every
    /// question on it that has no answer.
    pub(super) fn line_broken(&mut self, peer: &NodeId, protocol: Protocol, now_ms: u64) {
        let now = now_ms / 1000;
        let Some(line) = self.work.lines.get_mut(peer) else {
            return;
        };
        match protocol {
            Protocol::Site => {
                line.site_queue.clear();
                line.site_waiting.clear();
                // What was lost is asked again before long.
                line.refresh_ms = now_ms.saturating_add(RETRY_MS);
            }
            Protocol::Blob => {
                line.blob_waiting.clear();
                line.blob_body = None;
                for fetch in self.work.fetches.values_mut() {
                    if let Some(target) = &mut fetch.target {
                        target.download.broken(peer);
                    }
                }
            }
            Protocol::Host => {
                let offer = line.offer.take().map(|offer| offer.site);
                let audit = line.audit.take().map(|audit| audit.site);
                for site in [offer, audit].into_iter().flatten() {
                    if let Some(status) = self.state.replication.get_mut(&site) {
                        status.interrupted(peer, now);
                    }
                }
            }
            Protocol::Key => line.keys.broken(now_ms),
            Protocol::Pair
            | Protocol::Message
            | Protocol::Ping
            | Protocol::Address
            | Protocol::Revoke => {}
        }
    }

    /// Forgets a node that is not trusted any more.
    pub(super) fn forget_node(&mut self, peer: &NodeId, now_ms: u64, out: &mut Vec<Action>) {
        for fetch in self.work.fetches.values_mut() {
            if let Some(target) = &mut fetch.target {
                target.download.remove_source(peer);
            }
        }
        for nodes in self.work.interested.values_mut() {
            nodes.remove(peer);
        }
        self.work.told_of.retain(|(_, node)| node != peer);
        if self.state.replication.forget_node(peer) {
            out.push(Action::Persist(StateFile::Replication));
        }
        self.drop_unentitled(now_ms, out);
    }

    /// Participation is switched off: nothing is fetched any more.
    pub(super) fn stop_fetching(&mut self) {
        self.work.fetches.clear();
        // Its nodes tell of it again when they are connected.
        self.work.awaited.clear();
        self.work.garbage = true;
    }

    /// Everything about sites that waits for time to pass.
    pub(super) fn sites_tick(&mut self, random: &[u8; 32], now_ms: u64, out: &mut Vec<Action>) {
        self.delete_garbage(out);
        self.drop_unentitled(now_ms, out);
        self.drop_foreign_keys(out);
        self.end_silent_streams(now_ms, out);
        self.tend_fetches(now_ms, out);
        let sites: Vec<SiteId> = self
            .state
            .replication
            .iter()
            .filter(|(_, status)| status.goal.copies > 0)
            .map(|(site, _)| *site)
            .collect();
        for site in sites {
            if let Err(error) = self.replicate(&site, random, now_ms, out) {
                out.push(Action::Notify(Notice::StoreFailed { code: error.code }));
            }
            self.report(&site, now_ms / 1000, out);
        }
    }

    /// Ends streams on which the other node owes an answer for too long.
    fn end_silent_streams(&mut self, now_ms: u64, out: &mut Vec<Action>) {
        let peers: Vec<NodeId> = self.work.lines.keys().copied().collect();
        for peer in peers {
            let Some(line) = self.work.lines.get(&peer) else {
                continue;
            };
            let late =
                |since_ms: u64, patience_ms: u64| now_ms.saturating_sub(since_ms) >= patience_ms;
            let no_blob =
                !line.blob_waiting.is_empty() && late(line.blob_since_ms, BLOB_PATIENCE_MS);
            let no_key = line.keys.is_silent(now_ms);
            let no_copy = line
                .offer
                .as_ref()
                .is_some_and(|offer| late(offer.active_ms, OFFER_PATIENCE * 1000));
            let no_proof = line
                .audit
                .as_ref()
                .is_some_and(|audit| late(audit.since_ms, AUDIT_PATIENCE * 1000));
            if no_key {
                self.end_own_stream(&peer, Protocol::Key, now_ms, out);
            }
            if no_blob {
                self.end_own_stream(&peer, Protocol::Blob, now_ms, out);
            }
            if no_copy {
                self.offer_ended(&peer, now_ms, out);
            }
            if no_proof {
                // Only a host that was asked can fail.
                let audit = self
                    .work
                    .lines
                    .get_mut(&peer)
                    .and_then(|line| line.audit.take_if(|audit| audit.sent));
                if let Some(audit) = audit {
                    self.audited(&peer, &audit, false, false, now_ms, out);
                }
                // A late answer would be taken for one to the next question.
                self.end_own_stream(&peer, Protocol::Host, now_ms, out);
            }
        }
    }

    fn end_own_stream(
        &mut self,
        peer: &NodeId,
        protocol: Protocol,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) {
        if let Some(stream) = self.running_stream(peer, protocol) {
            self.finish_stream(stream, out);
        }
        self.line_broken(peer, protocol, now_ms);
    }

    /// Asks again for what is missing, and gives up what stands still.
    fn tend_fetches(&mut self, now_ms: u64, out: &mut Vec<Action>) {
        let mut searches: Vec<SiteId> = Vec::new();
        let mut ended: Vec<Key> = Vec::new();
        for (key, fetch) in &mut self.work.fetches {
            let (progress_ms, patience_ms) = match &fetch.target {
                Some(target) => (
                    target.download.progress_ms().max(fetch.started_ms),
                    FETCH_PATIENCE_MS,
                ),
                None => (fetch.started_ms, SEARCH_PATIENCE_MS),
            };
            if now_ms.saturating_sub(progress_ms) >= patience_ms {
                ended.push(*key);
                continue;
            }
            if now_ms < fetch.retry_ms {
                continue;
            }
            fetch.retry_ms = now_ms.saturating_add(RETRY_MS);
            let mut moving = false;
            if let Some(target) = &mut fetch.target {
                target.download.retry();
                moving = target.download.is_moving();
            }
            if key.1 == Purpose::Own && !moving {
                searches.push(key.0);
            }
        }
        for key in ended {
            self.give_up(key, NetworkCode::BlobUnavailable, out);
        }
        for site in searches {
            self.search(&site);
        }
    }

    // ----- Sending ------------------------------------------------------

    /// Sends what waits for any node.
    fn pump_lines(&mut self, now_ms: u64, out: &mut Vec<Action>) {
        let peers: Vec<NodeId> = self.work.lines.keys().copied().collect();
        for peer in peers {
            self.pump_sites(peer, now_ms, out);
        }
    }

    /// Sends what waits for a node, or opens the streams for it.
    pub(super) fn pump_sites(&mut self, peer: NodeId, now_ms: u64, out: &mut Vec<Action>) {
        let now = now_ms / 1000;
        if !self.state.trust.allows(&peer, Ability::Connect, now) {
            return;
        }
        let Some(session) = self.sessions.get(&peer) else {
            return;
        };
        if !session.link.is_connected() {
            return;
        }
        let may_open = now_ms >= session.reopen_ms;
        self.refresh(&peer, now_ms);
        self.refresh_keys(&peer, now_ms);
        for protocol in [
            Protocol::Site,
            Protocol::Blob,
            Protocol::Host,
            Protocol::Key,
        ] {
            if !self.has_questions(&peer, protocol) {
                continue;
            }
            match self.running_stream(&peer, protocol) {
                Some(stream) => self.send_questions(&peer, protocol, stream, now_ms, out),
                None if may_open => self.open_once(peer, protocol, out),
                None => {}
            }
        }
    }

    fn has_questions(&self, peer: &NodeId, protocol: Protocol) -> bool {
        let Some(line) = self.work.lines.get(peer) else {
            return false;
        };
        match protocol {
            Protocol::Site => !line.site_queue.is_empty(),
            Protocol::Blob => {
                line.blob_waiting.len() < MAX_IN_FLIGHT
                    && self
                        .work
                        .fetches
                        .values()
                        .filter_map(|fetch| fetch.target.as_ref())
                        .any(|target| target.download.has_work_for(peer))
            }
            Protocol::Host => {
                line.offer.as_ref().is_some_and(|offer| !offer.sent)
                    || line.audit.as_ref().is_some_and(|audit| !audit.sent)
            }
            Protocol::Key => !line.keys.queue.is_empty(),
            Protocol::Pair
            | Protocol::Message
            | Protocol::Ping
            | Protocol::Address
            | Protocol::Revoke => false,
        }
    }

    fn send_questions(
        &mut self,
        peer: &NodeId,
        protocol: Protocol,
        stream: u64,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) {
        let Some(line) = self.work.lines.get_mut(peer) else {
            return;
        };
        match protocol {
            Protocol::Site => {
                while let Some(request) = line.site_queue.pop_front() {
                    send(stream, &request, out);
                    match request {
                        SiteRequest::Latest { .. } => line.site_waiting.push_back(Asked::Latest),
                        SiteRequest::Providers { site } => {
                            line.site_waiting.push_back(Asked::Providers(site));
                        }
                        SiteRequest::Announce { .. } | SiteRequest::Withdraw { .. } => {}
                    }
                }
            }
            Protocol::Blob => {
                if line.blob_waiting.is_empty() {
                    line.blob_since_ms = now_ms;
                }
                for (key, fetch) in &mut self.work.fetches {
                    let Some(target) = &mut fetch.target else {
                        continue;
                    };
                    let room = MAX_IN_FLIGHT.saturating_sub(line.blob_waiting.len());
                    for id in target.download.assign(peer, room) {
                        send(stream, &BlobRequest::Want { id }, out);
                        line.blob_waiting.push_back((*key, id));
                    }
                }
            }
            Protocol::Host => {
                if let Some(offer) = &mut line.offer
                    && !offer.sent
                {
                    offer.sent = true;
                    let request = HostRequest::Offer {
                        record: offer.record.clone(),
                        bytes: offer.bytes,
                    };
                    send(stream, &request, out);
                }
                if let Some(audit) = &mut line.audit
                    && !audit.sent
                {
                    audit.sent = true;
                    audit.since_ms = now_ms;
                    for challenge in &audit.challenges {
                        let request = HostRequest::Challenge {
                            id: challenge.blob,
                            nonce: hex_encode(&challenge.nonce),
                        };
                        send(stream, &request, out);
                    }
                }
            }
            Protocol::Key => line.keys.send_all(stream, now_ms, out),
            Protocol::Pair
            | Protocol::Message
            | Protocol::Ping
            | Protocol::Address
            | Protocol::Revoke => {}
        }
    }

    /// Puts a question or statement in the queue for a connected node, unless
    /// it is there already.
    fn queue(&mut self, peer: &NodeId, request: SiteRequest) {
        if let Some(line) = self.work.lines.get_mut(peer)
            && !line.site_queue.contains(&request)
        {
            line.site_queue.push_back(request);
        }
    }

    /// When it is time, asks a node for the newest version of every site this
    /// one follows, and repeats to a host what was withdrawn.
    fn refresh(&mut self, peer: &NodeId, now_ms: u64) {
        let Some(line) = self.work.lines.get_mut(peer) else {
            return;
        };
        if now_ms < line.refresh_ms {
            return;
        }
        line.refresh_ms = now_ms.saturating_add(REFRESH_MS);
        let followed: BTreeSet<SiteId> = self
            .state
            .pins
            .iter()
            .filter(|pin| !matches!(pin.reason, PinReason::Published { .. }))
            .map(|pin| (pin.reason.site(), pin.root))
            .filter(|(site, root)| !self.state.sites.is_withdrawn(site, root))
            .map(|(site, _)| site)
            .collect();
        for site in followed {
            self.queue(peer, SiteRequest::Latest { site });
        }
        let searched: Vec<SiteId> = self
            .work
            .fetches
            .iter()
            .filter(|((_, purpose), fetch)| {
                *purpose == Purpose::Own && fetch.from.is_none_or(|from| from == *peer)
            })
            .map(|((site, _), _)| *site)
            .collect();
        for site in searched {
            self.queue(peer, SiteRequest::Latest { site });
            self.queue(peer, SiteRequest::Providers { site });
        }
        let withdrawn: Vec<Envelope> = self
            .state
            .replication
            .iter()
            .filter(|(_, status)| status.host(peer).is_some())
            .filter_map(|(site, _)| self.state.sites.withdrawal(site).cloned())
            .collect();
        for withdrawal in withdrawn {
            self.queue(peer, SiteRequest::Withdraw { withdrawal });
        }
    }

    /// Asks the nodes that come into question for a site the person wants.
    fn search(&mut self, site: &SiteId) {
        let Some(fetch) = self.work.fetches.get(&(*site, Purpose::Own)) else {
            return;
        };
        let from = fetch.from;
        let peers: Vec<NodeId> = self
            .work
            .lines
            .keys()
            .copied()
            .filter(|peer| from.is_none_or(|from| from == *peer))
            .collect();
        for peer in peers {
            self.queue(&peer, SiteRequest::Latest { site: *site });
            self.queue(&peer, SiteRequest::Providers { site: *site });
        }
    }

    /// Everybody who is to hear of a new version or a withdrawal: the hosts
    /// of the site, and the nodes that have asked for it.
    fn audience(&self, site: &SiteId, except: Option<NodeId>) -> BTreeSet<NodeId> {
        let mut nodes: BTreeSet<NodeId> =
            self.work.interested.get(site).cloned().unwrap_or_default();
        if let Some(status) = self.state.replication.get(site) {
            nodes.extend(status.hosts().map(|(node, _)| *node));
        }
        if let Some(node) = except {
            nodes.remove(&node);
        }
        nodes
    }

    fn announce(&mut self, site: &SiteId, except: Option<NodeId>) {
        let Some(record) = self.held_version(site) else {
            return;
        };
        for peer in self.audience(site, except) {
            let record = record.clone();
            self.queue(&peer, SiteRequest::Announce { record });
        }
    }

    /// The newest record of a site, if this node has everything of it.
    fn held_version(&self, site: &SiteId) -> Option<Envelope> {
        self.state
            .sites
            .current(site)
            .filter(|(record, _)| self.state.pins.holds(site, &record.root))
            .map(|(_, envelope)| envelope.clone())
    }

    // ----- Records ------------------------------------------------------

    fn follows(&self, site: &SiteId) -> bool {
        self.work.fetches.keys().any(|(other, _)| other == site)
            || self.state.pins.iter().any(|pin| {
                pin.reason.site() == *site && !matches!(pin.reason, PinReason::Published { .. })
            })
    }

    /// Tells the person why a record was not taken.
    fn record_refused(
        &self,
        from: NodeId,
        record: &SiteRecord,
        code: NetworkCode,
        out: &mut Vec<Action>,
    ) {
        let notice = if code == NetworkCode::SiteEquivocation {
            Notice::Equivocation {
                site: record.site,
                seq: record.seq,
            }
        } else {
            Notice::Refused { peer: from, code }
        };
        out.push(Action::Notify(notice));
    }

    /// Compares a record with what is held and with what is being fetched.
    fn compare(
        &self,
        record: &SiteRecord,
        envelope: &Envelope,
        now: u64,
    ) -> Result<Standing, NetworkError> {
        let (_, standing) = self.state.sites.check(envelope, now)?;
        let contradicted = self.work.fetches.iter().any(|((site, _), fetch)| {
            *site == record.site
                && fetch.target.as_ref().is_some_and(|target| {
                    target.record.seq == record.seq && target.envelope.id() != envelope.id()
                })
        });
        let awaited = self.work.awaited.get(&record.site);
        let contradicted = contradicted
            || awaited.is_some_and(|awaited| {
                awaited.record.seq == record.seq && awaited.envelope.id() != envelope.id()
            });
        if contradicted {
            return Err(NetworkError::new(
                NetworkCode::SiteEquivocation,
                format!("{} signed two versions {}", record.site, record.seq),
            ));
        }
        // The one that waits is not in the book, and binds the others as well.
        if let Some(awaited) = awaited {
            if awaited.record.seq <= record.seq {
                check_sealing(&awaited.record, record)?;
            } else {
                check_sealing(record, &awaited.record)?;
            }
        }
        Ok(standing)
    }

    /// A node tells of a version, which it then has. What is not newer, or not
    /// followed, is of no interest and does no harm.
    fn consider_record(
        &mut self,
        envelope: &Envelope,
        from: NodeId,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let now = now_ms / 1000;
        let record = SiteRecord::open(envelope, now)?;
        let site = record.site;
        if !self.follows(&site) {
            return Ok(());
        }
        let standing = match self.compare(&record, envelope, now) {
            Ok(standing) => standing,
            Err(error) => {
                self.record_refused(from, &record, error.code, out);
                return Ok(());
            }
        };
        if standing == Standing::Older {
            return Ok(());
        }
        let own = (site, Purpose::Own);
        // A copy whose version was withdrawn stays as it is.
        let fetched = self
            .state
            .pins
            .get(&PinReason::Fetched { site })
            .is_some_and(|pin| !self.state.sites.is_withdrawn(&site, &pin.root));
        let newer = standing == Standing::Newer;
        let broken = self.work.broken.get(&site) == Some(&record.root);
        // What is hosted may have brought the record into the book before the
        // person's own copy could follow.
        let behind = newer || self.is_behind(&record);
        if self.work.fetches.contains_key(&own) || (fetched && behind && !broken) {
            self.aim(own, (&record, envelope), &[from], None, now_ms, out)?;
        }
        if newer {
            let hosted_for: Vec<NodeId> = self
                .state
                .pins
                .iter()
                .filter_map(|pin| match pin.reason {
                    PinReason::Hosted {
                        site: hosted,
                        for_peer,
                    } if hosted == site => Some(for_peer),
                    _ => None,
                })
                .collect();
            for peer in hosted_for {
                let key = (site, Purpose::Host(peer));
                let room = self.room(&key, &peer)?;
                let sources = [from, peer];
                self.aim(key, (&record, envelope), &sources, Some(room), now_ms, out)?;
            }
        }
        Ok(())
    }

    /// How much may still be stored for a node, apart from this fetch.
    fn room(&self, except: &Key, peer: &NodeId) -> Result<u64, NetworkError> {
        let mut by_peer: u64 = 0;
        let mut by_all: u64 = 0;
        for (key, fetch) in &self.work.fetches {
            if key == except {
                continue;
            }
            by_all = by_all.saturating_add(fetch.reserved);
            if key.1 == Purpose::Host(*peer) {
                by_peer = by_peer.saturating_add(fetch.reserved);
            }
        }
        room_for(
            peer,
            &self.state.settings,
            &self.state.pins,
            &*self.store,
            (by_peer, by_all),
        )
    }

    /// How many bytes are on the disk that are not needed and not deleted yet,
    /// apart from what belongs to this download, which is to take the place of
    /// the one with this key.
    fn leftovers(&self, key: &Key, download: &Download) -> Result<u64, NetworkError> {
        let mut needed = self.state.pins.reachable(&*self.store)?;
        needed.extend(download.ids());
        for (other, fetch) in &self.work.fetches {
            if other != key
                && let Some(target) = &fetch.target
            {
                needed.extend(target.download.ids());
            }
        }
        let mut bytes: u64 = 0;
        for id in self.store.ids()? {
            if !needed.contains(&id) {
                bytes = bytes.saturating_add(self.store.size_of(&id).unwrap_or(0));
            }
        }
        Ok(bytes)
    }

    /// Makes sure that a download for another node cannot bring this one above
    /// its limits, not even for a moment.
    ///
    /// The old version stays complete until the new one is, so both are on the
    /// disk at once. What they share is there once, and is counted once.
    fn fit(&self, key: &Key, download: &mut Download) -> Result<(), NetworkError> {
        let (site, Purpose::Host(for_peer)) = *key else {
            return Ok(());
        };
        let reason = PinReason::Hosted { site, for_peer };
        let pinned = self.state.pins.get(&reason);
        // To repair a version that has its place already takes no new space.
        if pinned.is_some_and(|pin| pin.root == download.root()) {
            return Ok(());
        }
        let leftovers = self.leftovers(key, download)?;
        let room = self.room(key, &for_peer)?;
        download.tighten(room.saturating_sub(leftovers))
    }

    /// Fetches this version, unless a later one is being fetched already. If it
    /// is for the person, who can read the version that is kept and could not
    /// read this one, it waits for its key instead.
    fn aim(
        &mut self,
        key: Key,
        (record, envelope): (&SiteRecord, &Envelope),
        sources: &[NodeId],
        limit: Option<u64>,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        if let Some(fetch) = self.work.fetches.get_mut(&key)
            && let Some(target) = &mut fetch.target
            && target.record.seq >= record.seq
        {
            if target.record.seq == record.seq {
                for source in sources {
                    target.download.add_source(*source);
                }
            }
            return Ok(());
        }
        if key.1 == Purpose::Own && self.must_wait(record) {
            self.wait_for_key(record, envelope, sources, out);
            return Ok(());
        }
        let held: BTreeSet<ContentId> = match key.1 {
            Purpose::Own => BTreeSet::new(),
            Purpose::Host(peer) => self.state.pins.walk_hosted(&*self.store, &peer)?.ids,
        };
        let begun = Download::of_version(record, limit, held, &*self.store, now_ms);
        let mut download = match begun {
            Ok(download) => download,
            Err(error) => {
                self.give_up(key, error.code, out);
                return Ok(());
            }
        };
        if let Err(error) = self.fit(&key, &mut download) {
            self.give_up(key, error.code, out);
            return Ok(());
        }
        for source in sources {
            download.add_source(*source);
        }
        let limit = download.limit();
        let complete = download.is_complete();
        let fetch = self
            .work
            .fetches
            .entry(key)
            .or_insert_with(|| Fetch::new(None, now_ms));
        fetch.reserved = limit.unwrap_or(0);
        let before = fetch.target.replace(Target {
            record: record.clone(),
            envelope: envelope.clone(),
            download,
        });
        if before.is_some() {
            // What it had fetched of the older version is of no use now.
            self.work.garbage = true;
        }
        if complete {
            self.complete(key, now_ms, out);
        }
        Ok(())
    }

    /// Everything of a version is here: it is kept from now on.
    fn complete(&mut self, key: Key, now_ms: u64, out: &mut Vec<Action>) {
        let confirmed = self
            .work
            .fetches
            .get_mut(&key)
            .and_then(|fetch| fetch.target.as_mut())
            .is_some_and(|target| target.download.confirm(&*self.store));
        if !confirmed {
            return;
        }
        let Some(target) = self
            .work
            .fetches
            .remove(&key)
            .and_then(|fetch| fetch.target)
        else {
            return;
        };
        let now = now_ms / 1000;
        if key.1 == Purpose::Own {
            // The keys may have changed since it was begun.
            if self.must_wait(&target.record) {
                self.wait_for_key(&target.record, &target.envelope, &[], out);
                self.give_up(key, NetworkCode::SealKeyMissing, out);
                return;
            }
            if let Err(error) = self.check_opens(&target.record) {
                self.not_opened(key, &target.record, error.code, out);
                return;
            }
        } else {
            self.keep_readable(&target.record.site);
        }
        if let Err(error) = self.state.sites.insert(&target.envelope, now) {
            self.give_up(key, error.code, out);
            return;
        }
        let record = target.record;
        let SiteRecord {
            site, seq, root, ..
        } = record;
        match key.1 {
            Purpose::Own => {
                self.stop_waiting(&site, seq);
                self.state.sites.release(&site);
                let before = self.keep(PinReason::Fetched { site }, &record, now, out);
                let notice = if before.is_some_and(|before| before != root) {
                    Notice::SiteUpdated { site, seq, root }
                } else {
                    Notice::SiteFetched { site, seq, root }
                };
                out.push(Action::Notify(notice));
                self.report_missing_key(&record, out);
            }
            Purpose::Host(for_peer) => {
                self.keep(PinReason::Hosted { site, for_peer }, &record, now, out);
                out.push(Action::Notify(Notice::SiteHosted {
                    site,
                    seq,
                    for_peer,
                }));
                self.answer_offer(&for_peer, &site, &HostReply::Stored { root }, out);
            }
        }
        self.announce(&site, None);
    }

    /// A sealed version is here and does not open with its key, which is the
    /// fault of its publisher. The version before it stays as it is, and the
    /// fetch has failed.
    fn not_opened(
        &mut self,
        key: Key,
        record: &SiteRecord,
        code: NetworkCode,
        out: &mut Vec<Action>,
    ) {
        let site = record.site;
        self.work.broken.insert(site, record.root);
        self.stop_waiting(&site, record.seq);
        if self.state.pins.get(&PinReason::Fetched { site }).is_some() {
            out.push(Action::Notify(Notice::SealedUnreadable {
                site,
                seq: record.seq,
                code,
            }));
        }
        self.give_up(key, code, out);
    }

    /// Ends a fetch without a result.
    fn give_up(&mut self, key: Key, code: NetworkCode, out: &mut Vec<Action>) {
        self.work.fetches.remove(&key);
        self.work.garbage = true;
        let site = key.0;
        match key.1 {
            Purpose::Own => out.push(Action::Notify(Notice::SiteFetchFailed { site, code })),
            Purpose::Host(peer) => {
                let code = match code {
                    NetworkCode::QuotaExceeded => self.no_room(site, peer),
                    code => code,
                };
                out.push(Action::Notify(Notice::Refused { peer, code }));
                self.answer_offer(&peer, &site, &host_refusal(), out);
            }
        }
    }

    /// Why there is no room for a site: for the first version, or for a new one
    /// next to the one that is here.
    fn no_room(&self, site: SiteId, for_peer: NodeId) -> NetworkCode {
        let reason = PinReason::Hosted { site, for_peer };
        if self.state.pins.get(&reason).is_some() {
            NetworkCode::UpdateNeedsRoom
        } else {
            NetworkCode::QuotaExceeded
        }
    }

    /// Takes a withdrawal, stops serving what it covers, deletes what is only
    /// hosted and passes it on. `from` is the node it came from; without one it
    /// is the person at this computer who withdraws, and then the published
    /// copy goes as well.
    fn take_withdrawal(
        &mut self,
        envelope: &Envelope,
        from: Option<NodeId>,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let now = now_ms / 1000;
        let site = SiteWithdrawal::open(envelope, now)?.site;
        if !self.follows(&site) && self.state.sites.newest(&site).is_none() {
            return Ok(());
        }
        let (withdrawal, further) = self.state.sites.withdraw(envelope, now)?;
        if !further {
            return Ok(());
        }
        let left = self
            .state
            .sites
            .current(&site)
            .map(|(record, _)| record.root);
        self.state.pins.drop_where(|pin| {
            let goes = match pin.reason {
                PinReason::Hosted { .. } => true,
                PinReason::Published { .. } => from.is_none(),
                PinReason::Fetched { .. } => false,
            };
            goes && pin.reason.site() == site && left != Some(pin.root)
        });
        self.stop_waiting(&site, withdrawal.seq_after);
        self.pins_changed(out);
        self.prune_keys(&site, out);
        let ended: Vec<Key> = self
            .work
            .fetches
            .iter()
            .filter(|((other, _), fetch)| {
                *other == site
                    && fetch
                        .target
                        .as_ref()
                        .is_some_and(|target| target.record.seq <= withdrawal.seq_after)
            })
            .map(|(key, _)| *key)
            .collect();
        for key in ended {
            self.give_up(key, NetworkCode::SiteWithdrawn, out);
        }
        out.push(Action::Notify(Notice::SiteWithdrawn {
            site,
            seq_after: withdrawal.seq_after,
            kept: self.keeps_withdrawn(&site),
        }));
        for peer in self.audience(&site, from) {
            let withdrawal = envelope.clone();
            self.queue(&peer, SiteRequest::Withdraw { withdrawal });
        }
        self.report(&site, now, out);
        self.pump_lines(now_ms, out);
        Ok(())
    }

    // ----- tur/site/1 ---------------------------------------------------

    /// Another node asks or tells something about sites.
    pub(super) fn site_request(
        &mut self,
        stream: u64,
        peer: NodeId,
        body: &[u8],
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        self.count_question(&peer, now_ms)?;
        let request: SiteRequest = decode_body(body)?;
        let may_ask = self
            .state
            .trust
            .allows(&peer, Ability::BlobFetch, now_ms / 1000);
        match request {
            SiteRequest::Announce { record } => {
                self.consider_record(&record, peer, now_ms, out)?;
                self.pump_lines(now_ms, out);
            }
            SiteRequest::Latest { site } => {
                let held = if may_ask {
                    self.held_version(&site)
                } else {
                    None
                };
                match held {
                    Some(record) => {
                        self.work.interested.entry(site).or_default().insert(peer);
                        send(stream, &SiteReply::Record { record }, out);
                    }
                    None => send(stream, &SiteReply::Unknown {}, out),
                }
                let withdrawal = self.state.sites.withdrawal(&site).cloned();
                if may_ask && let Some(withdrawal) = withdrawal {
                    self.queue(&peer, SiteRequest::Withdraw { withdrawal });
                    self.pump_sites(peer, now_ms, out);
                }
            }
            SiteRequest::Providers { site } => {
                let nodes = if may_ask {
                    self.providers(&site, &peer, now_ms / 1000)
                } else {
                    Vec::new()
                };
                send(stream, &SiteReply::Providers { nodes }, out);
            }
            SiteRequest::Withdraw { withdrawal } => {
                self.take_withdrawal(&withdrawal, Some(peer), now_ms, out)?;
            }
        }
        Ok(())
    }

    /// Counts a request about sites or hosting. One too many ends the stream.
    fn count_question(&mut self, peer: &NodeId, now_ms: u64) -> Result<(), NetworkError> {
        if self.spend(peer, Budget::SiteQuestions, 1, now_ms) {
            Ok(())
        } else {
            Err(NetworkError::new(
                NetworkCode::QuestionsOverBudget,
                format!("node {peer} asks too much about sites"),
            ))
        }
    }

    /// Who has the newest version, as far as the asking node may know: this
    /// node, and for a node of the same person also the hosts that said they
    /// have stored it.
    fn providers(&self, site: &SiteId, asker: &NodeId, now: u64) -> Vec<NodeId> {
        if self.held_version(site).is_none() {
            return Vec::new();
        }
        let mut nodes: Vec<NodeId> = vec![self.id()];
        let root = self
            .state
            .sites
            .current(site)
            .map(|(record, _)| record.root);
        if self.is_own_node(asker)
            && let Some(status) = self.state.replication.get(site)
        {
            for (node, copy) in status.hosts() {
                let has_it = copy.root.is_some() && copy.root == root;
                let trusted = self.state.trust.allows(node, Ability::Connect, now);
                if has_it && trusted && node != asker {
                    nodes.push(*node);
                }
            }
        }
        nodes.truncate(MAX_PROVIDERS);
        nodes
    }

    /// A node answers a question about a site.
    pub(super) fn site_reply(
        &mut self,
        peer: NodeId,
        body: &[u8],
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let reply: SiteReply = decode_body(body)?;
        let asked = self
            .work
            .lines
            .get_mut(&peer)
            .and_then(|line| line.site_waiting.pop_front());
        match (asked, reply) {
            // A record of another site than the one asked for proves itself
            // just as well.
            (Some(Asked::Latest), SiteReply::Record { record }) => {
                self.consider_record(&record, peer, now_ms, out)?;
                self.pump_lines(now_ms, out);
            }
            (Some(Asked::Latest), SiteReply::Unknown {}) => {}
            (Some(Asked::Providers(site)), SiteReply::Providers { nodes }) => {
                if nodes.len() > MAX_PROVIDERS {
                    return Err(unexpected("too many providers are named"));
                }
                // Only a hint: each node is asked itself.
                if self.work.fetches.contains_key(&(site, Purpose::Own)) {
                    for node in nodes {
                        if node != peer {
                            self.queue(&node, SiteRequest::Latest { site });
                            self.pump_sites(node, now_ms, out);
                        }
                    }
                }
            }
            _ => return Err(unexpected("not an answer to what was asked")),
        }
        Ok(())
    }

    // ----- tur/blob/1 ---------------------------------------------------

    /// Another node wants a blob.
    pub(super) fn blob_request(
        &mut self,
        stream: u64,
        peer: NodeId,
        body: &[u8],
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let request: BlobRequest = decode_body(body)?;
        let BlobRequest::Want { id } = request;
        // The abilities may have changed since the stream was opened.
        let now = now_ms / 1000;
        let mut allowed = self.state.trust.allows(&peer, Ability::BlobFetch, now);
        if let Some(line) = self.work.lines.get_mut(&peer) {
            if let Some(offer) = &mut line.offer {
                offer.active_ms = now_ms;
            }
            // A host that is asked to prove that it has a blob does not get it
            // here just then.
            let is_asked = line.audit.as_ref().is_some_and(|audit| {
                let mut asked = audit.challenges.iter();
                asked.any(|challenge| challenge.blob == id)
            });
            if is_asked {
                allowed = false;
            }
        }
        let size = self.store.size_of(&id).unwrap_or(0);
        if allowed && !self.spend(&peer, Budget::BlobBytes, size, now_ms) {
            allowed = false;
            self.report_refusal(peer, NetworkCode::BlobsOverBudget, now_ms, out);
        }
        let blob = if allowed {
            self.reachable_blob(&id, None, out)
        } else {
            None
        };
        match blob {
            Some(bytes) => {
                let len = bytes.len() as u64;
                send(stream, &BlobReply::Have { id, len }, out);
                out.push(Action::SendFrame {
                    stream,
                    body: bytes,
                });
            }
            None => send(stream, &BlobReply::Missing { id }, out),
        }
        Ok(())
    }

    /// A node answers a question for a blob, or sends the blob itself.
    pub(super) fn blob_reply(
        &mut self,
        peer: NodeId,
        body: &[u8],
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let Some(line) = self.work.lines.get_mut(&peer) else {
            return Ok(());
        };
        line.blob_since_ms = now_ms;
        let Some((key, wanted)) = line.blob_waiting.front().copied() else {
            return Err(unexpected("no blob was asked for"));
        };
        if let Some(len) = line.blob_body.take() {
            if body.len() as u64 != len {
                return Err(unexpected("a blob has another length than announced"));
            }
            line.blob_waiting.pop_front();
            self.blob_arrived(peer, key, &wanted, body, now_ms, out);
        } else {
            let reply: BlobReply = decode_body(body)?;
            match reply {
                BlobReply::Have { id, len }
                    if id == wanted && len > 0 && len <= MAX_BLOB as u64 =>
                {
                    line.blob_body = Some(len);
                    return Ok(());
                }
                BlobReply::Missing { id } if id == wanted => {
                    line.blob_waiting.pop_front();
                    if let Some(fetch) = self.work.fetches.get_mut(&key)
                        && let Some(target) = &mut fetch.target
                    {
                        target.download.missing(&peer, &id);
                    }
                }
                BlobReply::Have { .. } | BlobReply::Missing { .. } => {
                    return Err(unexpected("not an answer to what was asked"));
                }
            }
        }
        // There may be more to ask of this node, and of the others.
        self.pump_lines(now_ms, out);
        Ok(())
    }

    fn blob_arrived(
        &mut self,
        peer: NodeId,
        key: Key,
        id: &ContentId,
        bytes: &[u8],
        now_ms: u64,
        out: &mut Vec<Action>,
    ) {
        let Some(target) = self
            .work
            .fetches
            .get_mut(&key)
            .and_then(|fetch| fetch.target.as_mut())
        else {
            return;
        };
        let result = target
            .download
            .arrived(&peer, id, bytes, &mut *self.store, now_ms);
        let complete = target.download.is_complete();
        match result {
            Ok(Arrival::Stored) if complete => self.complete(key, now_ms, out),
            Ok(Arrival::Stored | Arrival::Unasked) => {}
            Ok(Arrival::Wrong) => {
                let count = self.work.wrong.entry(peer).or_insert(0);
                *count = count.saturating_add(1);
                out.push(Action::Notify(Notice::Refused {
                    peer,
                    code: NetworkCode::BlobWrong,
                }));
            }
            Err(error) => self.give_up(key, error.code, out),
        }
    }

    // ----- tur/host/1, as a host ----------------------------------------

    /// A publisher offers a site or audits a copy.
    pub(super) fn host_request(
        &mut self,
        stream: u64,
        peer: NodeId,
        body: &[u8],
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        self.count_question(&peer, now_ms)?;
        match decode_body::<HostRequest>(body)? {
            HostRequest::Offer { record, bytes } => {
                self.offer(stream, peer, &record, bytes, now_ms, out)?;
                self.pump_lines(now_ms, out);
                Ok(())
            }
            HostRequest::Challenge { id, nonce } => {
                let nonce: [u8; 16] = hex_decode_array(&nonce)
                    .ok_or_else(|| unexpected("the number of a challenge is not usable"))?;
                // Only what is kept for this very node: whether anything else
                // is here is not its business.
                let reply = match self.reachable_blob(&id, Some(&peer), out) {
                    Some(blob) => HostReply::Proof {
                        digest: proof_digest(&nonce, &blob),
                    },
                    None => HostReply::Missing {},
                };
                send(stream, &reply, out);
                Ok(())
            }
        }
    }

    fn offer(
        &mut self,
        stream: u64,
        peer: NodeId,
        envelope: &Envelope,
        bytes: u64,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let record = SiteRecord::open(envelope, now_ms / 1000)?;
        if let Err(error) = self.check_offer(&peer, &record, envelope, bytes, now_ms / 1000) {
            send(stream, &host_refusal(), out);
            self.record_refused(peer, &record, error.code, out);
            return Ok(());
        }
        send(stream, &HostReply::Accept {}, out);
        if let Some(line) = self.work.lines.get_mut(&peer) {
            line.offered = Some(record.site);
        }
        // If everything is here already, this ends at once.
        let key = (record.site, Purpose::Host(peer));
        let version = (&record, envelope);
        self.aim(key, version, &[peer], Some(bytes), now_ms, out)
    }

    fn check_offer(
        &self,
        peer: &NodeId,
        record: &SiteRecord,
        envelope: &Envelope,
        bytes: u64,
        now: u64,
    ) -> Result<(), NetworkError> {
        let hosting = self.state.settings.hosting_enabled;
        if !hosting || !self.state.trust.allows(peer, Ability::BlobStore, now) {
            return Err(NetworkError::new(
                NetworkCode::HostingOff,
                format!("nothing is kept for node {peer}"),
            ));
        }
        let settings = &self.state.settings;
        if record.sealed.is_some() && !takes_sealed(settings, &self.state.trust, peer) {
            return Err(NetworkError::new(
                NetworkCode::SealHostingOff,
                format!("no sealed site is kept for node {peer}"),
            ));
        }
        if self.compare(record, envelope, now)? == Standing::Older {
            return Err(NetworkError::new(
                NetworkCode::SiteRecordOld,
                format!("version {} is not the newest", record.seq),
            ));
        }
        let site = record.site;
        let reason = PinReason::Hosted {
            site,
            for_peer: *peer,
        };
        let present = self.state.pins.get(&reason);
        // The same version again, perhaps to repair it, needs no new space.
        if present.is_some_and(|pin| pin.root == record.root) {
            return Ok(());
        }
        let count = self
            .state
            .pins
            .iter()
            .filter(
                |pin| matches!(&pin.reason, PinReason::Hosted { for_peer, .. } if for_peer == peer),
            )
            .count();
        let mut room = self.room(&(site, Purpose::Host(*peer)), peer)?;
        if present.is_some() {
            // What the new version shares with what is here needs no room. How
            // much that is turns out when its manifests are here.
            let held = self.state.pins.walk_hosted(&*self.store, peer)?;
            room = room.saturating_add(held.size(&*self.store));
        }
        if bytes > room || (present.is_none() && count >= MAX_SITES_PER_PEER) {
            return Err(NetworkError::new(
                self.no_room(site, *peer),
                format!("{bytes} bytes were offered, and there is room for {room}"),
            ));
        }
        Ok(())
    }

    /// Tells a publisher what became of its offer, if it still waits.
    fn answer_offer(
        &mut self,
        peer: &NodeId,
        site: &SiteId,
        reply: &HostReply,
        out: &mut Vec<Action>,
    ) {
        let waits = self
            .work
            .lines
            .get_mut(peer)
            .is_some_and(|line| line.offered.take_if(|offered| *offered == *site).is_some());
        if !waits {
            return;
        }
        let stream = self
            .streams
            .iter()
            .find(|(_, entry)| {
                !entry.ours && entry.remote == *peer && entry.protocol == Protocol::Host
            })
            .map(|(stream, _)| *stream);
        if let Some(stream) = stream {
            send(stream, reply, out);
        }
    }

    // ----- tur/host/1, as a publisher -----------------------------------

    /// Offers a site to more nodes, and audits the hosts that are due.
    fn replicate(
        &mut self,
        site: &SiteId,
        random: &[u8; 32],
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let now = now_ms / 1000;
        let Some(envelope) = self.held_version(site) else {
            return Ok(());
        };
        let Some((record, _)) = self.state.sites.current(site) else {
            return Ok(());
        };
        let root = record.root;
        let domains = self.domains();
        let Some(status) = self.state.replication.get(site) else {
            return Ok(());
        };
        let mut offering: BTreeSet<NodeId> = BTreeSet::new();
        let mut candidates: Vec<NodeId> = Vec::new();
        for (peer, line) in &self.work.lines {
            match &line.offer {
                Some(offer) => {
                    if offer.site == *site {
                        offering.insert(*peer);
                    }
                }
                // A node that may not fetch here could not take the site.
                None => {
                    if self.state.trust.allows(peer, Ability::Connect, now)
                        && self.state.trust.allows(peer, Ability::BlobFetch, now)
                    {
                        candidates.push(*peer);
                    }
                }
            }
        }
        let offers = status.to_offer(&root, now, &candidates, &offering, &domains);
        let audits: Vec<NodeId> = status
            .to_audit(&root, now)
            .into_iter()
            .filter(|peer| {
                self.work
                    .lines
                    .get(peer)
                    .is_some_and(|line| line.audit.is_none())
            })
            .collect();
        if offers.is_empty() && audits.is_empty() {
            return Ok(());
        }
        let walk = Walk::of_version(&*self.store, record)?;
        let bytes = walk.size(&*self.store);
        // Read once, and only if somebody is audited.
        let mut sizes: BTreeMap<ContentId, u64> = BTreeMap::new();
        if !audits.is_empty() {
            let size_of = |id: &ContentId| self.store.size_of(id).unwrap_or(0);
            sizes.extend(walk.ids.iter().map(|id| (*id, size_of(id))));
        }
        for peer in audits {
            // Until it has answered once, the manifest is among the blobs.
            let is_first = status
                .host(&peer)
                .is_none_or(|copy| copy.last_answered_at.is_none());
            let first = is_first.then_some(root);
            let challenges = draw_challenges(random, site, &peer, first, &sizes);
            if let Some(line) = self.work.lines.get_mut(&peer) {
                line.audit = Some(Audit {
                    site: *site,
                    root,
                    challenges,
                    answers: 0,
                    sent: false,
                    since_ms: now_ms,
                    wrong: false,
                    missing: false,
                    unreadable: None,
                });
            }
        }
        if offers.is_empty() {
            return Ok(());
        }
        for peer in offers {
            if let Some(status) = self.state.replication.get_mut(site) {
                status.offered(peer);
            }
            if let Some(line) = self.work.lines.get_mut(&peer) {
                line.offer = Some(Offer {
                    site: *site,
                    record: envelope.clone(),
                    bytes,
                    sent: false,
                    active_ms: now_ms,
                });
            }
        }
        out.push(Action::Persist(StateFile::Replication));
        Ok(())
    }

    /// A host answers an offer or a challenge.
    pub(super) fn host_reply(
        &mut self,
        peer: NodeId,
        body: &[u8],
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let reply: HostReply = decode_body(body)?;
        let Some(line) = self.work.lines.get_mut(&peer) else {
            return Ok(());
        };
        match reply {
            HostReply::Accept {} => {
                if let Some(offer) = &mut line.offer {
                    offer.active_ms = now_ms;
                }
            }
            HostReply::Refuse { .. } => self.offer_ended(&peer, now_ms, out),
            HostReply::Stored { root } => {
                // It may be a later version than the one that was offered, if
                // the host heard of it in the meantime.
                if let Some(offer) = line.offer.take()
                    && let Some(status) = self.state.replication.get_mut(&offer.site)
                {
                    status.stored(peer, root, now_ms / 1000);
                    out.push(Action::Persist(StateFile::Replication));
                }
            }
            HostReply::Proof { digest } => {
                self.challenge_answered(peer, Some(&digest), now_ms, out)?;
            }
            HostReply::Missing {} => self.challenge_answered(peer, None, now_ms, out)?,
        }
        Ok(())
    }

    /// A node does not take what it was offered.
    pub(super) fn offer_ended(&mut self, peer: &NodeId, now_ms: u64, out: &mut Vec<Action>) {
        let offer = self
            .work
            .lines
            .get_mut(peer)
            .and_then(|line| line.offer.take());
        if let Some(offer) = offer
            && let Some(status) = self.state.replication.get_mut(&offer.site)
        {
            status.refused(*peer, now_ms / 1000);
            out.push(Action::Persist(StateFile::Replication));
            out.push(Action::Notify(Notice::Refused {
                peer: *peer,
                code: NetworkCode::HostRefused,
            }));
        }
    }

    /// A host answers the next challenge of its audit, with a proof or by saying
    /// that it does not have the blob. The audit has a result after the last
    /// answer.
    fn challenge_answered(
        &mut self,
        peer: NodeId,
        digest: Option<&str>,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let audit = self
            .work
            .lines
            .get_mut(&peer)
            .and_then(|line| line.audit.as_mut())
            .filter(|audit| audit.sent);
        let Some(audit) = audit else {
            return Err(unexpected("no proof was asked for"));
        };
        let Some(challenge) = audit.challenges.get(audit.answers).copied() else {
            return Err(unexpected("no proof was asked for"));
        };
        audit.answers += 1;
        match digest {
            None => audit.missing = true,
            Some(digest) => match self.store.get(&challenge.blob) {
                Ok(Some(blob)) => {
                    audit.wrong |= digest != proof_digest(&challenge.nonce, &blob);
                }
                // This node cannot tell, which is not the host's fault.
                Ok(None) => audit.unreadable = Some(NetworkCode::BlobMissing),
                Err(error) => audit.unreadable = Some(error.code),
            },
        }
        if audit.answers < audit.challenges.len() {
            return Ok(());
        }
        let ended = self
            .work
            .lines
            .get_mut(&peer)
            .and_then(|line| line.audit.take());
        if let Some(audit) = ended {
            let passed = !audit.wrong && !audit.missing;
            // A host that lies about one blob is not believed about another.
            let admitted = audit.missing && !audit.wrong;
            match audit.unreadable {
                Some(code) if passed => self.audit_void(&peer, &audit, code, out),
                _ => self.audited(&peer, &audit, passed, admitted, now_ms, out),
            }
        }
        Ok(())
    }

    /// Notes the result of an audit.
    fn audited(
        &mut self,
        peer: &NodeId,
        audit: &Audit,
        passed: bool,
        admitted: bool,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) {
        let now = now_ms / 1000;
        let Some(status) = self.state.replication.get_mut(&audit.site) else {
            return;
        };
        // The host may have stored another version since it was asked.
        if status.host(peer).and_then(|copy| copy.root) != Some(audit.root) {
            return;
        }
        if passed {
            status.passed(peer, now);
        } else {
            status.failed(peer, admitted, now);
            out.push(Action::Notify(Notice::Refused {
                peer: *peer,
                code: NetworkCode::AuditFailed,
            }));
        }
        out.push(Action::Persist(StateFile::Replication));
        self.report(&audit.site, now, out);
    }

    /// An audit without a result, because this node cannot read its own copy.
    fn audit_void(
        &mut self,
        peer: &NodeId,
        audit: &Audit,
        code: NetworkCode,
        out: &mut Vec<Action>,
    ) {
        out.push(Action::Notify(Notice::StoreFailed { code }));
        if let Some(status) = self.state.replication.get_mut(&audit.site) {
            status.postpone(peer);
        }
    }

    /// Tells the person when the number of hosts that answer has changed.
    fn report(&mut self, site: &SiteId, now: u64, out: &mut Vec<Action>) {
        let Some(status) = self.state.replication.get(site) else {
            return;
        };
        let root = self
            .state
            .sites
            .current(site)
            .map(|(record, _)| record.root);
        let asked = status.goal.copies;
        let answered = self.count_answered(status, root, now);
        if self.work.reported.insert(*site, (asked, answered)) != Some((asked, answered)) {
            out.push(Action::Notify(Notice::HostingChanged {
                site: *site,
                asked,
                answered,
            }));
        }
    }
}

/// What every node is told whose offer is not taken.
fn host_refusal() -> HostReply {
    HostReply::Refuse {
        code: NetworkCode::HostRefused.as_str().to_owned(),
    }
}
