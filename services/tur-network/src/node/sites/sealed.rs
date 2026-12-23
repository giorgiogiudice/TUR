// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! What a [`Node`] does about the keys of sealed sites.
//!
//! **An experiment, for test data only** (see [`crate::seal`]).
//!
//! Fetching, hosting and auditing a sealed site is no matter of this module:
//! that is done without a key, by the same code as for an open site.
//!
//! # Who is given a key
//!
//! Only the node that publishes a site gives its keys. It gives them to nodes
//! of the same person with the ability `seal-keys`, and the key of the current
//! epoch to the readers of the site. It decides that for each question, on
//! what is so at that moment, and remembers nothing of the question. The other
//! node is never told why it gets no key.
//!
//! That a site is published here is read off the entry in
//! [`crate::sealkeys::SealedSites`]. The node never sees the key that signs.
//!
//! # Who asks
//!
//! A key is never sent to a node that does not ask. A node that may ask is told
//! so (`have`). It asks at once if the site is one of the same person, and
//! otherwise when its own person fetches the site. With `sealed_keys` off it
//! neither asks nor listens.
//!
//! # A version that can be read is not given up for one that cannot
//!
//! While the version the person fetched opens with a key that is here, or would
//! if no blob of it were missing or damaged, a newer one whose key is missing is
//! not fetched. It is remembered, the person is told once, and its key is asked
//! for. When the key comes, the version is fetched, and it takes the place of
//! the other one only if it opens. What is remembered is not written to the
//! disk: after a restart the first node that is asked for the newest version
//! tells of it again, and the person hears of it again.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::{Awaited, BLOB_PATIENCE_MS, Purpose, REFRESH_MS, unexpected};
use crate::blobstore::PinReason;
use crate::codes::{NetworkCode, NetworkError};
use crate::content::ContentId;
use crate::envelope::Envelope;
use crate::exchange::{KeyReply, KeyRequest};
use crate::identity::NodeId;
use crate::node::{Action, Node, Notice, SealedCommand, StateFile, send};
use crate::seal::{ReadKey, SealRandom};
use crate::sealed::{SealedVersion, check_read_key};
use crate::sealkeys::PrintedKey;
use crate::settings::{HostingSealed, Settings};
use crate::site::{SiteId, SiteRecord, Standing};
use crate::trust::{Role, TrustStore};
use crate::wire::decode_body;

/// For how many sites one node may say that it has a key.
const MAX_OFFERS: usize = 1024;

/// How many offers of sites the person is told of, until the node starts again.
const MAX_TOLD: usize = 4096;

/// What is under way about keys with one connected node.
#[derive(Debug, Default)]
pub(super) struct KeyLine {
    pub(super) queue: VecDeque<KeyRequest>,
    /// The questions that have no answer yet.
    waiting: VecDeque<(SiteId, u64)>,
    /// When the oldest of them began to wait.
    since_ms: u64,
    /// What the other node says it has: the newest epoch of each site.
    offers: BTreeMap<SiteId, u64>,
    /// When it was asked for a key.
    asked: BTreeMap<(SiteId, u64), u64>,
    /// It was told of the keys it may ask for.
    told: bool,
    /// It is not told of them before this time.
    tell_ms: u64,
}

impl KeyLine {
    /// The stream ended. A node that does not know the protocol refuses it, so
    /// it is not opened again before long.
    pub(super) fn broken(&mut self, now_ms: u64) {
        self.queue.clear();
        self.waiting.clear();
        self.told = false;
        self.tell_ms = now_ms.saturating_add(REFRESH_MS);
    }

    /// Lets the other node be told once more, at once.
    fn tell_again(&mut self) {
        self.told = false;
        self.tell_ms = 0;
    }

    /// Whether an answer is owed for too long.
    pub(super) fn is_silent(&self, now_ms: u64) -> bool {
        !self.waiting.is_empty() && now_ms.saturating_sub(self.since_ms) >= BLOB_PATIENCE_MS
    }

    /// Sends everything that waits.
    pub(super) fn send_all(&mut self, stream: u64, now_ms: u64, out: &mut Vec<Action>) {
        if self.waiting.is_empty() {
            self.since_ms = now_ms;
        }
        while let Some(request) = self.queue.pop_front() {
            send(stream, &request, out);
            if let KeyRequest::Want { site, epoch } = request {
                self.waiting.push_back((site, epoch));
            }
        }
    }
}

