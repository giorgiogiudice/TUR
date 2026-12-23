// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The task that owns the ledger.
//!
//! It does one thing at a time: a tick, a message, or a question. An engine
//! answers an event with a list of actions, and they are carried out in their
//! order before the next event is looked at. **`Persist` comes before what
//! depends on it**, and [`Store`] returns only when the disk has confirmed the
//! write. So a vote is on the disk before it is on the network. If a write of
//! the witness fails, the rest of the list is thrown away and the witness is
//! gone until the daemon is started again.
//!
//! Signatures are checked and files are written within a step, so each one runs
//! inside [`block_in_place`], as those of the core do.
//!
//! # Both engines on one computer
//!
//! A witness is a follower as well, with a chain of its own. The follower asks
//! every witness, also the one here, and those two talk to each other without
//! a connection. What another witness sends goes to both where it concerns
//! both.
//!
//! # Connections
//!
//! With each witness there can be two: the one dialled here and the one it
//! dialled. That is simpler than to agree on one, and does no harm, because
//! everything that is said may arrive twice. A message goes over the one dialled
//! here if there is one. This node dials as long as there is no connection.
//! After a failure it waits, longer each time, until the other side has said
//! something again.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::Arc;

use iroh::endpoint::Connection;
use tokio::sync::{mpsc, watch};
use tokio::task::{JoinSet, block_in_place};
use tokio::time::{Duration, Instant, MissedTickBehavior, interval, timeout};
use tur_names::block::Head;
use tur_names::codes::NamesError;
use tur_names::follower::{self, Follower, Outcome};
use tur_names::wire::{Message, encode};
use tur_names::witness::{self, Witness};
use tur_names::{Genesis, Name, NamesCode, OpId, OwnerKey, SignedOperation};
use tur_network::{ContentId, NodeId};

use super::contacts::{Contact, Contacts};
use super::link::{
    Budget, CloseCode, Dialler, GUESTS, LinkEvent, LinkHandle, LinkRef, LinkSettings, close_now,
    frame, link,
};
use super::store::{EvidenceFiles, Part, Store};
use super::{Ask, LookUp, Question, answers, check_witness};
use crate::address;
use crate::control;
use crate::control_names::{
    ContactList, Decision, LastHead, NamesStatus, SavedState, Submission, TrackedList, WitnessRole,
    WitnessState, silence,
};
use crate::control_server::Reply;
use crate::errors::{Failure, ShellCode};
use crate::gateway::Browsable;
use crate::log::{Field, Level, Logger, now_ms};
use crate::store::{Blobs, Hold};

/// How many decided operations are remembered.
const MAX_DECIDED: usize = 1024;

/// How many versions of sites are kept because a name shows them. Anybody can
/// let a name show an old version of a site that is here, so there is a limit.
const MAX_KEPT: usize = 64;

/// How long to wait after the first failure to connect, and at most.
const RETRY_FIRST: Duration = Duration::from_millis(500);
const RETRY_MOST: Duration = Duration::from_secs(30);

/// How long connections may take to close.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(1);

/// What the actor begins with.
pub(super) struct Parts {
    pub(super) genesis: Arc<Genesis>,
    pub(super) me: NodeId,
    pub(super) store: Store,
    pub(super) contacts: Contacts,
    pub(super) follower: Follower,
    pub(super) witness: Option<Witness>,
    pub(super) max_stale_ms: u64,
    pub(super) events: mpsc::Sender<LinkEvent>,
    pub(super) sites: watch::Receiver<Arc<Browsable>>,
    pub(super) blobs: Blobs,
    pub(super) logger: Logger,
}

/// What happens next in a step.
enum Happened {
    Tick,
    /// From another node.
    Received {
        from: NodeId,
        message: Message,
    },
    Submitted(SignedOperation),
    /// The follower here says something to the witness here.
    ToWitness(Message),
    /// And the other way round.
    ToFollower(Message),
}

/// A connection.
struct Link {
    number: u64,
    handle: LinkHandle,
    guest: bool,
    /// What this node may still send, if it is a guest of the other one.
    budget: Option<Budget>,
}

/// When to try again to connect.
struct Retry {
    failures: u32,
    at: Instant,
}

/// The operations whose end is known, oldest first.
#[derive(Default)]
struct Decided {
    outcomes: HashMap<OpId, Outcome>,
    order: VecDeque<OpId>,
}

