// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! A simulated network of witnesses and followers.
//!
//! It stands in for the program around each [`Witness`] and [`Follower`]: it
//! carries out their actions and turns messages into events. Time is a number
//! that only the simulation changes, and chance comes from a seed, so every
//! run with the same seed is the same.
//!
//! * A message arrives after a delay between two bounds, so messages overtake
//!   each other. It can be lost.
//! * The nodes can be split into groups that do not hear each other.
//! * Each node has a disk that holds what it asked to have written. A node can
//!   crash, also in the middle of a list of actions, and begins again with its
//!   disk.
//! * A witness can crash at the moment it votes, with its disk or without
//!   ([`Network::crash_at_vote`]).
//! * What a witness says in its own name is remembered, and two votes in one
//!   epoch are noticed ([`Network::double_votes`]).
//! * A witness can be dishonest ([`Behaviour`]). The engine itself is honest;
//!   the simulation knows its key and changes, adds or drops what it sends.

// Each test program that uses this module uses only part of it.
#![allow(dead_code)]

pub mod traders;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use tur_names::block::{
    Block, CertifiedBlock, GenesisBody, Head, SignedBlock, SignedHead, SignedVote,
};
use tur_names::chain::Chain;
use tur_names::codes::NamesCode;
use tur_names::follower::{self, Outcome};
use tur_names::op::{Operation, VerifiedOperation, commitment};
use tur_names::record::NameRecord;
use tur_names::wire::Message;
use tur_names::witness::{self, Evidence, Saved, Store};
use tur_names::{
    Action, BlockId, Commitment, Follower, Genesis, Name, NameId, OpId, OwnerSecret, OwnerSpec,
    Salt, SignedOperation, State, Target, Witness,
};
use tur_network::{NodeId, NodeSecret, SiteId, SiteSecret};

/// When every simulation begins, in Unix milliseconds. The beginning of an
/// epoch.
pub const START_MS: u64 = 1_800_000_000_000;

/// The length of an epoch, in milliseconds.
pub const EPOCH_MS: u64 = 1000;

/// One day in milliseconds.
pub const DAY_MS: u64 = 86_400_000;

/// How many epochs before its registration a name has to be announced.
pub const COMMIT_EPOCHS: u64 = 3;

/// How often every node is told the time.
const TICK_MS: u64 = 250;

/// How a dishonest witness behaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Behaviour {
    /// When it leads, it makes two blocks and gives each to one half.
    TwoBlocks,
    /// It votes for everything it sees, whatever the epoch or the chain, and
    /// for a block that does not exist.
    VotesForAll,
    /// Nobody but the first other witness gets its blocks, and nobody its votes.
    Withholds,
    /// It tells followers that there is nothing.
    ServesNothing,
    /// It gives followers a block that only it signed, and claims to have many.
    ServesForgery,
    /// It makes two blocks when it leads, and votes for everything.
    Equivocates,
    /// It hears everything and says nothing.
    Silent,
    /// The next time it leads, it puts its favourites ([`Network::favour`])
    /// into its block and nothing else.
    FrontRuns,
}

enum Engine {
    Witness(Box<Witness>),
    Follower(Box<Follower>),
}

struct Host {
    number: u8,
    /// None while it is down.
    engine: Option<Engine>,
    disk: Saved,
    /// What the next start of a witness is told about its disk.
    store: Store,
    /// It crashes after so many more actions of a list.
    doom: Option<usize>,
    trap: Option<Trap>,
    is_witness: bool,
}

struct Letter {
    from: NodeId,
    to: NodeId,
    message: Message,
}

/// How messages travel.
#[derive(Debug, Clone, Copy)]
pub struct Links {
    /// The shortest delay, in milliseconds.
    pub least_ms: u64,
    /// The longest delay, in milliseconds.
    pub most_ms: u64,
    /// How many of 1000 messages are lost.
    pub loss: u64,
}

/// What is left of the disk of a witness after a crash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Disk {
    /// Everything that was stored.
    Kept,
    /// Nothing, and whoever starts the witness again says so.
    Lost,
    /// Nothing, and whoever starts the witness again does not notice.
    LostUnnoticed,
}

/// A crash that waits for a witness to vote.
#[derive(Debug, Clone, Copy)]
struct Trap {
    /// How many actions that are not for the disk are carried out before.
    messages: usize,
    disk: Disk,
}

/// Quick and reliable.
pub const CALM: Links = Links {
    least_ms: 5,
    most_ms: 50,
    loss: 0,
};