/// Whether sealed sites are kept for this node, if any sites are.
pub(super) fn takes_sealed(settings: &Settings, trust: &TrustStore, peer: &NodeId) -> bool {
    match settings.hosting_sealed {
        HostingSealed::Nobody => false,
        HostingSealed::OwnNodes => trust
            .active(peer)
            .is_some_and(|entry| entry.role == Role::OwnNode),
        HostingSealed::EveryoneAllowed => true,
    }
}

fn epoch_of(record: &SiteRecord) -> Option<u64> {
    record.sealed.as_ref().map(|sealed| sealed.epoch)
}

impl Node {
    /// Opens the version of a sealed site that is kept here, with the key that
    /// is here. A copy that the person published or fetched is taken before one
    /// that is only hosted.
    ///
    /// # Errors
    ///
    /// * [`NetworkCode::SiteUnknown`] if no version of it is kept, or the site
    ///   is not sealed.
    /// * [`NetworkCode::SealKeyMissing`] if there is no key for it.
    /// * Those of [`SealedVersion::open`].
    pub fn sealed_version(
        &self,
        site: &SiteId,
    ) -> Result<(SiteRecord, SealedVersion), NetworkError> {
        let mut roots: Vec<(u8, ContentId)> = self
            .state
            .pins
            .iter()
            .filter(|pin| pin.sealed && pin.reason.site() == *site)
            .map(|pin| match pin.reason {
                PinReason::Published { .. } => (0, pin.root),
                PinReason::Fetched { .. } => (1, pin.root),
                PinReason::Hosted { .. } => (2, pin.root),
            })
            .collect();
        roots.sort_unstable();
        let record = roots
            .first()
            .and_then(|(_, root)| self.state.sites.version(site, root))
            .ok_or_else(|| {
                NetworkError::new(
                    NetworkCode::SiteUnknown,
                    format!("no sealed version of {site} is kept here"),
                )
            })?;
        let Some(key) = self.state.sealed_keys.for_record(record) else {
            return Err(key_missing(record));
        };
        let version = SealedVersion::open(&*self.store, record, key)?;
        Ok((record.clone(), version))
    }

    // ----- Requests of this computer ------------------------------------

    /// What the person asks for about sealed sites. None of it needs a
    /// connection.
    pub(in crate::node) fn sealed_command(
        &mut self,
        command: SealedCommand,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let now = now_ms / 1000;
        match command {
            SealedCommand::Create { site, random } => {
                let newest = self.state.sites.newest(&site).map(|(record, _)| record);
                self.state
                    .sealed_sites
                    .create(site, random.generation(), newest)?;
                out.push(Action::Persist(StateFile::SealedSites));
            }
            SealedCommand::Prepare { site, random } => self.prepare(site, &random, now, out)?,
            SealedCommand::Share { site, with } => {
                if self.state.trust.active(&with).is_none() {
                    return Err(NetworkError::new(
                        NetworkCode::PeerUnknown,
                        format!("node {with} is not trusted"),
                    ));
                }
                if self.state.sealed_sites.share(&site, with, now)? {
                    out.push(Action::Persist(StateFile::SealedSites));
                }
                // Also if it was one already: the person asks for it.
                self.tell_of_key(&with, &site);
            }
            SealedCommand::Unshare { site, node } => {
                self.state.sealed_sites.unshare(&site, &node)?;
                self.rotation_due(&[site], out);
            }
            SealedCommand::Rotate { site } => {
                self.state.sealed_sites.rotate(&site, None)?;
                self.rotation_due(&[site], out);
            }
            SealedCommand::Reseal { site, random } => {
                let generation = random.generation();
                self.state.sealed_sites.rotate(&site, Some(generation))?;
                self.rotation_due(&[site], out);
            }
            SealedCommand::TakeKey { key } => self.take_printed(&key, now_ms, out)?,
            SealedCommand::Configure {
                sealed_keys,
                hosting_sealed,
            } => {
                self.state.settings.sealed_keys = sealed_keys;
                self.state.settings.hosting_sealed = hosting_sealed;
                out.push(Action::Persist(StateFile::Settings));
                self.drop_foreign_keys(out);
                self.drop_unentitled(now_ms, out);
            }
        }
        if self.state.settings.enabled {
            self.pump_lines(now_ms, out);
        }
        Ok(())
    }

