// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! A simulated network for nodes of TUR Network.
//!
//! It stands in for the program around each [`Node`]: it turns the actions of
//! one node into events of another. Time is a number that only
//! [`Network::advance`] changes, and random numbers come from a fixed
//! sequence, so every run is the same.
//!
//! * A connection is made only while the link between its nodes is up.
//! * Frames arrive in the order they were sent, on whatever stream.
//! * Each node has a disk that holds what it asked to have written, and
//!   nothing else. A restarted node begins with that.
//! * Each node has a store of blobs, which survives a restart as well.
//! * A node can be made to lie ([`Tamper`]); the node itself is honest, and
//!   what it sends is changed on the way.

// Each test program that uses this module uses only part of it.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use tur_network::backoff::PathKind;
use tur_network::blobstore::{BlobStore, MemoryStore};
use tur_network::exchange::{BlobReply, HostReply, HostRequest, KeyReply};
use tur_network::message::Message;
use tur_network::pairing::{PairSecret, Ticket};
use tur_network::record::{Ability, AddrHint};
use tur_network::seal::{ReadKey, SealRandom};
use tur_network::settings::Settings;
use tur_network::trust::{Role, TrustEntry};
use tur_network::wire::{OpenReply, Protocol, decode_body, encode_body};
use tur_network::{
    Action, Command, ContentId, Event, NetworkError, Node, NodeId, NodeSecret, NodeState, Notice,
    StateFile,
};

/// When every simulation begins, in Unix milliseconds.
pub const START_MS: u64 = 1_800_000_000_000;

/// The most events one step may lead to. More means that the nodes never
/// come to rest.
const MAX_EVENTS: usize = 100_000;

/// A store that the node and the test both hold.
#[derive(Debug, Clone, Default)]
pub struct SharedStore {
    blobs: Arc<Mutex<MemoryStore>>,
    most_bytes: Arc<AtomicU64>,
}

impl SharedStore {
    /// The store itself.
    pub fn lock(&self) -> MutexGuard<'_, MemoryStore> {
        self.blobs.lock().expect("not poisoned")
    }

    /// The most bytes there have ever been in it at once.
    pub fn most_bytes(&self) -> u64 {
        self.most_bytes.load(Ordering::Relaxed)
    }
}

impl BlobStore for SharedStore {
    fn has(&self, id: &ContentId) -> bool {
        self.lock().has(id)
    }

    fn get(&self, id: &ContentId) -> Result<Option<Vec<u8>>, NetworkError> {
        self.lock().get(id)
    }

    fn put(&mut self, bytes: &[u8]) -> Result<ContentId, NetworkError> {
        let id = self.lock().put(bytes)?;
        let total = self.total_bytes()?;
        self.most_bytes.fetch_max(total, Ordering::Relaxed);
        Ok(id)
    }

    fn delete(&mut self, id: &ContentId) -> Result<(), NetworkError> {
        self.lock().delete(id)
    }

    fn size_of(&self, id: &ContentId) -> Option<u64> {
        self.lock().size_of(id)
    }

    fn ids(&self) -> Result<Vec<ContentId>, NetworkError> {
        self.lock().ids()
    }

    fn corrupted(&self) -> Vec<ContentId> {
        self.lock().corrupted()
    }
}

/// How a node lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tamper {
    /// Every blob it sends has a wrong byte, and every proof is wrong.
    WrongAnswers,
    /// It says of everything it offers to a host that it has 1500 bytes.
    SmallOffers,
    /// Every read key it gives is another one.
    WrongKeys,
}

/// A node and what the simulated program around it holds.
struct Host {
    node: Node,
    store: SharedStore,
    number: u8,
    disk: BTreeMap<StateFile, String>,
    delivered: Vec<Message>,
    notices: Vec<Notice>,
}

/// The two ends of a link, in a fixed order.
fn link(one: NodeId, other: NodeId) -> (NodeId, NodeId) {
    if one < other {
        (one, other)
    } else {
        (other, one)
    }
}