/// The nodes and the network between them.
pub struct Network {
    pub genesis: Arc<Genesis>,
    pub links: Links,
    now_ms: u64,
    hosts: BTreeMap<NodeId, Host>,
    behaviours: BTreeMap<NodeId, Behaviour>,
    /// The group of each node. Two groups do not hear each other.
    groups: BTreeMap<NodeId, u8>,
    letters: BTreeMap<(u64, u64), Letter>,
    sent: u64,
    chance: u64,
    /// Which witness found out what about another one.
    evidence: Vec<(NodeId, Evidence)>,
    /// For which block a witness stood in an epoch, by what left it.
    votes: BTreeMap<(NodeId, u64), BlockId>,
    double_votes: Vec<(NodeId, u64)>,
    falls: usize,
    /// Who sent anything to anybody.
    speakers: BTreeSet<NodeId>,
    /// The names, their owners and their epochs after a final block, as the
    /// first honest node had them.
    owners: BTreeMap<u64, Vec<(NameId, OwnerSpec, u64)>>,
    outcomes: BTreeMap<(NodeId, OpId), Outcome>,
    rejections: BTreeMap<NodeId, Vec<NamesCode>>,
    halted: BTreeSet<NodeId>,
    favourites: BTreeMap<NodeId, SignedOperation>,
}

/// The key of a node.
pub fn node_secret(number: u8) -> NodeSecret {
    NodeSecret::from_seed([number; 32])
}

/// The node with this number.
pub fn node(number: u8) -> NodeId {
    node_secret(number).node_id()
}

/// An owner key.
pub fn owner(number: u8) -> OwnerSecret {
    OwnerSecret::from_seed([number; 32])
}

/// The owner that has this one key.
pub fn single(number: u8) -> OwnerSpec {
    OwnerSpec::single(owner(number).key())
}

/// A site.
pub fn site(number: u8) -> SiteId {
    SiteSecret::from_seed([number; 32]).site_id()
}

/// The newest version of a site.
pub fn shows(number: u8) -> Target {
    Target::newest(site(number))
}

/// The random part of every announcement in the tests.
const SALT: Salt = Salt::from_bytes([77; 32]);

/// The announcement of something that nobody ever registers. It is valid in
/// every state that does not have it.
pub fn noted(number: u8) -> Action {
    Action::RegisterCommit {
        commitment: Commitment::from_bytes([number; 32]),
    }
}

/// The announcement of a name.
pub fn announcement(genesis: &Genesis, subject: &str, owner: &OwnerSpec) -> Action {
    Action::RegisterCommit {
        commitment: commitment(&genesis.ledger(), &name(subject), owner, &SALT),
    }
}

/// The registration that goes with [`announcement`].
pub fn registration(owner: OwnerSpec, target: Option<Target>) -> Action {
    Action::Register {
        owner,
        target,
        salt: SALT,
    }
}

/// Whether a state has an operation: on a name, or an announcement that waits
/// for its registration.
pub fn recorded(state: &State, subject: &str, operation: &OpId) -> bool {
    let announced = state.committed().any(|one| one.operation == *operation);
    announced
        || Name::parse(subject).is_ok_and(|subject| state.applied_at(&subject, operation).is_some())
}

/// A name.
pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a name")
}

/// The genesis document of a ledger with the witnesses 1 to `count`.
pub fn genesis(count: u8) -> Arc<Genesis> {
    // Short, so that a recovery fits into a simulation.
    genesis_with_delay(count, 10)
}

/// As [`genesis`], with this many epochs as the shortest delay of a recovery.
pub fn genesis_with_delay(count: u8, epochs: u64) -> Arc<Genesis> {
    let body = GenesisBody {
        note: "simulation".to_owned(),
        witnesses: (1..=count).map(node).collect(),
        epoch_ms: EPOCH_MS,
        open_suffixes: vec!["ai".to_owned(), "tur".to_owned(), "tur.alt".to_owned()],
        max_ops: 16,
        max_registrations_per_key_per_day: 5,
        min_recovery_delay_ms: epochs * EPOCH_MS,
        min_commit_age_ms: COMMIT_EPOCHS * EPOCH_MS,
        max_commit_age_ms: DAY_MS,
        name_lifetime_ms: 365 * DAY_MS,
        grace_ms: 30 * DAY_MS,
    };
    Arc::new(Genesis::create(body).expect("a genesis document"))
}

/// Signs an operation for the record a name has in some state at a time. An announcement
/// states no name, and an answer to an offer no version.
pub fn sign(
    state: &State,
    at: u64,
    subject: &str,
    action: Action,
    valid_until: u64,
    signers: &[&OwnerSecret],
) -> SignedOperation {
    let subject = match &action {
        Action::RegisterCommit { .. } => None,
        _ => Some(name(subject)),
    };
    // A registration is for a name that nobody has, and says so.
    let existing = !matches!(action, Action::Register { .. });
    let (epoch, version) = subject
        .as_ref()
        .filter(|_| existing)
        .and_then(|subject| state.next_position(subject, at))
        .unwrap_or((0, 0));
    let version = if action.states_no_version() {
        0
    } else {
        version
    };
    let operation = Operation {
        ledger: state.ledger(),
        name: subject,
        epoch,
        version,
        valid_until,
        action,
    };
    SignedOperation::sign(&operation, signers).expect("signed")
}