    fn prepare(
        &mut self,
        site: SiteId,
        random: &SealRandom,
        now: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let newest = self.state.sites.newest(&site).map(|(record, _)| record);
        let key = random.read_key();
        let fresh = (&key, random.generation());
        let keys = &mut self.state.sealed_keys;
        let (new_key, new_entry) = self
            .state
            .sealed_sites
            .prepare(site, keys, newest, fresh, now)?;
        // The key first of all: nothing may be signed before it is written.
        if new_key {
            out.push(Action::Persist(StateFile::SealedKeys));
        }
        if new_entry {
            out.push(Action::Persist(StateFile::SealedSites));
        }
        Ok(())
    }

    fn take_printed(
        &mut self,
        printed: &PrintedKey,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let PrintedKey { site, epoch, key } = printed;
        let published = self.state.sealed_sites.get(site).is_some();
        if !self.state.settings.sealed_keys && !published {
            return Err(NetworkError::new(
                NetworkCode::SealKeyMissing,
                "sealed_keys is switched off, so no key is kept",
            ));
        }
        let known = self.known_of_epoch(site, *epoch);
        let Some(record) = known.first() else {
            return Err(NetworkError::new(
                NetworkCode::SealKeyWrong,
                format!("no version of {site} in epoch {epoch} is known here"),
            ));
        };
        for other in &known {
            check_read_key(other, key)?;
        }
        let now = now_ms / 1000;
        if self.state.sealed_keys.take(record, key, None, now)? {
            self.key_arrived(*site, *epoch, None, now_ms, out)?;
        }
        Ok(())
    }

    /// The records of an epoch that a key has to fit: the newest one in the
    /// book, and the one that waits for its key.
    fn known_of_epoch(&self, site: &SiteId, epoch: u64) -> Vec<SiteRecord> {
        let held = self.state.sites.of_epoch(site, epoch);
        let awaited = self.work.awaited.get(site).map(|awaited| &awaited.record);
        let awaited = awaited.filter(|record| epoch_of(record) == Some(epoch));
        held.map(|(record, _)| record)
            .into_iter()
            .chain(awaited)
            .cloned()
            .collect()
    }

    fn rotation_due(&self, sites: &[SiteId], out: &mut Vec<Action>) {
        out.push(Action::Persist(StateFile::SealedSites));
        for &site in sites {
            out.push(Action::Notify(Notice::RotationDue { site }));
        }
    }

    // ----- What other parts of the node have to say ---------------------

    /// Checks that a record of this computer is of the kind its site is, and
    /// that this computer can read what it is about to publish.
    pub(super) fn check_publishable(&self, record: &SiteRecord) -> Result<(), NetworkError> {
        let known = self.state.sealed_sites.get(&record.site).is_some();
        if record.sealed.is_none() {
            if known {
                return Err(NetworkError::new(
                    NetworkCode::SealHistoryInvalid,
                    format!("{} was made as a sealed site", record.site),
                ));
            }
            return Ok(());
        }
        if !known || self.state.sealed_keys.for_record(record).is_none() {
            return Err(key_missing(record));
        }
        Ok(())
    }

    /// A version of a site of this computer was taken into the book.
    pub(super) fn sealed_published(&mut self, record: &SiteRecord, out: &mut Vec<Action>) {
        let Some(epoch) = epoch_of(record) else {
            return;
        };
        if self.state.sealed_sites.published(&record.site, epoch) {
            out.push(Action::Persist(StateFile::SealedSites));
            let peers: Vec<NodeId> = self.work.lines.keys().copied().collect();
            for peer in peers {
                self.tell_of_key(&peer, &record.site);
            }
        }
    }

    /// The trust in a node changed. `before` says whether it was given every
    /// key until now, and `revoked` whether it is not trusted any more.
    pub(in crate::node) fn trust_changed(
        &mut self,
        peer: &NodeId,
        before: bool,
        revoked: bool,
        out: &mut Vec<Action>,
    ) {
        let after = self.state.trust.reads_sealed(peer);
        let due = self
            .state
            .sealed_sites
            .node_lost(peer, before && !after, revoked);
        if !due.is_empty() {
            self.rotation_due(&due, out);
        }
        if after
            && !before
            && let Some(line) = self.work.lines.get_mut(peer)
        {
            line.keys.tell_again();
        }
    }