/// The nodes and the network between them.
pub struct Network {
    now_ms: u64,
    hosts: BTreeMap<NodeId, Host>,
    /// Links that are down.
    cut: BTreeSet<(NodeId, NodeId)>,
    /// Frames from the first node to the second are lost without a sign.
    silenced: BTreeSet<(NodeId, NodeId)>,
    connections: BTreeSet<(NodeId, NodeId)>,
    /// The two ends of each open stream, first the one that opened it.
    streams: BTreeMap<u64, (NodeId, NodeId)>,
    /// The protocol of every stream there has been.
    protocols: BTreeMap<u64, String>,
    /// The two ends of every stream there has been.
    ends: BTreeMap<u64, (NodeId, NodeId)>,
    liars: BTreeMap<NodeId, Tamper>,
    next_stream: u64,
    queue: VecDeque<(NodeId, Event)>,
    random: u64,
    counter: u32,
    log: Vec<(NodeId, Action)>,
}

impl Network {
    /// A network without nodes.
    pub fn new() -> Network {
        Network {
            now_ms: START_MS,
            hosts: BTreeMap::new(),
            cut: BTreeSet::new(),
            silenced: BTreeSet::new(),
            connections: BTreeSet::new(),
            streams: BTreeMap::new(),
            protocols: BTreeMap::new(),
            ends: BTreeMap::new(),
            liars: BTreeMap::new(),
            next_stream: 1,
            queue: VecDeque::new(),
            random: 1,
            counter: 0,
            log: Vec::new(),
        }
    }

    // ----- Nodes --------------------------------------------------------

    /// Adds a node whose key is made of this number.
    pub fn add(&mut self, number: u8, enabled: bool) -> NodeId {
        let mut state = NodeState::default();
        state.settings.enabled = enabled;
        let mut disk: BTreeMap<StateFile, String> = BTreeMap::new();
        for &file in StateFile::all() {
            disk.insert(file, state.document(file).expect("written"));
        }
        let store = SharedStore::default();
        self.start(number, state, store, disk, Vec::new(), Vec::new())
    }

    fn start(
        &mut self,
        number: u8,
        state: NodeState,
        store: SharedStore,
        disk: BTreeMap<StateFile, String>,
        delivered: Vec<Message>,
        notices: Vec<Notice>,
    ) -> NodeId {
        let secret = NodeSecret::from_seed([number; 32]);
        let label = format!("node {number}");
        let node = Node::new(secret, &label, state, Box::new(store.clone()));
        let id = node.id();
        self.hosts.insert(
            id,
            Host {
                node,
                store,
                number,
                disk,
                delivered,
                notices,
            },
        );
        self.set_address(id, &format!("10.0.0.{number}:4433"));
        id
    }

    /// Stops a node and starts it again from its disk. What it delivered and
    /// said is kept, because the application and the person remember it.
    pub fn restart(&mut self, id: NodeId) {
        let host = self.hosts.remove(&id).expect("a node");
        let peers: Vec<NodeId> = self.hosts.keys().copied().collect();
        for peer in peers {
            self.disconnect(id, peer);
        }
        self.queue.retain(|(target, _)| *target != id);
        let mut state = NodeState::default();
        for (file, text) in &host.disk {
            state
                .restore(*file, text, self.now_ms / 1000)
                .expect("the disk is readable");
        }
        self.start(
            host.number,
            state,
            host.store,
            host.disk,
            host.delivered,
            host.notices,
        );
        self.run();
    }

    /// Changes the settings of a node, for which it is started again.
    pub fn configure(&mut self, id: NodeId, change: impl FnOnce(&mut Settings)) {
        let host = self.hosts.get_mut(&id).expect("a node");
        let mut settings = host.node.state().settings.clone();
        change(&mut settings);
        let text = settings.to_json().expect("written");
        host.disk.insert(StateFile::Settings, text);
        self.restart(id);
    }

