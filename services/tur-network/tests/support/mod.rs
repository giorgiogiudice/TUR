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

// Each test program that uses this module uses only part of it.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use tur_network::backoff::PathKind;
use tur_network::message::Message;
use tur_network::pairing::{PairSecret, Ticket};
use tur_network::record::{Ability, AddrHint};
use tur_network::trust::{Role, TrustEntry};
use tur_network::{Action, Command, Event, Node, NodeId, NodeSecret, NodeState, Notice, StateFile};

/// When every simulation begins, in Unix milliseconds.
pub const START_MS: u64 = 1_800_000_000_000;

/// The most events one step may lead to. More means that the nodes never
/// come to rest.
const MAX_EVENTS: usize = 100_000;

/// A node and what the simulated program around it holds.
struct Host {
    node: Node,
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
    /// The two ends of each open stream.
    streams: BTreeMap<u64, (NodeId, NodeId)>,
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
        self.start(number, state, disk, Vec::new(), Vec::new())
    }

    fn start(
        &mut self,
        number: u8,
        state: NodeState,
        disk: BTreeMap<StateFile, String>,
        delivered: Vec<Message>,
        notices: Vec<Notice>,
    ) -> NodeId {
        let secret = NodeSecret::from_seed([number; 32]);
        let node = Node::new(secret, &format!("node {number}"), state);
        let id = node.id();
        self.hosts.insert(
            id,
            Host {
                node,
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
        self.start(host.number, state, host.disk, host.delivered, host.notices);
        self.run();
    }

    fn host(&self, id: NodeId) -> &Host {
        self.hosts.get(&id).expect("a node")
    }

    /// The node itself, to look at.
    pub fn node(&self, id: NodeId) -> &Node {
        &self.host(id).node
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

    /// Creates an invitation that is open for ten minutes.
    pub fn invite(&mut self, id: NodeId, role: Role) -> Ticket {
        self.counter += 1;
        let mut secret = [0u8; 16];
        secret[..4].copy_from_slice(&self.counter.to_be_bytes());
        let command = Command::CreateInvitation {
            secret: PairSecret::from_bytes(secret),
            role,
            abilities: vec![Ability::Connect, Ability::Message],
            label: None,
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

    /// Sends a message.
    pub fn send(&mut self, from: NodeId, to: NodeId, body: &str) {
        self.counter += 1;
        let id = format!("{:032x}", self.counter);
        let body = body.to_owned();
        self.command(from, Command::SendMessage { id, to, body });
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
            self.now_ms += 1000;
            let ids: Vec<NodeId> = self.hosts.keys().copied().collect();
            for id in ids {
                let jitter = self.next_random();
                self.queue.push_back((id, Event::Tick { jitter }));
            }
            self.run();
        }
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