    /// Whether the person fetched a version of a sealed site that they can read
    /// with a key that is here, or could if no blob of it were missing or
    /// damaged. If they give up their copy, the key goes with it. False for an
    /// open site, and for a copy that is only hosted.
    pub fn reads_kept(&self, site: &SiteId) -> bool {
        let pin = self.state.pins.get(&PinReason::Fetched { site: *site });
        let kept = pin.and_then(|pin| self.state.sites.version(site, &pin.root));
        kept.is_some_and(|kept| {
            let key = self.state.sealed_keys.for_record(kept);
            key.is_some_and(|key| SealedVersion::is_worth_keeping(&*self.store, kept, key))
        })
    }

    /// Whether the person would lose what they can read if this version took the
    /// place of the one that is kept: there is no key for it, and there is a
    /// good one for the other ([`Node::reads_kept`]).
    pub(super) fn must_wait(&self, record: &SiteRecord) -> bool {
        let site = record.site;
        let keys = &self.state.sealed_keys;
        let epoch = epoch_of(record);
        if epoch.is_none_or(|epoch| keys.get(&site, epoch).is_some()) {
            return false;
        }
        let pin = self.state.pins.get(&PinReason::Fetched { site });
        pin.is_some_and(|pin| pin.root != record.root) && self.reads_kept(&site)
    }

    /// Remembers a version until its key comes, unless a later one is
    /// remembered. The person is told of each once.
    pub(super) fn wait_for_key(
        &mut self,
        record: &SiteRecord,
        envelope: &Envelope,
        sources: &[NodeId],
        out: &mut Vec<Action>,
    ) {
        let site = record.site;
        let known = self.work.awaited.get_mut(&site);
        match known.filter(|known| known.record.seq >= record.seq) {
            Some(known) => {
                if known.record.seq == record.seq {
                    known.sources.extend(sources);
                }
            }
            None => {
                let awaited = Awaited {
                    record: record.clone(),
                    envelope: envelope.clone(),
                    sources: sources.iter().copied().collect(),
                };
                self.work.awaited.insert(site, awaited);
                self.report_missing_key(record, out);
            }
        }
        // The person asked for the newest version, and it cannot be had now.
        let own = (site, Purpose::Own);
        let fetch = self.work.fetches.get(&own);
        if fetch.is_some_and(|fetch| fetch.target.is_none()) {
            self.give_up(own, NetworkCode::SealKeyMissing, out);
        }
    }

    /// Forgets the version that waits for its key if its number is not above
    /// this one.
    pub(super) fn stop_waiting(&mut self, site: &SiteId, up_to: u64) {
        let awaited = self.work.awaited.get(site);
        if awaited.is_some_and(|awaited| awaited.record.seq <= up_to) {
            self.work.awaited.remove(site);
        }
    }

    /// Whether a sealed version is newer than the one the person keeps.
    pub(super) fn is_behind(&self, record: &SiteRecord) -> bool {
        let site = record.site;
        let pin = self.state.pins.get(&PinReason::Fetched { site });
        let kept = pin.and_then(|pin| self.state.sites.version(&site, &pin.root));
        record.sealed.is_some() && kept.is_some_and(|kept| kept.seq < record.seq)
    }

    /// A version that is only hosted is about to enter the book. The person may
    /// go on reading an older one, for which its record is needed.
    pub(super) fn keep_readable(&mut self, site: &SiteId) {
        let pin = self.state.pins.get(&PinReason::Fetched { site: *site });
        if let Some(pin) = pin.filter(|pin| pin.sealed) {
            self.state.sites.set_aside(site, &pin.root);
        }
    }

    /// Everything of a version the person wants is here. It may take the place
    /// of the one before it, unless there is a key and it does not open. Without
    /// a key nobody can tell; [`Node::must_wait`] is asked before.
    ///
    /// # Errors
    ///
    /// Those of [`SealedVersion::open`].
    pub(super) fn check_opens(&self, record: &SiteRecord) -> Result<(), NetworkError> {
        let Some(epoch) = epoch_of(record) else {
            return Ok(());
        };
        match self.state.sealed_keys.get(&record.site, epoch) {
            Some(key) => SealedVersion::open(&*self.store, record, key).map(|_| ()),
            None => Ok(()),
        }
    }