/// Signs an operation without any network, and verifies it.
pub fn signed(
    state: &State,
    subject: &str,
    action: Action,
    signers: &[&OwnerSecret],
) -> VerifiedOperation {
    sign(state, START_MS, subject, action, u64::MAX, signers)
        .verify()
        .expect("good signatures")
}

impl Network {
    /// Witnesses with the numbers 1 to `witnesses`, in a calm network.
    pub fn new(witnesses: u8, seed: u64) -> Network {
        Network::on(genesis(witnesses), seed)
    }

    /// The witnesses of a genesis document of [`genesis_with_delay`].
    pub fn on(genesis: Arc<Genesis>, seed: u64) -> Network {
        let witnesses = genesis.witnesses().len() as u8;
        let mut network = Network {
            genesis,
            links: CALM,
            now_ms: START_MS,
            hosts: BTreeMap::new(),
            behaviours: BTreeMap::new(),
            groups: BTreeMap::new(),
            letters: BTreeMap::new(),
            sent: 0,
            // Any number but zero.
            chance: (seed + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1,
            evidence: Vec::new(),
            votes: BTreeMap::new(),
            double_votes: Vec::new(),
            falls: 0,
            speakers: BTreeSet::new(),
            owners: BTreeMap::new(),
            outcomes: BTreeMap::new(),
            rejections: BTreeMap::new(),
            halted: BTreeSet::new(),
            favourites: BTreeMap::new(),
        };
        for number in 1..=witnesses {
            network.add_host(number, true);
        }
        network
    }

    /// Adds a follower that asks all witnesses.
    pub fn add_follower(&mut self, number: u8) -> NodeId {
        self.add_host(number, false)
    }

    fn add_host(&mut self, number: u8, is_witness: bool) -> NodeId {
        let id = node(number);
        self.hosts.insert(
            id,
            Host {
                number,
                engine: None,
                disk: Saved::default(),
                // As if it had run for a while and nothing had happened.
                store: Store::Restored,
                doom: None,
                trap: None,
                is_witness,
            },
        );
        self.restart(id);
        id
    }

    /// Makes a witness dishonest.
    pub fn corrupt(&mut self, id: NodeId, behaviour: Behaviour) {
        self.behaviours.insert(id, behaviour);
    }

    /// Makes a witness dishonest: its next block has this operation and nothing
    /// else.
    pub fn favour(&mut self, id: NodeId, operation: SignedOperation) {
        self.corrupt(id, Behaviour::FrontRuns);
        self.favourites.insert(id, operation);
    }

    // ----- Time and chance ----------------------------------------------

    /// The time.
    pub fn now(&self) -> u64 {
        self.now_ms
    }

    /// A number below a limit, by chance.
    pub fn random(&mut self, below: u64) -> u64 {
        // xorshift64. Not good, but the same every time.
        self.chance ^= self.chance << 13;
        self.chance ^= self.chance >> 7;
        self.chance ^= self.chance << 17;
        (self.chance >> 11) % below
    }

    /// Lets some time pass.
    pub fn advance(&mut self, ms: u64) {
        let end = self.now_ms + ms;
        loop {
            let tick = (self.now_ms / TICK_MS + 1) * TICK_MS;
            let next_letter = self.letters.keys().next().map(|(at, _)| *at);
            match next_letter {
                Some(at) if at <= end && at < tick => {
                    self.now_ms = at.max(self.now_ms);
                    self.deliver();
                }
                _ if tick <= end => {
                    self.now_ms = tick;
                    self.tick();
                }
                _ => break,
            }
        }
        self.now_ms = end;
    }

    /// Lets some epochs pass.
    pub fn epochs(&mut self, count: u64) {
        self.advance(count * EPOCH_MS);
    }

    /// Lets time pass until something is so. Returns after how many epochs, or
    /// `None` if it is still not so after `most` epochs.
    pub fn until(&mut self, most: u64, done: impl Fn(&Network) -> bool) -> Option<u64> {
        for count in 0..=most {
            if done(self) {
                return Some(count);
            }
            self.epochs(1);
        }
        None
    }

    fn tick(&mut self) {
        let ids: Vec<NodeId> = self.hosts.keys().copied().collect();
        for id in ids {
            self.witness_event(id, witness::Event::Tick);
            self.follower_event(id, follower::Event::Tick);
        }
    }

    fn deliver(&mut self) {
        let Some((_, letter)) = self.letters.pop_first() else {
            return;
        };
        let Letter { from, to, message } = letter;
        if self.group(from) != self.group(to) {
            return;
        }
        if self.is_up(to) {
            self.temptation(from, to, &message);
        }
        self.witness_event(
            to,
            witness::Event::Received {
                from,
                message: message.clone(),
            },
        );
        self.follower_event(to, follower::Event::Received { from, message });
    }

    // ----- Crashes and partitions ---------------------------------------

    /// Stops a node. It loses everything but its disk.
    pub fn crash(&mut self, id: NodeId) {
        let host = self.hosts.get_mut(&id).expect("a node");
        host.engine = None;
        host.doom = None;
        host.trap = None;
    }

    /// Stops a witness the next time it votes or proposes, after it has stored
    /// everything and carried out so many of the other actions. It begins again
    /// at once, with what is left of its disk.
    pub fn crash_at_vote(&mut self, id: NodeId, messages: usize, disk: Disk) {
        let host = self.hosts.get_mut(&id).expect("a node");
        if host.engine.is_some() {
            host.trap = Some(Trap { messages, disk });
        }
    }

    /// Stops a witness and deletes its disk. It begins again at once and is
    /// told so.
    pub fn delete_disk(&mut self, id: NodeId) {
        self.fall(id, Disk::Lost);
    }

    fn fall(&mut self, id: NodeId, disk: Disk) {
        self.crash(id);
        self.falls += 1;
        let host = self.hosts.get_mut(&id).expect("a node");
        if disk != Disk::Kept {
            host.disk = Saved::default();
        }
        host.store = match disk {
            Disk::Lost => Store::New,
            Disk::Kept | Disk::LostUnnoticed => Store::Restored,
        };
        self.restart(id);
    }

    /// How often a witness fell into [`Network::crash_at_vote`] or lost its
    /// disk.
    pub fn falls(&self) -> usize {
        self.falls
    }

    /// Ends everything that is bad about the network and the honest nodes:
    /// everybody runs, hears everybody, and does not crash.
    pub fn heal(&mut self) {
        self.reunite();
        self.links = CALM;
        for id in self.nodes() {
            self.restart(id);
            let host = self.hosts.get_mut(&id).expect("a node");
            host.doom = None;
            host.trap = None;
        }
    }

    /// Stops a node in the middle of what it does next: after so many actions.
    pub fn crash_soon(&mut self, id: NodeId, actions: usize) {
        let host = self.hosts.get_mut(&id).expect("a node");
        if host.engine.is_some() {
            host.doom = Some(actions);
        }
    }

    /// Starts a node that is down, with what is on its disk.
    pub fn restart(&mut self, id: NodeId) {
        let genesis = Arc::clone(&self.genesis);
        let host = self.hosts.get_mut(&id).expect("a node");
        if host.engine.is_some() {
            return;
        }
        host.engine = Some(if host.is_witness {
            let secret = node_secret(host.number);
            // It stores something with its first event. Without one, it is
            // still new.
            if host.disk != Saved::default() {
                host.store = Store::Restored;
            }
            let witness =
                Witness::new(secret, genesis, &host.disk, host.store).expect("a witness");
            Engine::Witness(Box::new(witness))
        } else {
            let sources = genesis.witnesses().to_vec();
            let follower = Follower::new(genesis, sources, &host.disk).expect("a follower");
            Engine::Follower(Box::new(follower))
        });
    }

    /// Whether a node is running.
    pub fn is_up(&self, id: NodeId) -> bool {
        self.hosts
            .get(&id)
            .is_some_and(|host| host.engine.is_some())
    }

    /// Puts a node into a group. All begin in group 0.
    pub fn separate(&mut self, id: NodeId, group: u8) {
        self.groups.insert(id, group);
    }

    /// Lets everybody hear everybody again.
    pub fn reunite(&mut self) {
        self.groups.clear();
    }

    fn group(&self, id: NodeId) -> u8 {
        self.groups.get(&id).copied().unwrap_or(0)
    }

    // ----- Messages -----------------------------------------------------

    fn post(&mut self, from: NodeId, to: NodeId, message: Message) {
        self.speakers.insert(from);
        if self.random(1000) < self.links.loss {
            return;
        }
        let spread = self.links.most_ms - self.links.least_ms + 1;
        let delay = self.links.least_ms + self.random(spread);
        self.sent += 1;
        let key = (self.now_ms + delay, self.sent);
        self.letters.insert(key, Letter { from, to, message });
    }

    fn witness_event(&mut self, id: NodeId, event: witness::Event) {
        let now = self.now_ms;
        let actions = match self
            .hosts
            .get_mut(&id)
            .and_then(|host| host.engine.as_mut())
        {
            Some(Engine::Witness(witness)) => witness.handle(event, now),
            _ => return,
        };
        let votes = actions.iter().any(is_vote);
        let final_blocks = actions.iter().any(|action| {
            matches!(
                action,
                witness::Action::Notify(witness::Notice::Final(_))
            )
        });
        let trap = self
            .hosts
            .get_mut(&id)
            .and_then(|host| host.trap.take_if(|_| votes));
        let mut messages = 0;
        for (number, action) in actions.into_iter().enumerate() {
            if self.is_doomed(id, number) {
                return;
            }
            if !matches!(action, witness::Action::Persist(_)) {
                if trap.is_some_and(|trap| messages >= trap.messages) {
                    break;
                }
                messages += 1;
            }
            self.note_vote(id, &action);
            match action {
                witness::Action::Send { to, message } => self.speak(id, vec![to], message),
                witness::Action::Broadcast { message } => {
                    let others = self.other_witnesses(id);
                    self.speak(id, others, message);
                }
                witness::Action::Persist(stored) => {
                    let host = self.hosts.get_mut(&id).expect("a node");
                    host.disk.store(stored);
                }
                witness::Action::Notify(notice) => match notice {
                    witness::Notice::Evidence(evidence) => {
                        self.evidence.push((id, *evidence));
                    }
                    witness::Notice::Halted(_) => {
                        self.halted.insert(id);
                    }
                    _ => {}
                },
            }
        }
        if final_blocks {
            self.note_owners(id);
        }
        if let Some(trap) = trap {
            self.fall(id, trap.disk);
        }
    }

    /// Remembers for which block a witness stands, when that leaves it.
    fn note_vote(&mut self, id: NodeId, action: &witness::Action) {
        let witness::Action::Broadcast { message } = action else {
            return;
        };
        let (epoch, block) = match message {
            Message::Vote { vote } => {
                let vote = vote.open(&self.genesis).expect("its own vote");
                (vote.epoch, vote.block)
            }
            Message::Proposal { block } => {
                let content = content(block).expect("its own block");
                (content.epoch, block.id())
            }
            _ => return,
        };
        let known = *self.votes.entry((id, epoch)).or_insert(block);
        if known != block {
            self.double_votes.push((id, epoch));
        }
    }

    /// Checks that after the last final block of a node every name has the
    /// owner that it has at every other honest node after the same block.
    fn note_owners(&mut self, id: NodeId) {
        if self.behaviours.contains_key(&id) {
            return;
        }
        let Some(chain) = self.chain(id) else {
            return;
        };
        let height = chain.final_height();
        let owners: Vec<(NameId, OwnerSpec, u64)> = chain
            .final_state()
            .records()
            .map(|record| (record.id, record.owner.clone(), record.epoch))
            .collect();
        let known = self.owners.entry(height).or_insert_with(|| owners.clone());
        assert_eq!(*known, owners, "two owners after block {height}");
    }

    fn follower_event(&mut self, id: NodeId, event: follower::Event) {
        let now = self.now_ms;
        let actions = match self
            .hosts
            .get_mut(&id)
            .and_then(|host| host.engine.as_mut())
        {
            Some(Engine::Follower(follower)) => follower.handle(event, now),
            _ => return,
        };
        let final_blocks = actions.iter().any(|action| {
            matches!(
                action,
                follower::Action::Notify(follower::Notice::Final(_))
            )
        });
        for (number, action) in actions.into_iter().enumerate() {
            if self.is_doomed(id, number) {
                return;
            }
            match action {
                follower::Action::Send { to, message } => self.post(id, to, message),
                follower::Action::Persist(stored) => {
                    let host = self.hosts.get_mut(&id).expect("a node");
                    host.disk.store(stored);
                }
                follower::Action::Notify(notice) => match notice {
                    follower::Notice::Decided { operation, outcome } => {
                        self.outcomes.insert((id, operation), outcome);
                    }
                    follower::Notice::Rejected { error, .. } => {
                        self.rejections.entry(id).or_default().push(error.code);
                    }
                    follower::Notice::Halted(_) => {
                        self.halted.insert(id);
                    }
                    follower::Notice::Final(_) => {}
                },
            }
        }
        if final_blocks {
            self.note_owners(id);
        }
    }

    /// Whether a node crashes before the action with this number.
    fn is_doomed(&mut self, id: NodeId, number: usize) -> bool {
        let doomed = self
            .hosts
            .get(&id)
            .is_some_and(|host| host.doom.is_some_and(|left| number >= left));
        if doomed {
            self.crash(id);
        }
        doomed
    }

    fn other_witnesses(&self, id: NodeId) -> Vec<NodeId> {
        self.genesis
            .witnesses()
            .iter()
            .copied()
            .filter(|witness| *witness != id)
            .collect()
    }

    // ----- Dishonest witnesses ------------------------------------------

    /// Sends what a witness wants to send, or what a dishonest one makes of
    /// it.
    fn speak(&mut self, from: NodeId, to: Vec<NodeId>, message: Message) {
        let behaviour = self.behaviours.get(&from).copied();
        match (behaviour, &message) {
            (Some(Behaviour::Silent), _) => {}
            (Some(Behaviour::TwoBlocks | Behaviour::Equivocates), Message::Proposal { block })
                if to.len() > 1 && self.is_own_block(from, block) =>
            {
                let other = self.other_block(from, block);
                let other =
                    other.map_or_else(|| message.clone(), |block| Message::Proposal { block });
                for (index, to) in to.into_iter().enumerate() {
                    let version = if index == 0 { &message } else { &other };
                    self.post(from, to, version.clone());
                }
            }
            (Some(Behaviour::FrontRuns), Message::Proposal { block })
                if to.len() > 1 && self.is_own_block(from, block) =>
            {
                let favourite = self.favourites.remove(&from);
                let other = favourite.and_then(|one| self.block_with(from, block, one));
                let message =
                    other.map_or_else(|| message.clone(), |block| Message::Proposal { block });
                for to in to {
                    self.post(from, to, message.clone());
                }
            }
            (Some(Behaviour::Withholds), Message::Vote { .. }) => {}
            (Some(Behaviour::Withholds), Message::Proposal { .. }) => {
                if let Some(first) = to.first() {
                    self.post(from, *first, message.clone());
                }
            }
            (Some(Behaviour::ServesNothing), Message::Blocks { .. })
                if to.iter().all(|to| !self.genesis.is_witness(to)) =>
            {
                for to in to {
                    let blocks = Vec::new();
                    self.post(
                        from,
                        to,
                        Message::Blocks {
                            blocks,
                            more: false,
                        },
                    );
                }
            }
            (Some(Behaviour::ServesForgery), Message::Blocks { .. })
                if to.iter().all(|to| !self.genesis.is_witness(to)) =>
            {
                for to in to {
                    if let Some(message) = self.forgery(from) {
                        self.post(from, to, message);
                    }
                }
            }
            (Some(Behaviour::ServesNothing | Behaviour::ServesForgery), Message::Head { .. })
                if to.iter().all(|to| !self.genesis.is_witness(to)) =>
            {
                let height = if behaviour == Some(Behaviour::ServesNothing) {
                    0
                } else {
                    1_000_000
                };
                for to in to {
                    let message = self.false_head(from, height);
                    self.post(from, to, message);
                }
            }
            _ => {
                for to in to {
                    self.post(from, to, message.clone());
                }
            }
        }
    }

    /// What a witness that votes for everything does when it gets a block.
    fn temptation(&mut self, from: NodeId, to: NodeId, message: &Message) {
        let behaviour = self.behaviours.get(&to);
        if !matches!(
            behaviour,
            Some(Behaviour::VotesForAll | Behaviour::Equivocates)
        ) {
            return;
        }
        let Message::Proposal { block } = message else {
            return;
        };
        let Some(content) = content(block) else {
            return;
        };
        // Passed on by somebody else, it has been here already or will be.
        if content.proposer != from {
            return;
        }
        let secret = self.secret(to);
        let ledger = self.genesis.ledger();
        let invented = BlockId::from_bytes([(content.epoch % 251) as u8; 32]);
        for id in [block.id(), invented] {
            let vote = SignedVote::sign(&secret, ledger, content.epoch, id).expect("signed");
            for witness in self.other_witnesses(to) {
                self.post(to, witness, Message::Vote { vote: vote.clone() });
            }
        }
    }

    fn secret(&self, id: NodeId) -> NodeSecret {
        node_secret(self.hosts.get(&id).expect("a node").number)
    }

    fn is_own_block(&self, id: NodeId, block: &SignedBlock) -> bool {
        content(block).is_some_and(|content| content.proposer == id)
    }

    /// Another valid block in the place of one: without its operations, or
    /// with one if it has none.
    fn other_block(&self, from: NodeId, block: &SignedBlock) -> Option<SignedBlock> {
        let mut content = content(block)?;
        let chain = self.chain(from)?;
        let mut state = chain.state_after(&content.parent)?.clone();
        if content.ops.is_empty() {
            let secret = owner(250);
            let action = noted((content.epoch % 251) as u8);
            let last = self.now_ms + DAY_MS;
            let operation = sign(&state, self.now_ms, "", action, last, &[&secret]);
            let verified = operation.verify().ok()?;
            let at = self.genesis.time_of(content.epoch);
            state.apply(&verified, at, content.height).ok()?;
            content.ops.push(operation);
        } else {
            content.ops.clear();
        }
        content.state = state.hash();
        SignedBlock::sign(&self.secret(from), &content).ok()
    }

    /// The block that has one operation in the place of all others.
    fn block_with(
        &self,
        from: NodeId,
        block: &SignedBlock,
        operation: SignedOperation,
    ) -> Option<SignedBlock> {
        let mut content = content(block)?;
        let mut state = self.chain(from)?.state_after(&content.parent)?.clone();
        let verified = operation.verify().ok()?;
        let at = self.genesis.time_of(content.epoch);
        state.apply(&verified, at, content.height).ok()?;
        content.ops = vec![operation];
        content.state = state.hash();
        SignedBlock::sign(&self.secret(from), &content).ok()
    }

    /// A block that looks like the next one but has only the signatures of the
    /// witness that made it.
    fn forgery(&self, from: NodeId) -> Option<Message> {
        let chain = self.chain(from)?;
        let mut state = chain.final_state().clone();
        let parent = chain.final_id();
        let height = chain.final_height() + 1;
        let now = self.genesis.epoch_at(self.now_ms);
        let epoch = (now..now + 200).find(|&epoch| self.genesis.leader(epoch) == from)?;
        let secret = owner(251);
        let last = self.now_ms + DAY_MS;
        let operation = sign(&state, self.now_ms, "", noted(251), last, &[&secret]);
        let verified = operation.verify().ok()?;
        state
            .apply(&verified, self.genesis.time_of(epoch), height)
            .ok()?;
        let key = self.secret(from);
        let block = Block {
            v: 1,
            ledger: self.genesis.ledger(),
            parent,
            height,
            epoch,
            ops: vec![operation],
            state: state.hash(),
            proposer: from,
        };
        let block = SignedBlock::sign(&key, &block).ok()?;
        // Its own vote besides its own proposal.
        let vote = SignedVote::sign(&key, self.genesis.ledger(), epoch, block.id()).ok()?;
        let votes = vec![vote];
        Some(Message::Blocks {
            blocks: vec![CertifiedBlock { block, votes }],
            more: false,
        })
    }

    fn false_head(&self, from: NodeId, height: u64) -> Message {
        let block = self.genesis.ledger().genesis_block();
        let head = Head {
            v: 1,
            ledger: self.genesis.ledger(),
            at: self.now_ms,
            final_height: height,
            final_block: block,
            tip_height: height,
            tip: block,
        };
        Message::Head {
            head: SignedHead::sign(&self.secret(from), &head).expect("signed"),
        }
    }

    // ----- Looking inside -----------------------------------------------

    /// The blocks a node knows, if it is running.
    pub fn chain(&self, id: NodeId) -> Option<&Chain> {
        match self.hosts.get(&id)?.engine.as_ref()? {
            Engine::Witness(witness) => Some(witness.chain()),
            Engine::Follower(follower) => Some(follower.chain()),
        }
    }

    /// A follower that is running.
    pub fn follower(&self, id: NodeId) -> &Follower {
        let host = self.hosts.get(&id).expect("a node");
        match &host.engine {
            Some(Engine::Follower(follower)) => follower,
            _ => panic!("not a running follower"),
        }
    }

    /// The record of a name as a node has it. The node has to be running, and
    /// the name to exist.
    pub fn record(&self, id: NodeId, subject: &str) -> &NameRecord {
        self.chain(id)
            .expect("it is running")
            .final_state()
            .record(&name(subject))
            .expect("the name exists")
    }

    /// All nodes, witnesses and followers.
    pub fn nodes(&self) -> Vec<NodeId> {
        self.hosts.keys().copied().collect()
    }

    /// What was found out about dishonest witnesses, by anybody.
    pub fn evidence(&self) -> Vec<&Evidence> {
        self.evidence.iter().map(|(_, found)| found).collect()
    }

    /// What one witness found out about others.
    pub fn evidence_at(&self, id: NodeId) -> Vec<&Evidence> {
        self.evidence
            .iter()
            .filter(|(finder, _)| *finder == id)
            .map(|(_, found)| found)
            .collect()
    }

    /// The witnesses that stood for two blocks in one epoch by what their
    /// engine said, and the epochs. What the simulation makes a dishonest one
    /// say does not count.
    pub fn double_votes(&self) -> &[(NodeId, u64)] {
        &self.double_votes
    }

    /// The last epoch in which a witness voted or proposed.
    pub fn last_vote(&self, id: NodeId) -> Option<u64> {
        let own = self.votes.keys().filter(|(voter, _)| *voter == id);
        own.map(|(_, epoch)| *epoch).max()
    }

    /// Whether a node ever sent anything.
    pub fn has_spoken(&self, id: NodeId) -> bool {
        self.speakers.contains(&id)
    }

    /// The epoch that it is.
    pub fn epoch(&self) -> u64 {
        self.genesis.epoch_at(self.now_ms)
    }

    /// Whether all honest nodes run and have the same last final block.
    pub fn is_level(&self) -> bool {
        let mut ends = BTreeSet::new();
        for id in self.hosts.keys() {
            if self.behaviours.contains_key(id) {
                continue;
            }
            ends.insert(self.chain(*id).map(Chain::final_id));
        }
        ends.len() == 1 && !ends.contains(&None)
    }

    /// The nodes that found a contradiction and stopped.
    pub fn halted(&self) -> &BTreeSet<NodeId> {
        &self.halted
    }

    /// Why a follower did not take what a witness sent.
    pub fn rejections(&self, id: NodeId) -> &[NamesCode] {
        self.rejections
            .get(&id)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    /// What became of an operation, as a follower found out.
    pub fn outcome(&self, id: NodeId, operation: OpId) -> Option<&Outcome> {
        self.outcomes.get(&(id, operation))
    }

    /// Whether a follower knows that an operation is final.
    pub fn is_final(&self, id: NodeId, operation: OpId) -> bool {
        matches!(self.outcome(id, operation), Some(Outcome::Final(_)))
    }

    /// The code with which an operation was refused for good.
    pub fn refusal(&self, id: NodeId, operation: OpId) -> Option<NamesCode> {
        match self.outcome(id, operation) {
            Some(Outcome::Refused(error)) => Some(error.code),
            _ => None,
        }
    }

    // ----- Operations ---------------------------------------------------

    /// Signs an operation for what a follower knows, valid for a day.
    pub fn sign_on(
        &self,
        id: NodeId,
        subject: &str,
        action: Action,
        signers: &[&OwnerSecret],
    ) -> SignedOperation {
        let state = self.follower(id).chain().final_state();
        let last = self.now_ms + DAY_MS;
        sign(state, self.now_ms, subject, action, last, signers)
    }

    /// Lets a follower submit an operation.
    pub fn submit(&mut self, id: NodeId, operation: SignedOperation) -> OpId {
        let operation_id = operation.id();
        self.follower_event(id, follower::Event::Submit(operation));
        operation_id
    }

    /// Sends an operation to every witness at once, as a client does that does
    /// not care who sees it.
    pub fn shout(&mut self, id: NodeId, operation: &SignedOperation) {
        for witness in self.genesis.witnesses().to_vec() {
            let operation = operation.clone();
            self.post(id, witness, Message::Submit { operation });
        }
    }

    /// Signs and submits an operation.
    pub fn ask(
        &mut self,
        id: NodeId,
        subject: &str,
        action: Action,
        signers: &[&OwnerSecret],
    ) -> OpId {
        let operation = self.sign_on(id, subject, action, signers);
        self.submit(id, operation)
    }

    /// As [`Network::ask`], and waits until every running node knows that it is
    /// final.
    pub fn done(
        &mut self,
        id: NodeId,
        subject: &str,
        action: Action,
        signers: &[&OwnerSecret],
    ) -> OpId {
        let word = action.word();
        let operation = self.ask(id, subject, action, signers);
        let everywhere = |network: &Network| {
            network.is_final(id, operation)
                && network.nodes().into_iter().all(|node| {
                    network
                        .chain(node)
                        .is_none_or(|chain| recorded(chain.final_state(), subject, &operation))
                })
        };
        let after = self.until(300, everywhere);
        assert!(
            after.is_some(),
            "{word} is not final: {:?}",
            self.outcome(id, operation)
        );
        operation
    }

    /// Announces a name for the owner with one key, and waits until it can be
    /// registered.
    pub fn announce(&mut self, id: NodeId, subject: &str, number: u8) {
        let action = announcement(&self.genesis, subject, &single(number));
        let operation = self.ask(id, subject, action, &[&owner(number)]);
        let after = self.until(300, |network| network.is_final(id, operation));
        assert!(after.is_some(), "the announcement is not final");
        self.epochs(COMMIT_EPOCHS);
    }

    /// Announces and registers a name for the owner with one key. Every running
    /// node knows it then.
    pub fn register(&mut self, id: NodeId, subject: &str, number: u8, target: Target) -> OpId {
        self.announce(id, subject, number);
        let action = registration(single(number), Some(target));
        self.done(id, subject, action, &[&owner(number)])
    }

    // ----- What always has to be so -------------------------------------

    /// Checks that no two honest nodes contradict each other: of any two, one
    /// has all final blocks of the other, and the same state after them.
    /// Returns the height of the highest final block.
    pub fn assert_consistent(&self) -> u64 {
        assert!(self.halted.is_empty(), "somebody found a contradiction");
        assert!(self.double_votes.is_empty(), "{:?}", self.double_votes);
        let mut longest: Option<&Chain> = None;
        for id in self.hosts.keys() {
            if self.behaviours.contains_key(id) {
                continue;
            }
            let Some(chain) = self.chain(*id) else {
                continue;
            };
            assert_eq!(chain.final_state().hash(), chain.final_state_hash());
            let Some(best) = longest else {
                longest = Some(chain);
                continue;
            };
            let common = best.final_height().min(chain.final_height());
            for height in 0..=common {
                assert_eq!(best.final_at(height), chain.final_at(height), "{height}");
            }
            if best.final_height() == chain.final_height() {
                assert_eq!(best.final_state_hash(), chain.final_state_hash());
                assert_eq!(best.final_state(), chain.final_state());
            }
            if chain.final_height() > best.final_height() {
                longest = Some(chain);
            }
        }
        longest.map_or(0, Chain::final_height)
    }
}

/// Whether a witness stands for a block with this.
fn is_vote(action: &witness::Action) -> bool {
    matches!(
        action,
        witness::Action::Broadcast {
            message: Message::Vote { .. } | Message::Proposal { .. },
        }
    )
}

/// What a block says, without any check.
pub fn content(block: &SignedBlock) -> Option<Block> {
    let envelope = serde_json::to_value(block).ok()?;
    let payload = envelope.get("payload")?.as_str()?;
    serde_json::from_str(payload).ok()
}