impl Decided {
    fn insert(&mut self, operation: OpId, outcome: Outcome) {
        if self.outcomes.insert(operation, outcome).is_none() {
            self.order.push_back(operation);
        }
        while self.order.len() > MAX_DECIDED {
            if let Some(oldest) = self.order.pop_front() {
                self.outcomes.remove(&oldest);
            }
        }
    }

    fn get(&self, operation: &OpId) -> Option<&Outcome> {
        self.outcomes.get(operation)
    }

    fn remove(&mut self, operation: &OpId) {
        if self.outcomes.remove(operation).is_some() {
            self.order.retain(|known| known != operation);
        }
    }
}

pub(super) struct Actor {
    genesis: Arc<Genesis>,
    epoch: Duration,
    me: NodeId,
    store: Store,
    contacts: Contacts,
    follower: Follower,
    witness: Option<Witness>,
    /// The daemon was started as a witness, also if that has stopped since.
    was_witness: bool,
    /// The log says that the witness is silent.
    said_silent: bool,
    max_stale_ms: u64,
    events: mpsc::Sender<LinkEvent>,
    logger: Logger,

    /// The operations that were submitted here and are not decided.
    submitted: BTreeMap<OpId, SignedOperation>,
    /// They are not on the disk as they are here.
    submitted_unsaved: bool,
    /// The blocks of the follower are not on the disk as they are here.
    blocks_unsaved: bool,
    decided: Decided,
    halted: bool,
    /// The last statement of each witness.
    heads: BTreeMap<NodeId, Head>,
    evidence: u64,
    evidence_files: EvidenceFiles,
    /// Whose messages were refused in this epoch. Each is told once.
    rejected: BTreeSet<NodeId>,
    rejected_epoch: u64,

    /// The sites on this computer.
    sites: watch::Receiver<Arc<Browsable>>,
    blobs: Blobs,
    /// The versions that are kept because a name shows them, by their tree
    /// manifests.
    kept: BTreeMap<ContentId, Hold>,
    /// The height for which that was found out last.
    kept_at: Option<u64>,

    dialler: Option<Dialler>,
    /// By the other node, and whether it was dialled here.
    links: BTreeMap<(NodeId, bool), Link>,
    /// The connections and the attempts to connect.
    tasks: JoinSet<()>,
    dials: HashMap<NodeId, u64>,
    retries: HashMap<NodeId, Retry>,
    next: u64,
}

impl Actor {
    pub(super) fn new(parts: Parts) -> Actor {
        let epoch = Duration::from_millis(parts.genesis.body().epoch_ms);
        // Only for `status`.
        let evidence_files = parts.store.evidence().unwrap_or_default();
        Actor {
            epoch,
            genesis: parts.genesis,
            me: parts.me,
            store: parts.store,
            contacts: parts.contacts,
            follower: parts.follower,
            was_witness: parts.witness.is_some(),
            said_silent: false,
            witness: parts.witness,
            max_stale_ms: parts.max_stale_ms,
            events: parts.events,
            logger: parts.logger,
            submitted: BTreeMap::new(),
            submitted_unsaved: false,
            blocks_unsaved: false,
            decided: Decided::default(),
            halted: false,
            heads: BTreeMap::new(),
            evidence: 0,
            evidence_files,
            rejected: BTreeSet::new(),
            rejected_epoch: 0,
            sites: parts.sites,
            blobs: parts.blobs,
            kept: BTreeMap::new(),
            kept_at: None,
            dialler: None,
            links: BTreeMap::new(),
            tasks: JoinSet::new(),
            dials: HashMap::new(),
            retries: HashMap::new(),
            next: 1,
        }
    }