    /// Tells the person if there is no key for a version.
    pub(super) fn report_missing_key(&self, record: &SiteRecord, out: &mut Vec<Action>) {
        if let Some(epoch) = epoch_of(record)
            && self.state.sealed_keys.for_record(record).is_none()
        {
            out.push(Action::Notify(Notice::SealedKeyMissing {
                site: record.site,
                seq: record.seq,
                epoch,
            }));
        }
    }

    /// Deletes the keys of a site for epochs that no version kept here uses any
    /// more. A key for a later epoch may have come before its version, and the
    /// publisher's next key is used by none yet, so both stay.
    pub(super) fn prune_keys(&mut self, site: &SiteId, out: &mut Vec<Action>) {
        let mut used: BTreeSet<u64> = BTreeSet::new();
        for pin in self.state.pins.iter() {
            if !pin.sealed || pin.reason.site() != *site {
                continue;
            }
            // Without its record nobody can say which key it needs.
            let Some(record) = self.state.sites.version(site, &pin.root) else {
                return;
            };
            used.extend(epoch_of(record));
        }
        let entry = self.state.sealed_sites.get(site);
        let current = entry.map(|entry| entry.epoch());
        let newest = used.last().copied();
        let dropped = self.state.sealed_keys.drop_where(|other, epoch| {
            other == site
                && !used.contains(&epoch)
                && newest.is_none_or(|newest| epoch < newest)
                && current.is_none_or(|current| epoch < current)
        });
        if dropped {
            out.push(Action::Persist(StateFile::SealedKeys));
        }
    }

    /// With `sealed_keys` off, no key is kept but those of the sites that are
    /// published here.
    pub(super) fn drop_foreign_keys(&mut self, out: &mut Vec<Action>) {
        if self.state.settings.sealed_keys {
            return;
        }
        let sites = &self.state.sealed_sites;
        let pins = &self.state.pins;
        let is_published = |site: &SiteId| {
            let published = PinReason::Published { site: *site };
            sites.get(site).is_some() || pins.get(&published).is_some()
        };
        let keys = &mut self.state.sealed_keys;
        let dropped = keys.drop_where(|site, _| !is_published(site));
        // Without keys there is no version left that must not be lost.
        self.work.awaited.retain(|site, _| is_published(site));
        if dropped {
            out.push(Action::Persist(StateFile::SealedKeys));
        }
    }

    // ----- Giving -------------------------------------------------------

    /// The key a node asks for, and a record to compare it with. `None` if it
    /// is not here.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::SealKeyRefused`] if the node is not entitled to it.
    fn key_for(
        &self,
        peer: &NodeId,
        site: &SiteId,
        epoch: u64,
    ) -> Result<Option<(ReadKey, Envelope)>, NetworkCode> {
        let trust = &self.state.trust;
        let entry = self.state.sealed_sites.get(site);
        let entitled = entry.is_some_and(|entry| {
            let reads = entry.is_reader(peer) && epoch == entry.epoch();
            trust.reads_sealed(peer) || (reads && trust.active(peer).is_some())
        });
        if !entitled {
            return Err(NetworkCode::SealKeyRefused);
        }
        let Some((record, envelope)) = self.state.sites.of_epoch(site, epoch) else {
            return Ok(None);
        };
        let key = self.state.sealed_keys.for_record(record);
        Ok(key.map(|key| (key.clone(), envelope.clone())))
    }

    /// Tells a connected node that it may ask for the current key of a site, if
    /// that is so.
    fn tell_of_key(&mut self, peer: &NodeId, site: &SiteId) {
        let epoch = self.state.sealed_sites.get(site).map(|entry| entry.epoch());
        let Some(epoch) = epoch else {
            return;
        };
        if !matches!(self.key_for(peer, site, epoch), Ok(Some(_))) {
            return;
        }
        let request = KeyRequest::Have { site: *site, epoch };
        if let Some(line) = self.work.lines.get_mut(peer)
            && !line.keys.queue.contains(&request)
        {
            line.keys.queue.push_back(request);
        }
    }