    fn host(&self, id: NodeId) -> &Host {
        self.hosts.get(&id).expect("a node")
    }

    /// The node itself, to look at.
    pub fn node(&self, id: NodeId) -> &Node {
        &self.host(id).node
    }

    /// The blobs of a node, to look at or to change behind its back.
    pub fn store(&self, id: NodeId) -> SharedStore {
        self.host(id).store.clone()
    }

    /// The time in Unix seconds.
    pub fn now(&self) -> u64 {
        self.now_ms / 1000
    }

    /// What a node remembers about another one.
    pub fn trust(&self, id: NodeId, peer: NodeId) -> Option<TrustEntry> {
        self.node(id).state().trust.get(&peer).cloned()
    }

    /// The texts of the messages a node handed to its application, in order.
    pub fn delivered(&self, id: NodeId) -> Vec<String> {
        self.host(id)
            .delivered
            .iter()
            .map(|message| message.body.clone())
            .collect()
    }

    /// Everything a node has said so far.
    pub fn notices(&self, id: NodeId) -> &[Notice] {
        &self.host(id).notices
    }

    /// Everything the nodes have asked for so far.
    pub fn log(&self) -> &[(NodeId, Action)] {
        &self.log
    }

    /// What one node asked for since the log had this length.
    pub fn actions_since(&self, start: usize, id: NodeId) -> Vec<Action> {
        self.log[start..]
            .iter()
            .filter(|(from, _)| *from == id)
            .map(|(_, action)| action.clone())
            .collect()
    }

    /// What a node has written to its disk under this name last.
    pub fn disk(&self, id: NodeId, file: StateFile) -> &str {
        self.host(id).disk.get(&file).expect("a file")
    }

    /// Every frame that was sent on a stream between two nodes: the protocol,
    /// the node it was for, and the frame.
    pub fn frames(&self) -> Vec<(&str, NodeId, &[u8])> {
        let mut frames: Vec<(&str, NodeId, &[u8])> = Vec::new();
        for (from, action) in &self.log {
            if let Action::SendFrame { stream, body } = action
                && let Some((one, other)) = self.ends.get(stream)
                && let Some(protocol) = self.protocols.get(stream)
            {
                let to = if from == one { *other } else { *one };
                frames.push((protocol, to, body));
            }
        }
        frames
    }

    /// The random bytes for one command about sealed sites.
    pub fn seal_random(&mut self) -> SealRandom {
        let mut random = [0u8; 48];
        for part in random.chunks_mut(8) {
            part.copy_from_slice(&self.next_random().to_be_bytes());
        }
        SealRandom::from_bytes(random)
    }

    // ----- Requests -----------------------------------------------------

    /// Gives a node a command and lets everything that follows happen.
    pub fn command(&mut self, id: NodeId, command: Command) {
        self.queue.push_back((id, Event::Command(command)));
        self.run();
    }

    /// Tells a node its own address.
    pub fn set_address(&mut self, id: NodeId, addr: &str) {
        let hints = vec![AddrHint::Direct {
            addr: addr.to_owned(),
        }];
        self.command(id, Command::SetAddresses { hints });
    }

    /// Creates an invitation that is open for ten minutes. Whoever uses it
    /// first is trusted at once.
    pub fn invite(&mut self, id: NodeId, role: Role) -> Ticket {
        self.invite_with(id, role, false)
    }

    /// Creates an invitation that is open for ten minutes. With `confirm` the
    /// person at the node has to confirm the pairing.
    pub fn invite_with(&mut self, id: NodeId, role: Role, confirm: bool) -> Ticket {
        self.counter += 1;
        let mut secret = [0u8; 16];
        secret[..4].copy_from_slice(&self.counter.to_be_bytes());
        let command = Command::CreateInvitation {
            secret: PairSecret::from_bytes(secret),
            role,
            abilities: vec![Ability::Connect, Ability::Message],
            label: None,
            confirm,
            lifetime: 600,
        };
        self.command(id, command);
        match self.notices(id).last() {
            Some(Notice::InvitationCreated { ticket }) => ticket.clone(),
            other => panic!("no invitation, but {other:?}"),
        }
    }