    /// Works until it is cancelled. `submitted` is what was not decided when
    /// the daemon stopped.
    pub(super) async fn run(
        mut self,
        submitted: Vec<SignedOperation>,
        mut reports: mpsc::Receiver<LinkEvent>,
        mut asked: mpsc::Receiver<Question>,
    ) {
        let fields = [
            ("witness", Field::Flag(self.was_witness)),
            (
                "height",
                Field::Number(self.follower.chain().final_height()),
            ),
        ];
        self.logger.write(Level::Info, "names_started", &fields);
        block_in_place(|| {
            // The first event tells the engines what time it is.
            self.step(Happened::Tick);
            self.note_silence();
            for operation in submitted {
                self.submit(operation);
            }
        });
        let often = (self.epoch / 4).clamp(Duration::from_millis(25), Duration::from_secs(1));
        let mut ticks = interval(often);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                _ = ticks.tick() => block_in_place(|| self.tick()),
                Some(report) = reports.recv() => self.report(report).await,
                Some(question) = asked.recv() => block_in_place(|| self.answer(question)),
            }
        }
    }

    // ----- The engines ---------------------------------------------------

    fn tick(&mut self) {
        while self.tasks.try_join_next().is_some() {}
        self.step(Happened::Tick);
        self.note_silence();
        if self.blocks_unsaved {
            let chain = self.follower.chain();
            let blocks = chain.open_blocks();
            let result = self.store.rewrite(Part::Follower, chain.finals(), &blocks);
            self.blocks_unsaved = result.is_err();
        }
        if self.submitted_unsaved {
            self.save_submitted();
        }
        self.dial();
    }

    /// Writes to the log when the witness is silent, and when it is not any
    /// more.
    fn note_silence(&mut self) {
        // One that stopped has said why, and does not vote now either.
        let votes = match &self.witness {
            Some(witness) if !witness.votes().halted => witness.votes(),
            _ => return,
        };
        if votes.silent == self.said_silent {
            return;
        }
        self.said_silent = votes.silent;
        if votes.silent {
            let fields = [
                ("reason", Field::Text("no record of its votes")),
                ("until_epoch", Field::Number(votes.epoch)),
                ("epoch", Field::Number(self.genesis.epoch_at(now_ms()))),
            ];
            self.logger
                .write(Level::Warning, "names_witness_silent", &fields);
        } else {
            self.logger.write(Level::Info, "names_witness_votes", &[]);
        }
    }

    /// Hands something to the engines and carries out what they answer,
    /// including what follows from that on this computer.
    fn step(&mut self, first: Happened) {
        let mut queue = VecDeque::from([first]);
        while let Some(happened) = queue.pop_front() {
            let now = now_ms();
            match happened {
                Happened::Tick => {
                    self.ask_witness(witness::Event::Tick, now, &mut queue);
                    self.ask_follower(follower::Event::Tick, now, &mut queue);
                }
                Happened::Received { from, message } => {
                    if concerns_followers(&message) && self.genesis.is_witness(&from) {
                        let message = message.clone();
                        let event = follower::Event::Received { from, message };
                        self.ask_follower(event, now, &mut queue);
                    }
                    let event = witness::Event::Received { from, message };
                    self.ask_witness(event, now, &mut queue);
                }
                Happened::Submitted(operation) => {
                    let event = follower::Event::Submit(operation);
                    self.ask_follower(event, now, &mut queue);
                }
                Happened::ToWitness(message) => {
                    let from = self.me;
                    let event = witness::Event::Received { from, message };
                    self.ask_witness(event, now, &mut queue);
                }
                Happened::ToFollower(message) => {
                    let from = self.me;
                    self.note_head(from, &message);
                    let event = follower::Event::Received { from, message };
                    self.ask_follower(event, now, &mut queue);
                }
            }
        }
        self.keep_pinned();
    }

    /// Holds every version of a site here that a name shows, so that the node
    /// does not delete it when there is a newer one. Does nothing if neither
    /// the names nor the sites have changed.
    ///
    /// What is held already stays before anything new. What is not wanted any
    /// more is deleted with the next garbage of the node.
    pub(super) fn keep_pinned(&mut self) {
        let height = self.follower.chain().final_height();
        // An error means that the daemon is ending.
        let changed = self.sites.has_changed().unwrap_or(false);
        if self.kept_at == Some(height) && !changed {
            return;
        }
        self.kept_at = Some(height);
        let sites = self.sites.borrow_and_update().clone();
        let wanted = answers::pinned(&self.follower, &sites, now_ms());
        self.kept.retain(|root, _| wanted.contains_key(root));
        for (root, version) in wanted {
            if self.kept.len() >= MAX_KEPT {
                break;
            }
            if self.kept.contains_key(&root) {
                continue;
            }
            match self.blobs.hold_version(&version) {
                Ok(Some(hold)) => {
                    self.kept.insert(root, hold);
                }
                // Not all of it is here. The gateway says so.
                Ok(None) => {}
                Err(error) => {
                    let fields = [("code", Field::Text(error.code.as_str()))];
                    self.logger
                        .write(Level::Warning, "names_version_not_kept", &fields);
                }
            }
        }
    }

    fn ask_witness(&mut self, event: witness::Event, now: u64, queue: &mut VecDeque<Happened>) {
        let Some(witness) = &mut self.witness else {
            return;
        };
        for action in witness.handle(event, now) {
            match action {
                witness::Action::Persist(stored) => {
                    if let Err(error) = self.store.keep(Part::Witness, &stored) {
                        // Nothing of the rest may happen: it relies on this.
                        self.witness = None;
                        let fields = [
                            ("file", Field::Text("witness")),
                            ("code", Field::Text(error.code.as_str())),
                        ];
                        self.logger
                            .write(Level::Error, "names_witness_stopped", &fields);
                        self.dismiss_guests();
                        return;
                    }
                }
                witness::Action::Send { to, message } if to == self.me => {
                    queue.push_back(Happened::ToFollower(message));
                }
                witness::Action::Send { to, message } => self.send(&[to], &message),
                witness::Action::Broadcast { message } => {
                    let others: Vec<NodeId> = self
                        .genesis
                        .witnesses()
                        .iter()
                        .copied()
                        .filter(|node| *node != self.me)
                        .collect();
                    self.send(&others, &message);
                }
                witness::Action::Notify(notice) => self.witness_says(notice),
            }
        }
    }

    fn witness_says(&mut self, notice: witness::Notice) {
        match notice {
            witness::Notice::Evidence(evidence) => {
                self.evidence = self.evidence.saturating_add(1);
                let fields = [
                    ("witness", Field::Node(evidence.witness)),
                    ("epoch", Field::Number(evidence.epoch)),
                    ("code", Field::Text(evidence.code().as_str())),
                ];
                self.logger.write(Level::Error, "names_evidence", &fields);
                let kept = self.store.keep_evidence(&evidence);
                match kept.and_then(|()| self.store.evidence()) {
                    Ok(files) => self.evidence_files = files,
                    Err(error) => self.not_saved("evidence", error.code.as_str()),
                }
            }
            witness::Notice::Halted(_) => self.halt(),
            witness::Notice::Rejected { from, error } => self.reject(from, &error),
            // The follower says the first in its own time. The others are told
            // to whoever sent the operation.
            witness::Notice::Final(_)
            | witness::Notice::Accepted(_)
            | witness::Notice::Refused { .. } => {}
        }
    }

    fn ask_follower(&mut self, event: follower::Event, now: u64, queue: &mut VecDeque<Happened>) {
        for action in self.follower.handle(event, now) {
            match action {
                follower::Action::Persist(stored) => self.keep_blocks(&stored),
                follower::Action::Send { to, message } if to == self.me => {
                    if self.witness.is_some() {
                        queue.push_back(Happened::ToWitness(message));
                    }
                }
                follower::Action::Send { to, message } => self.send(&[to], &message),
                follower::Action::Notify(notice) => match notice {
                    follower::Notice::Final(_) => {}
                    follower::Notice::Decided { operation, outcome } => {
                        self.submitted_unsaved |= self.submitted.remove(&operation).is_some();
                        self.decided.insert(operation, outcome);
                    }
                    follower::Notice::Rejected { from, error } => self.reject(from, &error),
                    follower::Notice::Halted(_) => self.halt(),
                },
            }
        }
    }

    /// Stores blocks of the follower. If that fails, all of them are written
    /// again with one of the next ticks. Until then nothing is appended, or
    /// there would be a gap.
    fn keep_blocks(&mut self, stored: &witness::Stored) {
        if self.blocks_unsaved {
            return;
        }
        if let Err(error) = self.store.keep(Part::Follower, stored) {
            self.blocks_unsaved = true;
            self.not_saved("follower", error.code.as_str());
        }
    }

    fn save_submitted(&mut self) {
        let operations: Vec<&SignedOperation> = self.submitted.values().collect();
        let result = self.store.save_submitted(&operations);
        if let Err(error) = &result
            && !self.submitted_unsaved
        {
            self.not_saved("submitted", error.code.as_str());
        }
        self.submitted_unsaved = result.is_err();
    }

    fn not_saved(&self, file: &str, code: &str) {
        let fields = [("file", Field::Text(file)), ("code", Field::Text(code))];
        self.logger.write(Level::Error, "names_not_saved", &fields);
    }

    fn halt(&mut self) {
        if !self.halted {
            self.halted = true;
            self.logger.write(Level::Error, "names_halted", &[]);
        }
    }

    /// Notes that something of another node was refused. A node that sends
    /// much of that does not fill the log.
    fn reject(&mut self, from: NodeId, error: &NamesError) {
        let epoch = self.genesis.epoch_at(now_ms());
        if epoch != self.rejected_epoch {
            self.rejected.clear();
            self.rejected_epoch = epoch;
        }
        if self.rejected.insert(from) {
            let fields = [
                ("peer", Field::Node(from)),
                ("code", Field::Text(error.code.as_str())),
            ];
            self.logger.write(Level::Warning, "names_rejected", &fields);
        }
    }

    // ----- Connections ---------------------------------------------------

    async fn report(&mut self, event: LinkEvent) {
        match event {
            LinkEvent::Opened(dialler) => {
                self.dialler = Some(dialler);
                self.retries.clear();
                self.dial();
            }
            LinkEvent::Closing(closed) => {
                self.close_links().await;
                drop(closed);
            }
            LinkEvent::Accepted {
                generation,
                connection,
            } => self.accepted(generation, connection),
            LinkEvent::Dialled {
                peer,
                attempt,
                connection,
            } => self.dialled(peer, attempt, connection),
            LinkEvent::Message {
                link,
                message,
                handled,
            } => {
                if self.is_current(link) {
                    if link.dialled {
                        // It is there and wants this node.
                        self.retries.remove(&link.peer);
                    }
                    block_in_place(|| {
                        self.note_head(link.peer, &message);
                        let from = link.peer;
                        let message = *message;
                        self.step(Happened::Received { from, message });
                    });
                }
                drop(handled);
            }
            LinkEvent::Ended { link, reason } => {
                if self.is_current(link) {
                    self.links.remove(&(link.peer, link.dialled));
                    let fields = [
                        ("peer", Field::Node(link.peer)),
                        ("dialled_here", Field::Flag(link.dialled)),
                        ("reason", Field::Text(&reason)),
                    ];
                    self.logger
                        .write(Level::Info, "names_disconnected", &fields);
                }
            }
        }
    }

    /// Closes everything and waits a moment for it.
    async fn close_links(&mut self) {
        self.dialler = None;
        self.dials.clear();
        for (_, link) in std::mem::take(&mut self.links) {
            link.handle.close(CloseCode::Stopping);
        }
        let tasks = &mut self.tasks;
        let finish = async { while tasks.join_next().await.is_some() {} };
        let _ = timeout(CLOSE_TIMEOUT, finish).await;
        // Also the attempts that did not end meanwhile.
        self.tasks.shutdown().await;
    }

    fn is_current(&self, link: LinkRef) -> bool {
        self.links
            .get(&(link.peer, link.dialled))
            .is_some_and(|current| current.number == link.number)
    }

    fn next_number(&mut self) -> u64 {
        let number = self.next;
        self.next += 1;
        number
    }

    /// Dials the witnesses there is no connection with, if it is time to.
    fn dial(&mut self) {
        let Some(dialler) = self.dialler.clone() else {
            return;
        };
        let now = Instant::now();
        let due: Vec<Contact> = self
            .contacts
            .iter()
            .filter(|contact| self.is_due(&contact.node, now))
            .cloned()
            .collect();
        for contact in due {
            let peer = contact.node;
            self.count_failure(peer, now);
            let Some(connect) = dialler.dial(&peer, &contact.hints) else {
                continue;
            };
            let attempt = self.next_number();
            self.dials.insert(peer, attempt);
            let events = self.events.clone();
            self.tasks.spawn(async move {
                let connection = connect.await;
                let event = LinkEvent::Dialled {
                    peer,
                    attempt,
                    connection,
                };
                let _ = events.send(event).await;
            });
        }
    }

    fn is_due(&self, node: &NodeId, now: Instant) -> bool {
        *node != self.me
            && self.genesis.is_witness(node)
            && !self.dials.contains_key(node)
            && !self.links.contains_key(&(*node, true))
            && !self.links.contains_key(&(*node, false))
            && self.retries.get(node).is_none_or(|retry| retry.at <= now)
    }

    /// Every attempt counts as failed until the other side says something. So
    /// a node that takes connections and closes them is not dialled more often
    /// than one that is not there.
    fn count_failure(&mut self, peer: NodeId, now: Instant) {
        let failures = self.retries.get(&peer).map_or(0, |retry| retry.failures);
        let wait = RETRY_FIRST.saturating_mul(1 << failures.min(10));
        // Not every node at the same moment after a witness was away.
        let apart = Duration::from_millis(u64::from(self.me.as_bytes()[0]));
        let retry = Retry {
            failures: failures.saturating_add(1),
            at: now + wait.min(RETRY_MOST) + apart,
        };
        self.retries.insert(peer, retry);
    }

    fn dialled(&mut self, peer: NodeId, attempt: u64, connection: Option<Connection>) {
        let awaited = self.dials.get(&peer) == Some(&attempt);
        if awaited {
            self.dials.remove(&peer);
        }
        match connection {
            Some(connection) if awaited => self.take(peer, connection, true),
            Some(connection) => close_now(&connection, CloseCode::NotWanted),
            None => {}
        }
    }

    fn accepted(&mut self, generation: u64, connection: Connection) {
        let open = self
            .dialler
            .as_ref()
            .is_some_and(|dialler| dialler.generation == generation);
        if !open || self.witness.is_none() {
            close_now(&connection, CloseCode::NotWanted);
            return;
        }
        let peer = address::node_of(&connection.remote_id());
        let replaces = self.links.contains_key(&(peer, false));
        if !replaces && !self.genesis.is_witness(&peer) && self.guests() >= GUESTS {
            close_now(&connection, CloseCode::Busy);
            return;
        }
        self.take(peer, connection, false);
    }

    fn guests(&self) -> usize {
        self.links.values().filter(|link| link.guest).count()
    }

    fn dismiss_guests(&mut self) {
        let guests: Vec<(NodeId, bool)> = self
            .links
            .iter()
            .filter(|(_, link)| link.guest)
            .map(|(key, _)| *key)
            .collect();
        for key in guests {
            if let Some(link) = self.links.remove(&key) {
                link.handle.close(CloseCode::NotWanted);
            }
        }
    }

    /// Makes a connection the one with its node in this direction.
    fn take(&mut self, peer: NodeId, connection: Connection, dialled: bool) {
        if let Some(old) = self.links.remove(&(peer, dialled)) {
            old.handle.close(CloseCode::Replaced);
        }
        let number = self.next_number();
        let guest = !self.genesis.is_witness(&peer);
        let link_ref = LinkRef {
            peer,
            dialled,
            number,
        };
        let settings = LinkSettings {
            ledger: self.genesis.ledger(),
            epoch: self.epoch,
            guest,
        };
        let (handle, task) = link(link_ref, settings, connection, self.events.clone());
        self.tasks.spawn(task);
        // The other side treats this node as a guest if it is no witness.
        let budget = (!self.genesis.is_witness(&self.me))
            .then(|| Budget::of_this_node(self.epoch, Instant::now()));
        self.links.insert(
            (peer, dialled),
            Link {
                number,
                handle,
                guest,
                budget,
            },
        );
        let fields = [
            ("peer", Field::Node(peer)),
            ("dialled_here", Field::Flag(dialled)),
            ("guest", Field::Flag(guest)),
        ];
        self.logger.write(Level::Info, "names_connected", &fields);
        if dialled {
            // The other side sees the stream only when something is sent on it.
            let chain = self.follower.chain();
            let question = Message::GetBlocks {
                after: chain.final_height(),
                tip: chain.tip().0,
            };
            self.send(&[peer], &question);
            // What was submitted while there was no connection is not sent
            // again for some epochs.
            let tracked = self.follower.tracked();
            let sent = |id: &OpId| tracked.get(id).is_some_and(|one| !one.is_held());
            let again: Vec<SignedOperation> = self
                .submitted
                .iter()
                .filter(|(id, _)| sent(id))
                .map(|(_, operation)| operation.clone())
                .collect();
            for operation in again {
                self.send(&[peer], &Message::Submit { operation });
            }
        }
    }

    /// Sends a message to these nodes, as far as there are connections. What
    /// cannot be sent is lost; both engines say everything again.
    fn send(&mut self, nodes: &[NodeId], message: &Message) {
        let mut encoded = None;
        for node in nodes {
            let key = if self.links.contains_key(&(*node, true)) {
                (*node, true)
            } else {
                (*node, false)
            };
            let Some(link) = self.links.get_mut(&key) else {
                continue;
            };
            if let Some(budget) = &mut link.budget
                && !budget.allows(message, Instant::now())
            {
                continue;
            }
            // Made once for all of them, and not at all if nobody is there.
            if encoded.is_none() {
                let body = encode(self.genesis.ledger(), message).ok();
                encoded = body.and_then(|body| frame(&body));
            }
            let Some(frame) = &encoded else {
                let fields = [("event", Field::Text("too long to be sent"))];
                self.logger.write(Level::Error, "names_not_sent", &fields);
                return;
            };
            link.handle.send(Arc::clone(frame));
        }
    }

    /// Keeps the newest statement of a witness about itself, for `status`.
    fn note_head(&mut self, from: NodeId, message: &Message) {
        let Message::Head { head } = message else {
            return;
        };
        let Ok((witness, head)) = head.open(&self.genesis) else {
            return;
        };
        let newer = self.heads.get(&witness).is_none_or(|old| old.at < head.at);
        if witness == from && newer {
            self.heads.insert(witness, head);
        }
    }

    // ----- Questions -----------------------------------------------------

    fn answer(&mut self, question: Question) {
        match question {
            Question::Control(ask, answer) => {
                let _ = answer.send(self.control(ask));
            }
            Question::LookUp(name, answer) => {
                let found = if self.halted {
                    // Which of two histories is right is not known.
                    LookUp::Stale { since: None }
                } else {
                    answers::look_up(&self.follower, &name, now_ms(), self.max_stale_ms)
                };
                let _ = answer.send(found);
            }
        }
    }

    fn control(&mut self, ask: Ask) -> Result<Reply, Failure> {
        let follower = &self.follower;
        match ask {
            Ask::Status => result(&self.status()),
            Ask::Resolve(asked) => result(&answers::resolve(follower, name(&asked.name)?)),
            Ask::Show(asked) => {
                let name = name(&asked.name)?;
                let sites = self.sites.borrow().clone();
                result(&answers::show(follower, &sites, name, now_ms()))
            }
            Ask::History(asked) => {
                let name = name(&asked.name)?;
                let history = answers::history(follower, name, asked.skip, asked.limit);
                result(&history)
            }
            Ask::Offers(asked) => {
                let key = asked.key.trim().parse::<OwnerKey>()?;
                result(&answers::offers(follower, &key, now_ms()))
            }
            Ask::State(asked) => {
                if self.halted {
                    return Err(halted().into());
                }
                let current = matches!(follower.standing(), follower::Standing::Current { .. });
                if !current && !asked.even_if_stale {
                    return Err(Failure::new(
                        ShellCode::NamesStale,
                        "nothing was exported; --even-if-stale does it all the same",
                    ));
                }
                result(&SavedState {
                    state: follower.snapshot().to_text()?,
                    freshness: answers::freshness(follower),
                })
            }
            Ask::Submit(asked) => {
                let operation =
                    serde_json::from_str::<SignedOperation>(&asked.operation).map_err(|error| {
                        Failure::new(
                            ShellCode::RequestInvalid,
                            format!("this is not an operation: {error}"),
                        )
                    })?;
                let submission = self.submit(operation);
                self.decision(submission)
            }
            Ask::Wait(asked) => {
                let operation = asked.operation.trim().parse::<OpId>()?;
                let submission = self
                    .submission(operation)
                    .ok_or_else(|| Failure::from(ShellCode::NamesOperationUnknown))?;
                self.decision(submission)
            }
            Ask::Tracked => {
                let operations = follower
                    .tracked()
                    .keys()
                    .filter_map(|id| answers::tracked(follower, *id, !self.submitted_unsaved))
                    .collect();
                result(&TrackedList {
                    operations,
                    freshness: answers::freshness(follower),
                })
            }
            Ask::Contacts => self.list_contacts(),
            Ask::ContactAdd(asked) => {
                let contact: Contact = asked.contact.parse()?;
                check_witness(&self.genesis, &contact)?;
                let node = contact.node;
                self.contacts.add(contact)?;
                // The new address may be the right one.
                self.dials.remove(&node);
                self.retries.remove(&node);
                self.dial();
                self.list_contacts()
            }
            Ask::ContactRemove(asked) => {
                let node = asked.node.trim().parse::<NodeId>()?;
                self.contacts.remove(&node)?;
                self.dials.remove(&node);
                if let Some(link) = self.links.remove(&(node, true)) {
                    link.handle.close(CloseCode::NotWanted);
                }
                self.list_contacts()
            }
        }
    }

    fn decision(&self, submission: Submission) -> Result<Reply, Failure> {
        result(&Decision {
            submission,
            freshness: answers::freshness(&self.follower),
        })
    }

    fn list_contacts(&self) -> Result<Reply, Failure> {
        result(&ContactList {
            contacts: self.contacts.iter().map(Contact::to_string).collect(),
        })
    }

    /// Takes an operation, and saves it before anybody is told that it was
    /// taken.
    fn submit(&mut self, operation: SignedOperation) -> Submission {
        let id = operation.id();
        if !self.follower.tracked().contains_key(&id) {
            self.decided.remove(&id);
            self.submitted.insert(id, operation.clone());
            // Before it is handed on: after a crash it is known here what
            // others may have already.
            self.save_submitted();
            self.step(Happened::Submitted(operation));
            if self.submitted_unsaved {
                self.save_submitted();
            }
        }
        self.submission(id).unwrap_or_else(|| {
            // Only an engine that is halted takes nothing.
            answers::decided(id, &Outcome::Refused(halted()))
        })
    }

    /// What is known about an operation.
    fn submission(&self, operation: OpId) -> Option<Submission> {
        if let Some(outcome) = self.decided.get(&operation) {
            return Some(answers::decided(operation, outcome));
        }
        answers::tracked(&self.follower, operation, !self.submitted_unsaved).or_else(|| {
            answers::recorded(&self.follower, &operation)
                .map(|height| answers::decided(operation, &Outcome::Final(height)))
        })
    }

    fn status(&self) -> NamesStatus {
        let genesis = &self.genesis;
        let now = now_ms();
        let state = |node: &NodeId| WitnessState {
            node: *node,
            fingerprint: node.fingerprint(),
            this: *node == self.me,
            contact: self.contacts.get(node).map(Contact::to_string),
            connected: self.links.contains_key(&(*node, true))
                || self.links.contains_key(&(*node, false)),
            last_head: self.heads.get(node).map(|head| LastHead {
                at: head.at,
                final_height: head.final_height,
                tip_height: head.tip_height,
            }),
        };
        let role = if self.was_witness {
            "witness"
        } else {
            "follower"
        };
        NamesStatus {
            ledger: genesis.ledger(),
            note: genesis.body().note.clone(),
            role: role.to_owned(),
            epoch_ms: genesis.body().epoch_ms,
            epoch: genesis.epoch_at(now),
            quorum: genesis.quorum() as u64,
            freshness: answers::freshness(&self.follower),
            halted: self.halted,
            saved: !self.blocks_unsaved && !self.submitted_unsaved,
            witnesses: genesis.witnesses().iter().map(state).collect(),
            tracked: self.follower.tracked().len() as u64,
            witness: self.was_witness.then(|| self.witness_role()),
        }
    }

    fn witness_role(&self) -> WitnessRole {
        let votes = self
            .witness
            .as_ref()
            .map(Witness::votes)
            .unwrap_or_default();
        let code = match &self.witness {
            None => Some(ShellCode::NamesWitnessStopped.as_str().to_owned()),
            Some(_) if votes.halted => Some(halted().code.as_str().to_owned()),
            Some(_) => None,
        };
        let silent = code.is_none() && votes.silent;
        let waits_for = if self.genesis.epoch_at(now_ms()) > votes.epoch {
            silence::STATEMENTS
        } else {
            silence::WINDOW
        };
        WitnessRole {
            running: code.is_none(),
            code,
            last_epoch: votes.epoch,
            silent_until: silent.then_some(votes.epoch),
            silent_for: silent.then(|| waits_for.to_owned()),
            waiting: self
                .witness
                .as_ref()
                .map_or(0, |witness| witness.waiting() as u64),
            guests: self.guests() as u64,
            evidence: self.evidence,
            evidence_files: self.evidence_files.count as u64,
            newest_evidence: self
                .evidence_files
                .newest
                .as_ref()
                .map(|path| path.display().to_string()),
        }
    }
}