    /// Queues what a node is to be told and asked about keys, if it is time.
    pub(super) fn refresh_keys(&mut self, peer: &NodeId, now_ms: u64) {
        let Some(line) = self.work.lines.get_mut(peer) else {
            return;
        };
        if !line.keys.told && now_ms >= line.keys.tell_ms {
            line.keys.told = true;
            let sites: Vec<SiteId> = self
                .state
                .sealed_sites
                .iter()
                .map(|(site, _)| *site)
                .collect();
            for site in sites {
                self.tell_of_key(peer, &site);
            }
        }
        self.ask_for_keys(peer, now_ms);
    }

    // ----- Asking -------------------------------------------------------

    /// The epochs of a site for which a key is missing and this node is to be
    /// asked. `offered` is the epoch it says it has.
    fn needed_epochs(&self, peer: &NodeId, site: &SiteId, offered: u64) -> BTreeSet<u64> {
        let mut epochs: BTreeSet<u64> = BTreeSet::new();
        let pin = self.state.pins.get(&PinReason::Fetched { site: *site });
        if let Some(pin) = pin.filter(|pin| pin.sealed) {
            let record = self.state.sites.version(site, &pin.root);
            epochs.extend(record.and_then(epoch_of));
        }
        let fetch = self.work.fetches.get(&(*site, Purpose::Own));
        if let Some(target) = fetch.and_then(|fetch| fetch.target.as_ref()) {
            epochs.extend(epoch_of(&target.record));
        }
        let awaited = self.work.awaited.get(site);
        epochs.extend(awaited.and_then(|awaited| epoch_of(&awaited.record)));
        let is_newer = epochs.last().is_none_or(|newest| offered >= *newest);
        if is_newer && self.is_own_node(peer) {
            epochs.insert(offered);
        }
        epochs.retain(|epoch| self.state.sealed_keys.get(site, *epoch).is_none());
        epochs
    }

    fn ask_for_keys(&mut self, peer: &NodeId, now_ms: u64) {
        if !self.state.settings.sealed_keys {
            return;
        }
        let Some(line) = self.work.lines.get(peer) else {
            return;
        };
        let mut wanted: Vec<(SiteId, u64)> = Vec::new();
        for (site, offered) in &line.keys.offers {
            for epoch in self.needed_epochs(peer, site, *offered) {
                let asked = line.keys.asked.get(&(*site, epoch));
                if asked.is_none_or(|at| now_ms >= at.saturating_add(REFRESH_MS)) {
                    wanted.push((*site, epoch));
                }
            }
        }
        let Some(line) = self.work.lines.get_mut(peer) else {
            return;
        };
        for (site, epoch) in wanted {
            line.keys.asked.insert((site, epoch), now_ms);
            line.keys.queue.push_back(KeyRequest::Want { site, epoch });
        }
    }

    // ----- tur/key/1 ----------------------------------------------------

    /// Another node says that it has a key, or asks for one.
    pub(in crate::node) fn key_request(
        &mut self,
        stream: u64,
        peer: NodeId,
        body: &[u8],
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        self.count_question(&peer, now_ms)?;
        match decode_body::<KeyRequest>(body)? {
            KeyRequest::Have { site, epoch } => {
                self.key_offered(peer, site, epoch, out);
                self.pump_sites(peer, now_ms, out);
            }
            KeyRequest::Want { site, epoch } => {
                let reply = match self.key_for(&peer, &site, epoch) {
                    Ok(Some((key, record))) => KeyReply::Grant {
                        site,
                        epoch,
                        key,
                        record,
                    },
                    Ok(None) => KeyReply::None { site, epoch },
                    Err(code) => {
                        self.report_refusal(peer, code, now_ms, out);
                        KeyReply::None { site, epoch }
                    }
                };
                send(stream, &reply, out);
            }
        }
        Ok(())
    }

    fn key_offered(&mut self, peer: NodeId, site: SiteId, epoch: u64, out: &mut Vec<Action>) {
        let published = self.state.sealed_sites.get(&site).is_some();
        if !self.state.settings.sealed_keys || published || epoch == 0 {
            return;
        }
        let Some(line) = self.work.lines.get_mut(&peer) else {
            return;
        };
        let offers = &mut line.keys.offers;
        if offers.len() >= MAX_OFFERS && !offers.contains_key(&site) {
            return;
        }
        offers.insert(site, epoch);
        let fetched = self.state.pins.get(&PinReason::Fetched { site }).is_some()
            || self.work.fetches.contains_key(&(site, Purpose::Own));
        let is_known = fetched || self.is_own_node(&peer);
        let told = &mut self.work.told_of;
        if !is_known && told.len() < MAX_TOLD && told.insert((site, peer)) {
            out.push(Action::Notify(Notice::SealedOffered { site, by: peer }));
        }
    }