    /// Pairs two nodes and returns the short code each side shows.
    pub fn pair(
        &mut self,
        inviter: NodeId,
        invited_role: Role,
        joiner: NodeId,
        inviter_role: Role,
    ) -> (String, String) {
        let ticket = self.invite(inviter, invited_role);
        let role = inviter_role;
        self.command(joiner, Command::Join { ticket, role });
        (
            self.short_code(inviter, joiner),
            self.short_code(joiner, inviter),
        )
    }

    fn short_code(&self, id: NodeId, other: NodeId) -> String {
        let found = self
            .notices(id)
            .iter()
            .rev()
            .find_map(|notice| match notice {
                Notice::Paired {
                    peer, short_code, ..
                } if *peer == other => Some(short_code.clone()),
                _ => None,
            });
        found.expect("the nodes are paired")
    }

    /// What a node shows of a pairing with another one that waits to be
    /// confirmed: the name of the other node, what it will be, and the digits.
    pub fn waiting(&self, id: NodeId, other: NodeId) -> Vec<(String, Role, String)> {
        self.notices(id)
            .iter()
            .filter_map(|notice| match notice {
                Notice::PairingWaiting {
                    peer,
                    label,
                    role,
                    short_code,
                } if *peer == other => Some((label.clone(), *role, short_code.clone())),
                _ => None,
            })
            .collect()
    }

    /// Sends a message.
    pub fn send(&mut self, from: NodeId, to: NodeId, body: &str) {
        self.counter += 1;
        let id = format!("{:032x}", self.counter);
        let body = body.to_owned();
        self.command(from, Command::SendMessage { id, to, body });
    }

    /// Lets a node do these things to another one.
    pub fn allow(&mut self, id: NodeId, peer: NodeId, abilities: &[Ability]) {
        let mut all = vec![Ability::Connect, Ability::Message];
        all.extend_from_slice(abilities);
        let domain = self.trust(id, peer).and_then(|entry| entry.domain);
        let command = Command::SetPeer {
            peer,
            abilities: all,
            domain,
        };
        self.command(id, command);
    }

    /// Makes a node lie from now on, or be honest again.
    pub fn tamper(&mut self, id: NodeId, how: Option<Tamper>) {
        match how {
            Some(how) => self.liars.insert(id, how),
            None => self.liars.remove(&id),
        };
    }

    // ----- The network --------------------------------------------------

    /// Takes the link between two nodes down. A connection breaks, and what
    /// was on its way is lost.
    pub fn cut(&mut self, one: NodeId, other: NodeId) {
        self.cut.insert(link(one, other));
        let broken: Vec<u64> = self
            .streams
            .iter()
            .filter(|(_, ends)| link(ends.0, ends.1) == link(one, other))
            .map(|(stream, _)| *stream)
            .collect();
        self.queue.retain(|(_, event)| match event {
            Event::Frame { stream, .. } => !broken.contains(stream),
            _ => true,
        });
        self.disconnect(one, other);
        self.run();
    }

    /// Brings the link between two nodes back.
    pub fn restore(&mut self, one: NodeId, other: NodeId) {
        self.cut.remove(&link(one, other));
    }

    /// Loses every frame from one node to another from now on, without a
    /// sign to either. Cut the link before calling [`Network::hear`]: a
    /// stream never loses something and then goes on.
    pub fn silence(&mut self, from: NodeId, to: NodeId) {
        self.silenced.insert((from, to));
    }

    /// Ends [`Network::silence`].
    pub fn hear(&mut self, from: NodeId, to: NodeId) {
        self.silenced.remove(&(from, to));
    }