/// Whether a follower can use a message. The rest is said among witnesses.
fn concerns_followers(message: &Message) -> bool {
    matches!(
        message,
        Message::Blocks { .. } | Message::Head { .. } | Message::SubmitResult { .. }
    )
}

fn halted() -> NamesError {
    NamesError::new(NamesCode::LedgerHalted, "nothing is taken any more")
}

fn name(text: &str) -> Result<Name, Failure> {
    Ok(Name::parse(text.trim())?)
}

fn result<T: serde::Serialize>(value: &T) -> Result<Reply, Failure> {
    Ok(Reply::Result(control::to_value(value)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(number: usize) -> OpId {
        format!("{number:064x}").parse().expect("an identifier")
    }

    #[test]
    fn only_so_many_decided_operations_are_remembered() {
        let mut decided = Decided::default();
        for number in 0..MAX_DECIDED + 10 {
            decided.insert(id(number), Outcome::Final(1));
        }
        assert_eq!(decided.outcomes.len(), MAX_DECIDED);
        assert_eq!(decided.order.len(), MAX_DECIDED);
        assert_eq!(decided.get(&id(9)), None);
        assert_eq!(decided.get(&id(10)), Some(&Outcome::Final(1)));
        decided.insert(id(10), Outcome::Final(2));
        assert_eq!(decided.order.len(), MAX_DECIDED);
        decided.remove(&id(10));
        assert_eq!(decided.get(&id(10)), None);
        assert_eq!(decided.order.len(), MAX_DECIDED - 1);
    }
}