    /// Another node answers a question for a key.
    pub(in crate::node) fn key_reply(
        &mut self,
        peer: NodeId,
        body: &[u8],
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let reply: KeyReply = decode_body(body)?;
        let Some(line) = self.work.lines.get_mut(&peer) else {
            return Ok(());
        };
        line.keys.since_ms = now_ms;
        let asked = line.keys.waiting.pop_front();
        match reply {
            KeyReply::None { site, epoch } if asked == Some((site, epoch)) => Ok(()),
            KeyReply::Grant {
                site,
                epoch,
                key,
                record,
            } if asked == Some((site, epoch)) => {
                self.take_grant(peer, (site, epoch), &key, &record, now_ms, out)?;
                // A version may have waited for it.
                self.pump_lines(now_ms, out);
                Ok(())
            }
            KeyReply::None { .. } | KeyReply::Grant { .. } => {
                Err(unexpected("not an answer to what was asked"))
            }
        }
    }

    /// Takes a key that was given, if it fits the record that came with it and
    /// those that are known here.
    fn take_grant(
        &mut self,
        peer: NodeId,
        (site, epoch): (SiteId, u64),
        key: &ReadKey,
        envelope: &Envelope,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let now = now_ms / 1000;
        if !self.state.settings.sealed_keys {
            // It was switched off since the question was asked.
            return Ok(());
        }
        let record = SiteRecord::open(envelope, now)?;
        if record.site != site || epoch_of(&record) != Some(epoch) {
            return Err(NetworkError::new(
                NetworkCode::SealKeyWrong,
                format!("node {peer} sent a key with the record of another site or epoch"),
            ));
        }
        for known in &self.known_of_epoch(&site, epoch) {
            check_read_key(known, key)?;
        }
        if self.state.sealed_keys.take(&record, key, Some(peer), now)? {
            self.key_arrived(site, epoch, Some(peer), now_ms, out)?;
        }
        Ok(())
    }

    /// A key was stored. If a version of the site is here, it can be opened now,
    /// or shows that it is broken. If one has waited for the key, it is fetched.
    fn key_arrived(
        &mut self,
        site: SiteId,
        epoch: u64,
        from: Option<NodeId>,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        out.push(Action::Persist(StateFile::SealedKeys));
        out.push(Action::Notify(Notice::SealedKeyArrived {
            site,
            epoch,
            from,
        }));
        let pin = self.state.pins.get(&PinReason::Fetched { site });
        let record = pin.and_then(|pin| self.state.sites.version(&site, &pin.root));
        if let Some(record) = record.filter(|record| epoch_of(record) == Some(epoch))
            && let Err(error) = self.check_opens(record)
        {
            out.push(Action::Notify(Notice::SealedUnreadable {
                site,
                seq: record.seq,
                code: error.code,
            }));
        }
        let awaited = self.work.awaited.get(&site);
        if awaited.is_none_or(|awaited| epoch_of(&awaited.record) != Some(epoch)) {
            return Ok(());
        }
        let Some(awaited) = self.work.awaited.remove(&site) else {
            return Ok(());
        };
        // If it contradicts what was learnt since, it is forgotten here. The
        // person hears why when a node tells of it again.
        let version = (&awaited.record, &awaited.envelope);
        let standing = self.compare(version.0, version.1, now_ms / 1000);
        if !matches!(standing, Ok(Standing::Newer | Standing::Newest)) {
            return Ok(());
        }
        // Without a node that is connected, it is searched for as any fetch.
        let lines = &self.work.lines;
        let sources: Vec<NodeId> = awaited
            .sources
            .iter()
            .copied()
            .filter(|node| lines.contains_key(node))
            .collect();
        let own = (site, Purpose::Own);
        self.aim(own, version, &sources, None, now_ms, out)
    }
}

fn key_missing(record: &SiteRecord) -> NetworkError {
    NetworkError::new(
        NetworkCode::SealKeyMissing,
        format!(
            "there is no key for version {} of {}",
            record.seq, record.site
        ),
    )
}