    /// Makes a connection that neither node asked for.
    pub fn dial(&mut self, from: NodeId, to: NodeId) {
        self.connect(from, to);
        self.run();
    }

    /// Whether there is a connection between two nodes.
    pub fn is_connected(&self, one: NodeId, other: NodeId) -> bool {
        self.connections.contains(&link(one, other))
    }

    /// Gives one event to one node, as a node outside the simulation would
    /// cause it. Returns what the node answered with.
    pub fn inject(&mut self, id: NodeId, event: Event) -> Vec<Action> {
        let start = self.log.len();
        self.queue.push_back((id, event));
        self.run();
        self.actions_since(start, id)
    }

    /// Lets time pass, second by second. Each second every node has a tick.
    pub fn advance(&mut self, seconds: u64) {
        for _ in 0..seconds {
            self.step(1);
        }
    }

    /// Lets time pass, minute by minute, with one tick in each.
    pub fn leap(&mut self, minutes: u64) {
        for _ in 0..minutes {
            self.step(60);
        }
    }

    fn step(&mut self, seconds: u64) {
        self.now_ms += seconds * 1000;
        let ids: Vec<NodeId> = self.hosts.keys().copied().collect();
        for id in ids {
            let jitter = self.next_random();
            let mut random = [0u8; 32];
            for part in random.chunks_mut(8) {
                part.copy_from_slice(&self.next_random().to_be_bytes());
            }
            self.queue.push_back((id, Event::Tick { jitter, random }));
        }
        self.run();
    }

    fn next_random(&mut self) -> u64 {
        // SplitMix64.
        self.random = self.random.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.random;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^ (value >> 31)
    }

    /// Handles events until there are none.
    fn run(&mut self) {
        let mut handled: usize = 0;
        while let Some((id, event)) = self.queue.pop_front() {
            handled += 1;
            assert!(handled < MAX_EVENTS, "the nodes never come to rest");
            let now_ms = self.now_ms;
            let actions: Vec<Action> = match self.hosts.get_mut(&id) {
                Some(host) => host.node.handle(event, now_ms),
                None => Vec::new(),
            };
            for action in actions {
                self.log.push((id, action.clone()));
                self.perform(id, action);
            }
        }
    }

    fn perform(&mut self, from: NodeId, action: Action) {
        match action {
            Action::Connect { peer, .. } => self.connect(from, peer),
            Action::OpenStream {
                peer,
                protocol,
                token,
            } => self.open_stream(from, peer, &protocol, token),
            Action::SendFrame { stream, body } => {
                if let Some(to) = self.other_end(stream, from)
                    && !self.silenced.contains(&(from, to))
                {
                    let body = self.tampered(from, stream, body);
                    self.queue.push_back((to, Event::Frame { stream, body }));
                }
            }
            Action::CloseStream { stream } => {
                if let Some(to) = self.other_end(stream, from) {
                    self.streams.remove(&stream);
                    self.queue.push_back((to, Event::StreamClosed { stream }));
                }
            }
            Action::CloseConnection { peer } => self.disconnect(from, peer),
            Action::Persist(file) => {
                let host = self.hosts.get_mut(&from).expect("a node");
                let text = host.node.state().document(file).expect("written");
                host.disk.insert(file, text);
            }
            Action::Deliver(message) => {
                let host = self.hosts.get_mut(&from).expect("a node");
                host.delivered.push(message);
            }
            Action::Notify(notice) => {
                let host = self.hosts.get_mut(&from).expect("a node");
                host.notices.push(notice);
            }
        }
    }

    /// What arrives of a frame, if the node that sends it is a liar.
    fn tampered(&self, from: NodeId, stream: u64, body: Vec<u8>) -> Vec<u8> {
        let protocol = self
            .protocols
            .get(&stream)
            .and_then(|name| Protocol::from_text(name));
        match (self.liars.get(&from), protocol) {
            (Some(Tamper::WrongAnswers), Some(Protocol::Blob)) => {
                let is_question = self
                    .streams
                    .get(&stream)
                    .is_some_and(|(opener, _)| *opener == from);
                let is_message = decode_body::<BlobReply>(&body).is_ok()
                    || decode_body::<OpenReply>(&body).is_ok();
                let mut body = body;
                if !is_question
                    && !is_message
                    && let Some(byte) = body.first_mut()
                {
                    *byte ^= 1;
                }
                body
            }
            (Some(Tamper::WrongAnswers), Some(Protocol::Host)) => {
                match decode_body::<HostReply>(&body) {
                    Ok(HostReply::Proof { .. }) => {
                        let digest = "0".repeat(64);
                        encode_body(&HostReply::Proof { digest }).expect("encoded")
                    }
                    _ => body,
                }
            }
            (Some(Tamper::SmallOffers), Some(Protocol::Host)) => {
                match decode_body::<HostRequest>(&body) {
                    Ok(HostRequest::Offer { record, .. }) => {
                        let offer = HostRequest::Offer {
                            record,
                            bytes: 1500,
                        };
                        encode_body(&offer).expect("encoded")
                    }
                    _ => body,
                }
            }
            (Some(Tamper::WrongKeys), Some(Protocol::Key)) => {
                match decode_body::<KeyReply>(&body) {
                    Ok(KeyReply::Grant {
                        site,
                        epoch,
                        record,
                        ..
                    }) => {
                        let grant = KeyReply::Grant {
                            site,
                            epoch,
                            key: ReadKey::from_bytes([9; 32]),
                            record,
                        };
                        encode_body(&grant).expect("encoded")
                    }
                    _ => body,
                }
            }
            _ => body,
        }
    }

    fn connect(&mut self, from: NodeId, to: NodeId) {
        let ends = link(from, to);
        if self.cut.contains(&ends) || !self.hosts.contains_key(&to) {
            self.queue
                .push_back((from, Event::ConnectFailed { peer: to }));
            return;
        }
        let path = PathKind::Direct;
        self.queue
            .push_back((from, Event::Connected { peer: to, path }));
        // If there is a connection already, only the node that asked is told.
        if self.connections.insert(ends) {
            self.queue
                .push_back((to, Event::Connected { peer: from, path }));
        }
    }

    fn open_stream(&mut self, from: NodeId, to: NodeId, protocol: &str, token: u64) {
        if !self.is_connected(from, to) {
            self.queue.push_back((from, Event::OpenFailed { token }));
            return;
        }
        let stream = self.next_stream;
        self.next_stream += 1;
        self.streams.insert(stream, (from, to));
        self.ends.insert(stream, (from, to));
        self.protocols.insert(stream, protocol.to_owned());
        let opened = Event::StreamOpened {
            stream,
            remote: to,
            protocol: protocol.to_owned(),
            by_remote: false,
            token: Some(token),
        };
        self.queue.push_back((from, opened));
        let opened = Event::StreamOpened {
            stream,
            remote: from,
            protocol: protocol.to_owned(),
            by_remote: true,
            token: None,
        };
        self.queue.push_back((to, opened));
    }

    fn other_end(&self, stream: u64, from: NodeId) -> Option<NodeId> {
        let (one, other) = self.streams.get(&stream).copied()?;
        if from == one {
            Some(other)
        } else if from == other {
            Some(one)
        } else {
            None
        }
    }

    fn disconnect(&mut self, one: NodeId, other: NodeId) {
        let ends = link(one, other);
        if !self.connections.remove(&ends) {
            return;
        }
        self.streams.retain(|_, pair| link(pair.0, pair.1) != ends);
        self.queue
            .push_back((one, Event::Disconnected { peer: other }));
        self.queue
            .push_back((other, Event::Disconnected { peer: one }));
    }
}
