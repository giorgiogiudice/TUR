// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The daemon: one task that owns the node and does what it says.
//!
//! Everything else reports to this task over two bounded channels, one for the
//! network and one for the control socket, and threads that work on files over
//! a third ([`crate::sites`]). For each event the node is asked
//! once, and its actions are carried out in their order before the next event
//! is looked at. That includes writing the state files, so this task blocks
//! for the time a write to the disk takes; nothing that follows from a change
//! is sent before the change is saved.
//!
//! # The node reads files
//!
//! The node answers a question for a blob by reading and hashing it, and
//! verifies what it gets in the same way, all within `Node::handle`. So the
//! event is handed to it inside [`tokio::task::block_in_place`]: the worker
//! thread of the runtime first gives its other tasks away, so connections,
//! the control socket, timers and the gateway go on. The alternative, a thread
//! of its own for the node with channels in both directions, would do the same
//! for more code and one more place where the order of things can go wrong.
//! `block_in_place` needs the runtime with several threads, which
//! [`crate::cli`] builds; on another one it panics.
//!
//! What remains is that this task does one thing at a time. While the node
//! verifies one large thing, such as all blobs of a site whose download is
//! complete, its other work and the answers on the control socket wait for
//! that. A blob is at most 1 MiB, so an ordinary step is short; the steps that
//! look at a whole site read its manifests and the sizes of its chunks, not
//! the chunks. Collecting garbage lists the whole store.
//!
//! # Two connections with the same node
//!
//! The node is never told of a second connection while it has one. If two
//! nodes dial each other at the same time, [`address::keep`] decides. The node
//! that dials with the better right waits a moment for its own attempt before
//! it takes the connection that came in, so usually there is only one from the
//! beginning. Where a connection does take the place of another, the end of
//! the old one is reported before the new one.
//!
//! # Names
//!
//! The ledger of names has a task of its own ([`crate::names`]). This one starts
//! it, tells it when the socket opens and closes, and hands on what programs
//! ask about names. Nothing else goes from one to the other.
//!
//! # Sealed sites
//!
//! The two duties the core leaves to the daemon are done here: a read key is on
//! the disk before a version is signed with it (`prepare_sealed`), and that a
//! site is sealed is written down twice (`create_site`, `publish_sealed`). See
//! [`crate::sealed`].
//!
//! # When the disk does not cooperate
//!
//! The core has no way to be told that something could not be saved. The daemon
//! then says so in the log and in `status`, answers the request that caused it
//! with a failure, and tries again with every tick. Messages that arrived wait
//! in memory in the meantime.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use iroh::SecretKey;
use iroh::endpoint::Connection;
use ring::rand::SystemRandom;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::{AbortHandle, JoinSet, block_in_place, spawn_blocking};
use tokio::time::{MissedTickBehavior, interval, timeout};
use tur_network::backoff::{LinkState, PathKind};
use tur_network::blobstore::{Pin, PinReason, Walk};
use tur_network::files::create_private_directory;
use tur_network::message::Message;
use tur_network::package::check_readable;
use tur_network::pairing::Ticket;
use tur_network::record::{Ability, AddrHint};
use tur_network::seal::Generation;
use tur_network::sealed::{SealedBuilder, SealedContent, sign_sealed_version};
use tur_network::sealkeys::PrintedKey;
use tur_network::site::{
    SiteBook, SiteRecord, SiteSecret, SiteWithdrawal, clean_title, sign_version, site_key_path,
    write_new_site_key,
};
use tur_network::trust::{Role, TrustEntry};
use tur_network::{
    Action, ContentId, Event, NetworkCode, NetworkError, Node, NodeId, Notice, SiteId, StateFile,
};

use crate::address::{self, Keep};
use crate::config::{Config, effective_uid, refuse_root};
use crate::control::{
    self, Call, DEFAULT_MESSAGES, DEFAULT_MINUTES, MAX_MINUTES, MAX_RETURNED_MESSAGES, Work,
};
use crate::control_server::{ControlSocket, Reply, Request};
use crate::core_glue;
use crate::errors::{Failure, ShellCode};
use crate::gateway::{self, Browsable, Gateway};
use crate::links::{
    CloseCode, Counters, FLUSH_TIMEOUT, LinkEvent, LinkHandle, LinkRef, Queued, StreamHandle,
    close_now, link, path_kind,
};
use crate::log::{Field, Level, Logger, now_ms};
use crate::mailbox::{MAILBOX_FILE, Mailbox};
use crate::names::{self, Answer, Ask, Names};
use crate::notices::{self, Published};
use crate::sealed::{self, Mark, Sealing};
use crate::sites::{self, Finished, Notes, Operations, Package, Source};
use crate::store::Blobs;
use crate::transport::Transport;

/// How many connections there may be with nodes that are not trusted, and by
/// how many the setting `max_peers` may be exceeded because of them.
pub const PAIRING_ALLOWANCE: usize = 8;

const TICK: Duration = Duration::from_secs(1);

/// How long the node with the better right waits for its own attempt before it
/// takes a connection the other one made.
const PARK_TIME: Duration = Duration::from_secs(2);

/// How long to wait before the socket is tried again.
const BIND_RETRY: Duration = Duration::from_secs(30);

/// How many reports of the network may wait. Each can hold a frame, so this
/// also bounds the memory.
const EVENT_QUEUE: usize = 64;

const REQUEST_QUEUE: usize = 16;
const MAX_SUBSCRIBERS: usize = 16;
const SUBSCRIBER_QUEUE: usize = 256;

/// Runs the daemon until `shutdown` ends or a program asks it to stop. It then
/// closes its connections, saves its state and returns.
///
/// # Errors
///
/// Whatever keeps it from starting, or from saving its state at the end.
pub async fn run(config: Config, shutdown: impl Future<Output = ()> + Send) -> Result<(), Failure> {
    let uid = effective_uid()?;
    refuse_root(uid, config.allow_root)?;
    if let Some(address) = &config.gateway {
        gateway::check_address(address)?;
    }
    create_private_directory(&config.state_dir)?;
    // Held until the end. The system releases it even if the process is
    // killed.
    let _lock = core_glue::lock_state(&config.state_dir)?;
    let identity = core_glue::load_identity(&config.state_dir)?;
    let state = core_glue::load_state(&config.state_dir, now_ms() / 1000)?;
    let mailbox = Mailbox::open(&config.state_dir)?;
    let logger = Logger::new(config.verbose_ids).with_copy(config.testing.log);
    let mut server: JoinSet<()> = JoinSet::new();
    let blobs = Blobs::new(&config.state_dir);
    let browsable = watch::Sender::new(Arc::new(sites::browsable(&state.sites, &state.pins)));
    let sealed_sites = watch::Sender::new(Arc::new(sealed::known(&state)));
    let names = match &config.names {
        Some(settings) => {
            // The key is read once more, because a key is never copied.
            let secret = core_glue::load_identity(&config.state_dir)?.node;
            let (sites, blobs) = (browsable.subscribe(), blobs.clone());
            let (names, work) = names::start(&config, settings, secret, sites, blobs, logger)?;
            server.spawn(work);
            Some(names)
        }
        None => None,
    };
    let socket = ControlSocket::bind(&config.control, uid)?;

    let gateway = match config.gateway {
        Some(address) => Some(Gateway::bind(address).await?),
        None => None,
    };

    let (events, mut reports) = mpsc::channel(EVENT_QUEUE);
    let (requests, mut calls) = mpsc::channel(REQUEST_QUEUE);
    server.spawn(socket.serve(requests));
    // One for each piece of work that was begun, and that number is limited.
    let (work, mut results) = mpsc::unbounded_channel();
    let gateway_address = gateway.as_ref().map(Gateway::address);
    if let Some(gateway) = gateway {
        let directory = config.state_dir.clone();
        let (sites, sealed) = (browsable.subscribe(), sealed_sites.subscribe());
        server.spawn(gateway.serve(directory, sites, sealed, names.clone(), logger));
    }

    let mut daemon = Daemon {
        logger,
        node: core_glue::new_node(
            identity.node,
            &config.label,
            state,
            Box::new(blobs.for_node()),
        ),
        key: identity.transport,
        config,
        random: SystemRandom::new(),
        events,
        counters: Arc::new(Counters::default()),
        next: 1,
        transport: None,
        bind_failure: None,
        next_bind: None,
        links: BTreeMap::new(),
        link_tasks: JoinSet::new(),
        streams: HashMap::new(),
        dials: HashMap::new(),
        parked: HashMap::new(),
        short_codes: HashMap::new(),
        joining: HashSet::new(),
        waiting: BTreeMap::new(),
        revoked_by: HashMap::new(),
        blobs,
        notes: Notes::default(),
        operations: Operations::default(),
        work,
        browsable,
        sealed_sites,
        gateway: gateway_address,
        names,
        subscribers: Vec::new(),
        mailbox,
        undelivered: VecDeque::new(),
        unsaved: Vec::new(),
    };
    daemon.started();
    let _ = daemon.apply_transport().await;

    let mut ticks = interval(TICK);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut shutdown = std::pin::pin!(shutdown);
    let farewell = loop {
        tokio::select! {
            () = &mut shutdown => break None,
            _ = ticks.tick() => daemon.tick().await,
            Some(report) = reports.recv() => daemon.report(report),
            Some(finished) = results.recv() => block_in_place(|| daemon.finished(finished)),
            Some(request) = calls.recv() => {
                if let Some(written) = daemon.answer(request).await {
                    break Some(written);
                }
            }
        }
    };
    if let Some(written) = farewell {
        // Ends when the answer was written, or the client is gone.
        let _ = timeout(TICK, written).await;
    }
    let result = daemon.stop().await;
    server.shutdown().await;
    result
}

/// A connection the node knows of.
struct Link {
    number: u64,
    handle: LinkHandle,
    connection: Connection,
    dialled_here: bool,
    path: PathKind,
    since: Instant,
    since_ms: u64,
}

/// An attempt to connect.
struct Dial {
    attempt: u64,
    task: AbortHandle,
}

/// A connection that came in while this node was dialling the same one with
/// the better right.
struct Parked {
    connection: Connection,
    since: Instant,
}

/// A pairing that waits for a person.
struct Waiting {
    label: String,
    role: Role,
    short_code: String,
    since: Instant,
    /// This node created the ticket, so the person here decides.
    here: bool,
    confirmed: bool,
}

/// What came of an event, for the program that caused it.
#[derive(Default)]
struct Outcome {
    refused: Option<NetworkCode>,
    ticket: Option<Ticket>,
    unsaved: Option<Failure>,
}

struct Daemon {
    logger: Logger,
    node: Node,
    key: SecretKey,
    config: Config,
    random: SystemRandom,
    events: mpsc::Sender<LinkEvent>,
    /// What the tasks of the streams count.
    counters: Arc<Counters>,
    /// The next number for a connection, an attempt or a binding.
    next: u64,
    transport: Option<Transport>,
    bind_failure: Option<Failure>,
    next_bind: Option<Instant>,
    links: BTreeMap<NodeId, Link>,
    /// The tasks of the connections, including those that are closing.
    link_tasks: JoinSet<()>,
    streams: HashMap<u64, (NodeId, StreamHandle)>,
    dials: HashMap<NodeId, Dial>,
    parked: HashMap<NodeId, Parked>,
    short_codes: HashMap<NodeId, String>,
    /// The nodes whose ticket is being used here.
    joining: HashSet<NodeId>,
    /// The pairings that wait for a person, on either side.
    waiting: BTreeMap<NodeId, Waiting>,
    /// Which other node of the person has revoked a node.
    revoked_by: HashMap<NodeId, NodeId>,
    blobs: Blobs,
    /// What the site book of the node lacks.
    notes: Notes,
    operations: Operations,
    /// For the threads that work on files.
    work: mpsc::UnboundedSender<Finished>,
    /// For the gateway.
    browsable: watch::Sender<Arc<Browsable>>,
    /// The sealed sites that are known here, which the gateway does not serve.
    sealed_sites: watch::Sender<Arc<BTreeSet<SiteId>>>,
    gateway: Option<SocketAddr>,
    /// The way to the ledger of names.
    names: Option<Names>,
    subscribers: Vec<mpsc::Sender<String>>,
    mailbox: Mailbox,
    /// Messages that could not be written to the mailbox yet.
    undelivered: VecDeque<Message>,
    /// State files that could not be written yet.
    unsaved: Vec<StateFile>,
}

impl Daemon {
    fn next_number(&mut self) -> u64 {
        let number = self.next;
        self.next += 1;
        number
    }

    fn started(&self) {
        let settings = &self.node.state().settings;
        let fields = [
            ("node", Field::Node(self.node.id())),
            ("version", Field::Text(env!("CARGO_PKG_VERSION"))),
            ("enabled", Field::Flag(settings.enabled)),
            ("listen", Field::Flag(settings.listen)),
        ];
        self.logger.write(Level::Info, "started", &fields);
    }

    // ----- The node ------------------------------------------------------

    /// Tells the node what happened and does what it answers, including what
    /// follows from that at once.
    fn step(&mut self, event: Event) -> Outcome {
        // See the top of this file.
        block_in_place(|| {
            let mut outcome = Outcome::default();
            let mut queue = VecDeque::from([event]);
            while let Some(event) = queue.pop_front() {
                for action in self.node.handle(event, now_ms()) {
                    self.carry_out(action, &mut queue, &mut outcome);
                }
            }
            outcome
        })
    }

    // The last arm is for actions the core will have later. Until then the
    // compiler sees that nothing reaches it.
    #[allow(unreachable_patterns)]
    fn carry_out(&mut self, action: Action, queue: &mut VecDeque<Event>, outcome: &mut Outcome) {
        match action {
            Action::Connect { peer, hints } => self.connect(peer, &hints, queue),
            Action::OpenStream {
                peer,
                protocol,
                token,
            } => {
                let asked = self
                    .links
                    .get(&peer)
                    .is_some_and(|link| link.handle.open(protocol, token));
                if !asked {
                    queue.push_back(core_glue::open_failed(token));
                }
            }
            Action::SendFrame { stream, body } => self.send_frame(stream, body, queue),
            Action::CloseStream { stream } => {
                // Dropping the handle closes the stream after what was sent.
                self.streams.remove(&stream);
            }
            Action::CloseConnection { peer } => {
                self.end_dial(&peer);
                if let Some(parked) = self.parked.remove(&peer) {
                    close_now(&parked.connection, CloseCode::NotWanted);
                }
                if self.drop_link(&peer, CloseCode::NotWanted, true) {
                    self.publish(&notices::about("disconnected", &peer));
                }
            }
            Action::Persist(file) => {
                if let Err(failure) = self.save(file) {
                    outcome.unsaved = Some(failure);
                }
            }
            Action::Deliver(message) => self.deliver(message),
            Action::Notify(notice) => self.notify(notice, outcome),
            _ => {
                let fields = [("detail", Field::Text("not handled by this shell version"))];
                self.logger.write(Level::Warning, "action_unknown", &fields);
            }
        }
    }

    fn send_frame(&mut self, stream: u64, body: Vec<u8>, queue: &mut VecDeque<Event>) {
        let Some((peer, handle)) = self.streams.get(&stream) else {
            return;
        };
        self.record_frame(*peer, &body);
        let (level, event) = match handle.send(body) {
            Queued::Yes => return,
            Queued::Full => (Level::Warning, "stream_stuck"),
            Queued::Broken => (Level::Info, "stream_broken"),
        };
        self.logger
            .write(level, event, &[("peer", Field::Node(*peer))]);
        if let Some((_, handle)) = self.streams.remove(&stream) {
            handle.give_up();
        }
        queue.push_back(core_glue::stream_closed(stream));
    }

    /// Keeps a frame for a test that asked for it, and for nobody else.
    fn record_frame(&self, peer: NodeId, body: &[u8]) {
        if let Some(frames) = self.config.testing.frames {
            let mut frames = frames.lock().unwrap_or_else(PoisonError::into_inner);
            frames.push((peer, body.to_vec()));
        }
    }

    fn notify(&mut self, notice: Notice, outcome: &mut Outcome) {
        if let Some(published) = notices::report(self.logger, &notice) {
            self.publish(&published);
        }
        match notice {
            Notice::InvitationCreated { ticket } => outcome.ticket = Some(ticket),
            Notice::CommandRefused { code } => outcome.refused = Some(code),
            Notice::PairingWaiting {
                peer,
                label,
                role,
                short_code,
            } => {
                let here = !self.joining.contains(&peer);
                // It is told again when the other node comes back.
                let since = self
                    .waiting
                    .get(&peer)
                    .map_or_else(Instant::now, |waiting| waiting.since);
                let waiting = Waiting {
                    label,
                    role,
                    short_code,
                    since,
                    here,
                    confirmed: false,
                };
                self.waiting.insert(peer, waiting);
            }
            Notice::Paired {
                peer, short_code, ..
            } => {
                self.joining.remove(&peer);
                self.waiting.remove(&peer);
                self.revoked_by.remove(&peer);
                self.short_codes.insert(peer, short_code);
            }
            Notice::PairingFailed { peer, .. } => self.pairing_failed(&peer),
            Notice::Revoked { peer } => {
                self.pairing_failed(&peer);
                self.short_codes.remove(&peer);
            }
            Notice::RevokedByOwnNode { peer, by, .. } => {
                self.revoked_by.insert(peer, by);
            }
            Notice::SiteFetched { site, seq, .. } | Notice::SiteUpdated { site, seq, .. } => {
                self.fetch_ended(&site, Ok(seq));
            }
            Notice::SiteFetchFailed { site, code } => {
                self.fetch_ended(&site, Err(code.into()));
            }
            Notice::SiteUnpinned { site } => {
                let failure = Failure::from(NetworkError::new(
                    NetworkCode::SiteUnknown,
                    "the copy was given up meanwhile",
                ));
                self.fetch_ended(&site, Err(failure));
            }
            _ => {}
        }
    }

    /// A second node that comes with a used ticket fails too, and that does not
    /// end the pairing that waits with the first one: the node says which one
    /// it is.
    fn pairing_failed(&mut self, peer: &NodeId) {
        self.joining.remove(peer);
        self.waiting.remove(peer);
    }

    /// Sends an event to everybody who asked for them. Who does not keep up is
    /// disconnected.
    fn publish(&mut self, published: &Published) {
        if self.subscribers.is_empty() {
            return;
        }
        let line = control::event_line(published.event, published.data.clone());
        self.subscribers
            .retain(|subscriber| subscriber.try_send(line.clone()).is_ok());
    }

    // ----- The disk ------------------------------------------------------

    fn save(&mut self, file: StateFile) -> Result<(), Failure> {
        let result = if file == StateFile::Sites {
            sites::save_book(&self.book(), &self.config.state_dir)
        } else {
            core_glue::save_state(&self.node, file, &self.config.state_dir)
        };
        if matches!(file, StateFile::Sites | StateFile::Pins) {
            // Also if it was not saved: what is in memory counts, above all
            // that a site was withdrawn.
            let state = self.node.state();
            let browsable = sites::browsable(&state.sites, &state.pins);
            self.browsable.send_replace(Arc::new(browsable));
        }
        if matches!(
            file,
            StateFile::Sites | StateFile::Pins | StateFile::SealedSites
        ) {
            let known = sealed::known(self.node.state());
            self.sealed_sites.send_replace(Arc::new(known));
        }
        self.unsaved.retain(|other| *other != file);
        if let Err(failure) = &result {
            self.unsaved.push(file);
            let fields = [
                ("file", Field::Text(file.as_str())),
                ("code", Field::Text(&failure.code)),
            ];
            self.logger.write(Level::Error, "not_saved", &fields);
        }
        result
    }

    /// The site book of the node with what was added to it here.
    fn book(&self) -> Cow<'_, SiteBook> {
        self.notes.merged(&self.node.state().sites)
    }

    fn deliver(&mut self, message: Message) {
        let published = notices::delivered(self.logger, &message);
        self.undelivered.push_back(message);
        if self.write_mailbox() {
            self.publish(&published);
        }
    }

    /// Writes the messages that wait to the mailbox, in their order. Returns
    /// whether the last of them is to be published, which it is not if the
    /// mailbox had it already.
    fn write_mailbox(&mut self) -> bool {
        let mut new = true;
        while let Some(message) = self.undelivered.front() {
            match self.mailbox.append(message) {
                Ok(added) => {
                    new = added;
                    self.undelivered.pop_front();
                }
                Err(error) => {
                    let fields = [
                        ("file", Field::Text(MAILBOX_FILE)),
                        ("code", Field::Text(error.code.as_str())),
                    ];
                    self.logger.write(Level::Error, "not_saved", &fields);
                    // The retry does not publish it, so it is published now.
                    return true;
                }
            }
        }
        new
    }

    // ----- The socket ----------------------------------------------------

    /// Opens or closes the network socket, so that there is one exactly when
    /// the settings say so.
    async fn apply_transport(&mut self) -> Result<(), Failure> {
        // Copied, because nothing of the node may be borrowed while this waits.
        let (wanted, relays) = {
            let settings = &self.node.state().settings;
            (settings.enabled && settings.listen, settings.relays.clone())
        };
        if !wanted {
            self.bind_failure = None;
            self.next_bind = None;
            self.close_transport(CloseCode::NotWanted).await;
            return Ok(());
        }
        if self.transport.is_some() {
            return Ok(());
        }
        let generation = self.next_number();
        let key = self.key.clone();
        let bound = Transport::bind(
            &self.config,
            &relays,
            key,
            generation,
            self.events.clone(),
            self.names.as_ref(),
        )
        .await;
        match bound {
            Ok(transport) => {
                self.bind_failure = None;
                self.next_bind = None;
                let count = transport.listening().len() as u64;
                let hints = transport.hints();
                self.transport = Some(transport);
                let fields = [("sockets", Field::Number(count))];
                self.logger.write(Level::Info, "listening", &fields);
                self.set_addresses(hints);
                Ok(())
            }
            Err(failure) => {
                let fields = [("code", Field::Text(&failure.code))];
                self.logger.write(Level::Error, "not_listening", &fields);
                self.bind_failure = Some(failure.clone());
                self.next_bind = Some(Instant::now() + BIND_RETRY);
                Err(failure)
            }
        }
    }

    /// Closes every connection and the socket. The node is not told of the
    /// connections: either it asked for it, or it is not asked again.
    async fn close_transport(&mut self, code: CloseCode) {
        let Some(transport) = self.transport.take() else {
            return;
        };
        self.drop_all_links(code);
        if let Some(names) = &self.names {
            names.close(FLUSH_TIMEOUT + TICK).await;
        }
        let links = &mut self.link_tasks;
        let finish = async { while links.join_next().await.is_some() {} };
        let _ = timeout(FLUSH_TIMEOUT + TICK, finish).await;
        self.link_tasks.shutdown().await;
        transport.close().await;
        self.logger.write(Level::Info, "stopped_listening", &[]);
    }

    /// Ends every connection and every attempt. The node is not told.
    fn drop_all_links(&mut self, code: CloseCode) {
        let peers: Vec<NodeId> = self.links.keys().copied().collect();
        for peer in peers {
            self.drop_link(&peer, code, true);
        }
        for (_, parked) in self.parked.drain() {
            close_now(&parked.connection, code);
        }
        for (_, dial) in self.dials.drain() {
            dial.task.abort();
        }
    }

    fn set_addresses(&mut self, hints: Vec<AddrHint>) {
        let fields = [("count", Field::Number(hints.len() as u64))];
        self.logger.write(Level::Info, "addresses", &fields);
        self.step(core_glue::set_addresses(hints));
    }

    async fn stop(&mut self) -> Result<(), Failure> {
        self.blobs.stop_work();
        self.close_transport(CloseCode::Stopping).await;
        self.write_mailbox();
        let mut result = Ok(());
        for file in self.unsaved.clone() {
            if let Err(failure) = self.save(file) {
                result = Err(failure);
            }
        }
        if !self.undelivered.is_empty() {
            result = Err(NetworkError::new(
                NetworkCode::StateUnwritable,
                format!("{} messages are lost", self.undelivered.len()),
            )
            .into());
        }
        self.logger.write(Level::Info, "stopped", &[]);
        result
    }

    // ----- Time ----------------------------------------------------------

    async fn tick(&mut self) {
        while self.link_tasks.try_join_next().is_some() {}
        self.subscribers
            .retain(|subscriber| !subscriber.is_closed());
        for file in self.unsaved.clone() {
            let _ = self.save(file);
        }
        if !self.undelivered.is_empty() {
            self.write_mailbox();
        }
        if self.next_bind.is_some_and(|time| time <= Instant::now()) {
            let _ = self.apply_transport().await;
        }
        let overdue: Vec<NodeId> = self
            .parked
            .iter()
            .filter(|(_, parked)| parked.since.elapsed() >= PARK_TIME)
            .map(|(peer, _)| *peer)
            .collect();
        for peer in overdue {
            self.end_dial(&peer);
            if let Some(parked) = self.parked.remove(&peer) {
                self.take_connection(peer, parked.connection, false);
            }
        }
        match core_glue::tick(&self.random) {
            Ok(event) => {
                self.step(event);
            }
            Err(failure) => {
                let fields = [("code", Field::Text(&failure.code))];
                self.logger.write(Level::Error, "no_tick", &fields);
            }
        }
    }

    // ----- Connections ---------------------------------------------------

    fn connect(&mut self, peer: NodeId, hints: &[AddrHint], queue: &mut VecDeque<Event>) {
        if let Some(link) = self.links.get(&peer) {
            queue.push_back(core_glue::connected(peer, link.path));
            return;
        }
        self.end_dial(&peer);
        let attempt = self.next_number();
        let task = self
            .transport
            .as_mut()
            .and_then(|transport| transport.dial(peer, attempt, hints));
        match task {
            Some(task) => {
                self.dials.insert(peer, Dial { attempt, task });
            }
            None => queue.push_back(core_glue::connect_failed(peer)),
        }
    }

    fn end_dial(&mut self, peer: &NodeId) {
        if let Some(dial) = self.dials.remove(peer) {
            dial.task.abort();
        }
    }

    /// Closes a connection and forgets its streams. Returns whether there was
    /// one.
    fn drop_link(&mut self, peer: &NodeId, code: CloseCode, flush: bool) -> bool {
        self.streams.retain(|_, (remote, _)| *remote != *peer);
        let Some(link) = self.links.remove(peer) else {
            return false;
        };
        link.handle.close(code, flush);
        true
    }

    /// The connection a report is about, if it is still the one with that
    /// node.
    fn current(&mut self, link: LinkRef) -> Option<&mut Link> {
        self.links
            .get_mut(&link.peer)
            .filter(|current| current.number == link.number)
    }

    fn report(&mut self, event: LinkEvent) {
        match event {
            LinkEvent::Dialled {
                peer,
                attempt,
                connection,
            } => self.dialled(peer, attempt, connection),
            LinkEvent::Accepted {
                generation,
                connection,
            } => self.accepted(generation, connection),
            LinkEvent::AddressesChanged {
                generation,
                address,
            } => {
                let hints = self
                    .transport
                    .as_ref()
                    .filter(|transport| transport.generation() == generation)
                    .map(|transport| transport.hints_of(&address));
                if let Some(hints) = hints {
                    self.set_addresses(hints);
                }
            }
            LinkEvent::Lost { link, reason } => {
                if self.current(link).is_none() {
                    return;
                }
                let fields = [
                    ("peer", Field::Node(link.peer)),
                    ("reason", Field::Text(&reason)),
                ];
                self.logger.write(Level::Info, "disconnected", &fields);
                self.drop_link(&link.peer, CloseCode::NotWanted, false);
                self.publish(&notices::about("disconnected", &link.peer));
                self.step(core_glue::disconnected(link.peer));
            }
            LinkEvent::PathChanged { link, path } => {
                let Some(current) = self.current(link) else {
                    return;
                };
                current.path = path;
                let fields = [
                    ("peer", Field::Node(link.peer)),
                    ("path", Field::Text(path_name(path))),
                ];
                self.logger.write(Level::Info, "path_changed", &fields);
            }
            LinkEvent::OwnStream {
                link,
                token,
                protocol,
                stream,
            } => {
                if self.current(link).is_none() {
                    return;
                }
                let event = match stream {
                    Some(stream) => {
                        let number = stream.number();
                        self.streams.insert(number, (link.peer, stream));
                        core_glue::own_stream(number, link.peer, protocol, token)
                    }
                    None => core_glue::open_failed(token),
                };
                self.step(event);
            }
            LinkEvent::RemoteStream {
                link,
                protocol,
                stream,
            } => {
                if self.current(link).is_none() {
                    return;
                }
                let number = stream.number();
                self.streams.insert(number, (link.peer, stream));
                self.step(core_glue::remote_stream(number, link.peer, protocol));
            }
            LinkEvent::Frame { stream, body } => {
                if let Some((peer, _)) = self.streams.get(&stream) {
                    self.record_frame(*peer, &body);
                    self.step(core_glue::frame(stream, body));
                }
                // What there is to answer is queued now. Until enough of it
                // has left, the stream reports nothing more.
                if let Some((_, handle)) = self.streams.get(&stream) {
                    handle.handled();
                }
            }
            LinkEvent::StreamClosed { stream } => {
                if self.streams.remove(&stream).is_some() {
                    self.step(core_glue::stream_closed(stream));
                }
            }
        }
    }

    fn dialled(&mut self, peer: NodeId, attempt: u64, connection: Option<Connection>) {
        let awaited = self
            .dials
            .get(&peer)
            .is_some_and(|dial| dial.attempt == attempt);
        if !awaited {
            if let Some(connection) = connection {
                close_now(&connection, CloseCode::Collision);
            }
            return;
        }
        self.dials.remove(&peer);
        let parked = self.parked.remove(&peer).map(|parked| parked.connection);
        match (connection, parked) {
            (Some(connection), parked) => {
                if let Some(parked) = parked {
                    close_now(&parked, CloseCode::Collision);
                }
                self.take_connection(peer, connection, true);
            }
            (None, Some(parked)) => self.take_connection(peer, parked, false),
            (None, None) => {
                let fields = [("peer", Field::Node(peer))];
                self.logger.write(Level::Info, "connect_failed", &fields);
                self.step(core_glue::connect_failed(peer));
            }
        }
    }

    fn accepted(&mut self, generation: u64, connection: Connection) {
        let open = self
            .transport
            .as_ref()
            .is_some_and(|transport| transport.generation() == generation);
        if !open {
            close_now(&connection, CloseCode::NotWanted);
            return;
        }
        let peer = address::node_of(&connection.remote_id());
        if self.is_full(&peer) {
            let fields = [("peer", Field::Node(peer))];
            self.logger.write(Level::Warning, "too_many", &fields);
            close_now(&connection, CloseCode::Busy);
            return;
        }
        if self.dials.contains_key(&peer) {
            if self.node.id() < peer {
                let since = Instant::now();
                let parked = Parked { connection, since };
                if let Some(older) = self.parked.insert(peer, parked) {
                    close_now(&older.connection, CloseCode::Replaced);
                }
                return;
            }
            self.end_dial(&peer);
        }
        self.take_connection(peer, connection, false);
    }

    /// Whether there is no room for a connection this node did not make.
    fn is_full(&mut self, peer: &NodeId) -> bool {
        while self.link_tasks.try_join_next().is_some() {}
        if self.links.contains_key(peer) || self.parked.contains_key(peer) {
            // It takes the place of the one there is.
            return false;
        }
        let state = self.node.state();
        let limit = state.settings.max_peers as usize + PAIRING_ALLOWANCE;
        if self.link_tasks.len() + self.parked.len() >= limit {
            return true;
        }
        let strangers = self
            .links
            .keys()
            .filter(|node| state.trust.active(node).is_none())
            .count();
        state.trust.active(peer).is_none() && strangers >= PAIRING_ALLOWANCE
    }

    /// Makes a connection the one with its node, if it is to be.
    fn take_connection(&mut self, peer: NodeId, connection: Connection, dialled_here: bool) {
        if let Some(existing) = self.links.get(&peer) {
            let alive = existing.connection.close_reason().is_none();
            let keep = address::keep(
                &self.node.id(),
                &peer,
                existing.dialled_here,
                existing.since.elapsed(),
                dialled_here,
            );
            if alive && keep == Keep::Existing {
                close_now(&connection, CloseCode::Collision);
                return;
            }
            let code = if existing.dialled_here == dialled_here {
                CloseCode::Replaced
            } else {
                CloseCode::Collision
            };
            self.drop_link(&peer, code, false);
            self.step(core_glue::disconnected(peer));
        }
        let number = self.next_number();
        let path = path_kind(&connection);
        let (handle, task) = link(
            LinkRef { peer, number },
            connection.clone(),
            Arc::clone(&self.counters),
            self.events.clone(),
        );
        self.link_tasks.spawn(task);
        self.links.insert(
            peer,
            Link {
                number,
                handle,
                connection,
                dialled_here,
                path,
                since: Instant::now(),
                since_ms: now_ms(),
            },
        );
        let fields = [
            ("peer", Field::Node(peer)),
            ("dialled_here", Field::Flag(dialled_here)),
            ("path", Field::Text(path_name(path))),
        ];
        self.logger.write(Level::Info, "connected", &fields);
        self.publish(&notices::about("connected", &peer));
        self.step(core_glue::connected(peer, path));
    }

    // ----- Requests ------------------------------------------------------

    /// Answers a program. If it asked the daemon to stop, returns what ends
    /// when the answer is written.
    async fn answer(&mut self, request: Request) -> Option<oneshot::Receiver<()>> {
        let Request { call, reply } = request;
        let answer = match call {
            Call::Shutdown(_) => {
                let (written, wait) = oneshot::channel();
                let _ = reply.send(Ok(Reply::Farewell(written)));
                return Some(wait);
            }
            Call::Subscribe(_) => self.subscribe(),
            // Looks at every blob, so it is not done here.
            Call::Hosting(_) => {
                self.report_store(reply, true);
                return None;
            }
            Call::Store(_) => {
                self.report_store(reply, false);
                return None;
            }
            Call::HostingSet(parameters) => match self.set_hosting(parameters) {
                Ok(()) => {
                    self.report_store(reply, true);
                    return None;
                }
                Err(failure) => Err(failure),
            },
            Call::Status(_) => result(&self.status()),
            Call::Enable(_) => self.switch(true).await,
            Call::Disable(_) => self.switch(false).await,
            Call::Invite(parameters) => self.invite(parameters),
            Call::Join(parameters) => self.join(&parameters),
            Call::Pairings(_) => result(&self.pairings()),
            Call::Confirm(parameters) => self.confirm(&parameters.node),
            Call::Reject(parameters) => self.reject(&parameters.node),
            Call::Peers(_) => result(&self.peers()),
            Call::PeerSet(parameters) => self.set_peer(parameters),
            Call::SiteCreate(parameters) => self.create_site(parameters),
            Call::SitePublish(parameters) => self.publish_site(parameters),
            Call::SiteList(_) => self.list_sites(),
            Call::SiteStatus(parameters) => block_in_place(|| self.site_status(&parameters.site)),
            Call::SiteReplicate(parameters) => self.replicate_site(&parameters),
            Call::SiteFetch(parameters) => self.fetch_site(&parameters),
            Call::SiteUnpin(parameters) => block_in_place(|| self.unpin_site(&parameters)),
            Call::SiteWithdraw(parameters) => self.withdraw_site(&parameters.site),
            Call::SiteExport(parameters) => self.export_site(&parameters),
            Call::SiteImport(parameters) => self.import_site(&parameters),
            Call::SiteShare(parameters) => self.share_site(&parameters),
            Call::SiteUnshare(parameters) => self.unshare_site(&parameters),
            Call::SiteRotate(parameters) => block_in_place(|| self.rotate_site(&parameters.site)),
            Call::SiteReseal(parameters) => self.reseal_site(parameters),
            Call::SiteOpen(parameters) => block_in_place(|| self.open_site(&parameters)),
            Call::SiteReadKey(parameters) => block_in_place(|| self.show_key(&parameters.site)),
            Call::SiteReadKeyTake(parameters) => self.take_key(parameters),
            Call::Settings(_) => result(&self.settings(None)),
            Call::SettingsSet(parameters) => self.set_settings(parameters),
            Call::Operations(_) => result(&control::Operations {
                operations: self.operations.list(None, self.blobs.stored_by_node()),
            }),
            Call::NamesStatus(_) => return self.ask_names(Ask::Status, reply),
            Call::NamesResolve(parameters) => {
                return self.ask_names(Ask::Resolve(parameters), reply);
            }
            Call::NamesShow(parameters) => return self.ask_names(Ask::Show(parameters), reply),
            Call::NamesHistory(parameters) => {
                return self.ask_names(Ask::History(parameters), reply);
            }
            Call::NamesSubmit(parameters) => return self.ask_names(Ask::Submit(parameters), reply),
            Call::NamesWait(parameters) => return self.ask_names(Ask::Wait(parameters), reply),
            Call::NamesTracked(_) => return self.ask_names(Ask::Tracked, reply),
            Call::NamesOffers(parameters) => return self.ask_names(Ask::Offers(parameters), reply),
            Call::NamesState(parameters) => return self.ask_names(Ask::State(parameters), reply),
            Call::NamesContacts(_) => return self.ask_names(Ask::Contacts, reply),
            Call::NamesContactAdd(parameters) => {
                return self.ask_names(Ask::ContactAdd(parameters), reply);
            }
            Call::NamesContactRemove(parameters) => {
                return self.ask_names(Ask::ContactRemove(parameters), reply);
            }
            Call::Revoke(parameters) => self.revoke(&parameters.node),
            Call::Send(parameters) => self.send(parameters),
            Call::Mailbox(parameters) => self.read_mailbox(parameters),
        };
        let _ = reply.send(answer);
        None
    }

    /// Hands a question about names on. The answer comes from the other task,
    /// so there is never anything to wait for here.
    fn ask_names(&self, ask: Ask, reply: Answer) -> Option<oneshot::Receiver<()>> {
        match &self.names {
            Some(names) => names.ask(ask, reply),
            None => {
                let _ = reply.send(Err(ShellCode::NamesOff.into()));
            }
        }
        None
    }

    fn subscribe(&mut self) -> Result<Reply, Failure> {
        self.subscribers
            .retain(|subscriber| !subscriber.is_closed());
        if self.subscribers.len() >= MAX_SUBSCRIBERS {
            return Err(Failure::new(
                ShellCode::RequestInvalid,
                "there are too many subscribers",
            ));
        }
        let (sender, receiver) = mpsc::channel(SUBSCRIBER_QUEUE);
        self.subscribers.push(sender);
        Ok(Reply::Events(receiver))
    }

    /// Does what a program asked for, and tells whether the node refused it or
    /// it could not be saved.
    fn command(&mut self, event: Event) -> Result<Option<Ticket>, Failure> {
        let outcome = self.step(event);
        if let Some(code) = outcome.refused {
            return Err(code.into());
        }
        match outcome.unsaved {
            Some(failure) => Err(not_saved(failure)),
            None => Ok(outcome.ticket),
        }
    }

    async fn switch(&mut self, enabled: bool) -> Result<Reply, Failure> {
        let done = self.command(core_glue::set_enabled(enabled));
        if !enabled {
            // The node ends both without a word.
            self.joining.clear();
            self.waiting.clear();
            for (_, site) in self.operations.all_running(Work::Fetch) {
                if let Some(site) = site {
                    self.fetch_ended(&site, Err(NetworkCode::NodeDisabled.into()));
                }
            }
        }
        // Also if it could not be saved: what is in memory counts.
        self.apply_transport().await?;
        done?;
        let settings = &self.node.state().settings;
        result(&control::Participation {
            enabled: settings.enabled,
            listen: settings.listen,
            listening: self.listening(),
        })
    }

    /// Whether other nodes can be reached, or the reason why not.
    fn check_reachable(&self) -> Result<(), Failure> {
        self.check_enabled()?;
        if self.transport.is_some() {
            return Ok(());
        }
        Err(self
            .bind_failure
            .clone()
            .unwrap_or_else(|| Failure::new(ShellCode::NotListening, "listen is false")))
    }

    fn check_enabled(&self) -> Result<(), Failure> {
        if self.node.state().settings.enabled {
            Ok(())
        } else {
            Err(NetworkCode::NodeDisabled.into())
        }
    }

    fn invite(&mut self, parameters: control::Invite) -> Result<Reply, Failure> {
        self.check_reachable()?;
        let minutes = parameters.minutes.unwrap_or(DEFAULT_MINUTES);
        if minutes == 0 || minutes > MAX_MINUTES {
            return Err(Failure::new(
                ShellCode::RequestInvalid,
                "an invitation is open for 1 to 1440 minutes",
            ));
        }
        let secret: [u8; 16] = core_glue::random_bytes(&self.random)?;
        let event = core_glue::create_invitation(
            secret,
            parameters.role,
            parameters.label,
            parameters.confirm,
            u64::from(minutes),
        );
        let ticket = self
            .command(event)?
            .ok_or_else(|| Failure::new(ShellCode::Internal, "the node returned no ticket"))?;
        result(&control::Invitation {
            ticket: ticket.to_text()?,
            expires_at: ticket.expires_at,
            addresses: ticket.hints.len() as u64,
        })
    }

    fn join(&mut self, parameters: &control::Join) -> Result<Reply, Failure> {
        self.check_reachable()?;
        let ticket = Ticket::parse(parameters.ticket.trim())?;
        let node = ticket.inviter;
        // Before the node may say that it waits.
        let first = self.joining.insert(node);
        let joined = self.command(core_glue::join(ticket, parameters.role));
        if joined.is_err() && first {
            self.joining.remove(&node);
        }
        joined?;
        result(&control::Joining { node })
    }

    fn pairings(&self) -> control::Pairings {
        let pairings = self
            .waiting
            .iter()
            .map(|(node, waiting)| control::Pairing {
                node: *node,
                fingerprint: node.fingerprint(),
                label: waiting.label.clone(),
                role: waiting.role,
                short_code: waiting.short_code.clone(),
                age: waiting.since.elapsed().as_secs(),
                confirm_here: waiting.here,
                confirmed: waiting.confirmed,
            })
            .collect();
        control::Pairings { pairings }
    }

    fn confirm(&mut self, node: &str) -> Result<Reply, Failure> {
        self.check_enabled()?;
        let peer = node.parse::<NodeId>()?;
        self.command(core_glue::confirm_pairing(peer))?;
        if let Some(waiting) = self.waiting.get_mut(&peer) {
            // It goes on when the other node comes back.
            waiting.confirmed = true;
        } else if self.node.state().trust.active(&peer).is_none() {
            // The node ended it instead, because the time was over.
            return Err(NetworkCode::PairingUnconfirmed.into());
        }
        result(&control::Nothing {})
    }

    fn reject(&mut self, node: &str) -> Result<Reply, Failure> {
        self.check_enabled()?;
        let peer = node.parse::<NodeId>()?;
        self.command(core_glue::reject_pairing(peer))?;
        result(&control::Nothing {})
    }

    fn set_peer(&mut self, parameters: control::PeerSet) -> Result<Reply, Failure> {
        let peer = parameters.node.parse::<NodeId>()?;
        let entry = self.node.state().trust.active(&peer);
        let (abilities, domain) = match entry {
            Some(entry) => (entry.abilities.clone(), entry.domain.clone()),
            None => return Err(NetworkCode::PeerUnknown.into()),
        };
        let abilities: Vec<Ability> = parameters.abilities.unwrap_or(abilities);
        let domain = match parameters.domain {
            Some(domain) => Some(domain).filter(|domain| !domain.is_empty()),
            None => domain,
        };
        self.command(core_glue::set_peer(peer, abilities, domain))?;
        let entry = self.node.state().trust.active(&peer);
        let entry = entry.ok_or_else(|| Failure::from(NetworkCode::PeerUnknown))?;
        result(&self.describe_peer(entry))
    }

    // ----- Sites ---------------------------------------------------------

    fn set_hosting(&mut self, parameters: control::HostingSet) -> Result<(), Failure> {
        let settings = &self.node.state().settings;
        let event = core_glue::set_hosting(
            parameters.enabled.unwrap_or(settings.hosting_enabled),
            parameters
                .quota_bytes
                .unwrap_or(settings.hosting_quota_bytes),
            parameters
                .per_peer_bytes
                .unwrap_or(settings.hosting_quota_per_peer_bytes),
        );
        self.command(event)?;
        Ok(())
    }

    /// Answers with what is stored, or with the part of it that is about
    /// hosting, from a thread that can take its time.
    fn report_store(&self, reply: oneshot::Sender<Result<Reply, Failure>>, hosting: bool) {
        let state = self.node.state();
        let (book, pins) = (state.sites.clone(), state.pins.clone());
        let settings = state.settings.clone();
        let store = self.blobs.for_node();
        spawn_blocking(move || {
            let answer = if hosting {
                sites::hosted_bytes(&store, &pins)
                    .map_err(Failure::from)
                    .and_then(|used_bytes| {
                        let kept = |pin: &Pin| matches!(pin.reason, PinReason::Hosted { .. });
                        result(&control::Hosting {
                            enabled: settings.hosting_enabled,
                            quota_bytes: settings.hosting_quota_bytes,
                            per_peer_bytes: settings.hosting_quota_per_peer_bytes,
                            used_bytes,
                            sites: sites::describe_pins(&book, &pins, kept),
                        })
                    })
            } else {
                sites::describe_store(&store, &book, &pins)
                    .map_err(Failure::from)
                    .and_then(|store| result(&store))
            };
            let _ = reply.send(answer);
        });
    }

    /// Creates the key of a site and writes its name to the disk. That a site is
    /// sealed is written down beside its key before there is one, in the file of
    /// the key, and in the state of the node after it.
    fn create_site(&mut self, parameters: control::SiteCreate) -> Result<Reply, Failure> {
        let mut seed: [u8; 32] = core_glue::random_bytes(&self.random)?;
        let secret = if parameters.sealed {
            SiteSecret::of_sealed_site(seed)
        } else {
            SiteSecret::from_seed(seed)
        };
        core_glue::wipe(&mut seed);
        let site = secret.site_id();
        let title = clean_title(parameters.title.as_deref().unwrap_or_default());
        // The site book is not the place for the title of a sealed site.
        let noted = if parameters.sealed { "" } else { &title };
        // Checks the name, before there is a key without one.
        self.notes
            .add(&self.node.state().sites, site, noted, &parameters.name)?;
        let state_dir = &self.config.state_dir;
        let written = if parameters.sealed {
            Mark::new(site, &title, None).save(state_dir)
        } else {
            Ok(())
        };
        let path = site_key_path(state_dir, &site);
        let written = written.and_then(|()| write_new_site_key(&path, &secret));
        if let Err(error) = written {
            // Without a key the mark is of no use.
            let _ = Mark::remove(state_dir, &site);
            self.notes.remove(&site);
            return Err(error.into());
        }
        self.save(StateFile::Sites).map_err(not_saved)?;
        if parameters.sealed {
            let random = core_glue::seal_random(&self.random)?;
            self.command(core_glue::create_sealed(site, random))?;
        }
        result(&control::SiteCreated {
            site,
            name: parameters.name,
        })
    }

    fn check_work(&self) -> Result<(), Failure> {
        if self.operations.count_work() < sites::MAX_WORK {
            return Ok(());
        }
        Err(Failure::new(
            ShellCode::Busy,
            "too many directories are being worked on",
        ))
    }

    /// Does something with files in a thread of its own. The daemon is told
    /// when it is done, also if it panics.
    fn spawn_work(
        &self,
        operation: u64,
        work: impl FnOnce() -> Result<sites::Outcome, Failure> + Send + 'static,
    ) {
        let results = self.work.clone();
        tokio::spawn(async move {
            let result = spawn_blocking(work)
                .await
                .unwrap_or_else(|error| Err(Failure::new(ShellCode::Internal, error)));
            let _ = results.send(Finished { operation, result });
        });
    }

    fn operation(&self, id: u64) -> Result<Reply, Failure> {
        let operation = self.operations.get(id, self.blobs.stored_by_node());
        result(&operation.ok_or_else(|| Failure::new(ShellCode::Internal, "it is forgotten"))?)
    }

    fn publish_site(&mut self, parameters: control::SitePublish) -> Result<Reply, Failure> {
        self.check_enabled()?;
        let source = sites::absolute(&parameters.directory)?;
        let site = self.book().resolve(&parameters.site)?;
        // Only to see that there is one, before the work is done.
        sites::key_of(&self.config.state_dir, &site)?;
        if self.operations.running(Work::Publish, &site).is_some() {
            return Err(Failure::new(
                ShellCode::Busy,
                "this site is being published already",
            ));
        }
        self.check_work()?;
        // Before anything of an open site is stored: what is stored that way can
        // be read by everybody.
        if sealed::is_sealed(self.node.state(), &self.config.state_dir, &site)? {
            return self.publish_sealed(site, parameters.directory, parameters.title);
        }
        let meter = Arc::new(sites::Meter::default());
        let numbers = Source::Meter(Arc::clone(&meter));
        let id = self.operations.begin(Work::Publish, Some(site), numbers);
        let state_dir = self.config.state_dir.clone();
        let (mut store, hold) = self.blobs.for_work();
        let title = parameters.title;
        self.spawn_work(id, move || {
            let root = sites::publish_files(&source, &state_dir, &mut store, &meter)?;
            Ok(sites::Outcome::Stored {
                site,
                root,
                title,
                hold,
            })
        });
        self.operation(id)
    }

    fn export_site(&mut self, parameters: &control::SiteExport) -> Result<Reply, Failure> {
        let target = sites::absolute(&parameters.directory)?;
        let book = self.book().into_owned();
        let site = book.resolve(&parameters.site)?;
        self.check_work()?;
        let id = self
            .operations
            .begin(Work::Export, Some(site), Source::Nothing);
        let (store, _) = self.blobs.for_work();
        self.spawn_work(id, move || {
            let record = sites::export(&store, &book, &site, &target)?;
            Ok(sites::Outcome::Exported(record))
        });
        self.operation(id)
    }

    fn import_site(&mut self, parameters: &control::SiteImport) -> Result<Reply, Failure> {
        let source = sites::absolute(&parameters.directory)?;
        self.check_importable()?;
        self.check_work()?;
        let id = self.operations.begin(Work::Import, None, Source::Nothing);
        let state = self.node.state();
        let known = sites::Known {
            book: state.sites.clone(),
            pins: state.pins.clone(),
            keys: state.sealed_keys.clone(),
        };
        let replace_readable = parameters.replace_readable;
        let (mut store, hold) = self.blobs.for_work();
        self.spawn_work(id, move || {
            let now = now_ms() / 1000;
            let package = sites::import(&source, &mut store, known, replace_readable, now)?;
            Ok(sites::Outcome::Imported {
                package,
                replace_readable,
                hold,
            })
        });
        self.operation(id)
    }

    /// See [`Daemon::take_package`].
    fn check_importable(&self) -> Result<(), Failure> {
        let pairing = !self.joining.is_empty() || !self.waiting.is_empty();
        if pairing || !self.operations.all_running(Work::Fetch).is_empty() {
            return Err(Failure::new(
                ShellCode::Busy,
                "a site cannot be imported while a pairing waits or a site is being fetched",
            ));
        }
        Ok(())
    }

    /// Work on files has ended. What is held is let go at the end of this,
    /// when the node has pinned it or it is of no use.
    fn finished(&mut self, finished: Finished) {
        let Finished { operation, result } = finished;
        let (site, result) = match result {
            Ok(sites::Outcome::Stored {
                site,
                root,
                title,
                hold,
            }) => {
                let result = self.sign(site, root, title);
                drop(hold);
                (Some(site), result)
            }
            Ok(sites::Outcome::Sealed {
                job,
                generation,
                content,
                hold,
            }) => {
                let site = job.site;
                let result = self.sign_sealed(operation, job, &generation, &content);
                drop(hold);
                match result {
                    // It goes on.
                    Ok(None) => return,
                    Ok(Some(version)) => (Some(site), Ok(version)),
                    Err(failure) => (Some(site), Err(failure)),
                }
            }
            Ok(sites::Outcome::Exported(record) | sites::Outcome::Opened(record)) => {
                (Some(record.site), Ok(record.seq))
            }
            Ok(sites::Outcome::Imported {
                package,
                replace_readable,
                hold,
            }) => {
                let site = package.record.site;
                let result = self.take_package(&package, replace_readable);
                drop(hold);
                (Some(site), result)
            }
            Err(failure) => (None, Err(failure)),
        };
        self.end_operation(operation, site, result);
    }

    /// Signs the next version of a site and hands it to the node. Returns its
    /// number.
    fn sign(
        &mut self,
        site: SiteId,
        root: ContentId,
        title: Option<String>,
    ) -> Result<u64, Failure> {
        let secret = sites::key_of(&self.config.state_dir, &site)?;
        let title = title.unwrap_or_else(|| sites::present_title(&self.book(), &site));
        let newest = self.node.state().sites.newest(&site);
        let previous = newest.map(|(_, envelope)| envelope);
        let (envelope, record) = sign_version(&secret, previous, root, &title, now_ms() / 1000)?;
        self.command(core_glue::published_site(envelope))?;
        Ok(record.seq)
    }

    /// Takes a site over whose blobs are stored.
    ///
    /// The core has no command for that, and nothing but the node itself can
    /// change its state. So the site is added to a copy of the state, that is
    /// written to the disk, and a new node goes on with it, as after a restart
    /// of the daemon. The connections are closed for that and made again.
    /// Pairings and fetches that are under way would be lost, so there must be
    /// none.
    fn take_package(&mut self, package: &Package, replace_readable: bool) -> Result<u64, Failure> {
        self.check_importable()?;
        let now = now_ms() / 1000;
        let record = &package.record;
        if !replace_readable {
            // Once more: a version or a key may have come meanwhile.
            let state = self.node.state();
            let kept = (&state.sites, &state.pins, &state.sealed_keys);
            let store = self.node.store();
            check_readable(store, store, kept, record)?;
        }
        let mut state = self.node.state().clone();
        state.sites = self.book().into_owned();
        state.sites.insert_chain(&package.chain, now)?;
        state.pins.replace(Pin {
            root: record.root,
            reason: PinReason::Fetched { site: record.site },
            since: now,
            sealed: record.sealed.is_some(),
        });
        let identity = core_glue::load_identity(&self.config.state_dir)?;
        // In this order, as the core does it: a pin without a record would be
        // worth less than a record without a pin.
        state.save(StateFile::Sites, &self.config.state_dir)?;
        state.save(StateFile::Pins, &self.config.state_dir)?;
        self.drop_all_links(CloseCode::NotWanted);
        self.notes = Notes::default();
        self.node = core_glue::new_node(
            identity.node,
            &self.config.label,
            state,
            Box::new(self.blobs.for_node()),
        );
        // What the old node could not save is in the new one as well.
        for file in self.unsaved.clone() {
            let _ = self.save(file);
        }
        let _ = self.save(StateFile::Pins);
        if let Some(transport) = &self.transport {
            let hints = transport.hints();
            self.set_addresses(hints);
        }
        Ok(record.seq)
    }

    fn end_operation(&mut self, id: u64, site: Option<SiteId>, result: Result<u64, Failure>) {
        let stored = self.blobs.stored_by_node();
        let Some(operation) = self.operations.end(id, site, result, stored) else {
            return;
        };
        let level = if operation.code.is_some() {
            Level::Warning
        } else {
            Level::Info
        };
        let fields = [
            ("operation", Field::Number(id)),
            (
                "code",
                Field::Text(operation.code.as_deref().unwrap_or("-")),
            ),
        ];
        self.logger.write(level, "operation_ended", &fields);
        if let Ok(data) = control::to_value(&operation) {
            let event = "operation";
            self.publish(&Published { event, data });
        }
    }

    fn fetch_ended(&mut self, site: &SiteId, result: Result<u64, Failure>) {
        if let Some(id) = self.operations.running(Work::Fetch, site) {
            self.end_operation(id, Some(*site), result);
        }
    }

    fn fetch_site(&mut self, parameters: &control::SiteFetch) -> Result<Reply, Failure> {
        self.check_reachable()?;
        let site = self.book().resolve(&parameters.site)?;
        let from = match &parameters.from {
            Some(node) => Some(node.parse::<NodeId>()?),
            None => None,
        };
        // Asked for again, the node begins again, and so it is still the same
        // operation.
        let running = self.operations.running(Work::Fetch, &site);
        let id = running.unwrap_or_else(|| {
            let before = Source::Stored(self.blobs.stored_by_node());
            self.operations.begin(Work::Fetch, Some(site), before)
        });
        if let Err(failure) = self.command(core_glue::fetch_site(site, from)) {
            if running.is_none() {
                self.operations.cancel(id);
            }
            return Err(failure);
        }
        self.operation(id)
    }

    fn unpin_site(&mut self, parameters: &control::SiteUnpin) -> Result<Reply, Failure> {
        let site = self.book().resolve(&parameters.site)?;
        // The keys of a site that is published here stay.
        let published = self.node.state().sealed_sites.get(&site).is_some();
        if !parameters.confirm && !published && self.node.reads_kept(&site) {
            return Err(Failure::unconfirmed(sealed::KEYS_UNPINNED));
        }
        self.command(core_glue::unpin_site(site))?;
        result(&control::Nothing {})
    }

    fn withdraw_site(&mut self, site: &str) -> Result<Reply, Failure> {
        self.check_enabled()?;
        let site = self.book().resolve(site)?;
        let secret = sites::key_of(&self.config.state_dir, &site)?;
        let newest = self.node.state().sites.newest(&site);
        let Some(last) = newest.map(|(record, _)| record.seq) else {
            return Err(NetworkCode::SiteUnknown.into());
        };
        let withdrawal = SiteWithdrawal::sign(&secret, last, now_ms() / 1000)?;
        self.command(core_glue::withdraw_site(withdrawal))?;
        result(&control::Nothing {})
    }

    fn replicate_site(&mut self, parameters: &control::SiteReplicate) -> Result<Reply, Failure> {
        self.check_enabled()?;
        let site = self.book().resolve(&parameters.site)?;
        self.command(core_glue::set_replication(site, parameters.copies))?;
        let replication = block_in_place(|| self.replication(&site));
        // Zero copies are a goal like any other.
        result(&replication.unwrap_or(control::Replication {
            asked: parameters.copies,
            answered: 0,
            own_copy: true,
        }))
    }

    fn replication(&self, site: &SiteId) -> Option<control::Replication> {
        let report = self.node.replication(site, now_ms() / 1000)?;
        Some(control::Replication {
            asked: report.asked,
            answered: report.answered,
            own_copy: report.own_copy,
        })
    }

    fn list_sites(&self) -> Result<Reply, Failure> {
        let sealed = self.sealed_sites.borrow();
        let directory = &self.config.state_dir;
        result(&sites::describe_all(&self.book(), &sealed, directory))
    }

    fn site_status(&self, site: &str) -> Result<Reply, Failure> {
        let book = self.book();
        let site = book.resolve(site)?;
        let stored = self.blobs.stored_by_node();
        let operations = self.operations.list(Some(&site), stored);
        if operations.is_empty() && book.sites().all(|known| known != site) {
            return Err(NetworkCode::SiteUnknown.into());
        }
        let mut described = {
            let sealed = self.sealed_sites.borrow();
            sites::describe(&book, &sealed, site, &self.config.state_dir)
        };
        let sealed = if described.sealed {
            let (status, title) = self.sealed_status(&site);
            if let Some(title) = title.filter(|_| described.title.is_empty()) {
                described.title = title;
            }
            Some(status)
        } else {
            None
        };
        let (complete, stored_bytes) = match book.newest(&site) {
            Some((record, _)) => {
                let walk = Walk::of_version(self.node.store(), record)?;
                let missing = walk.first_missing(self.node.store());
                (missing.is_none(), walk.size(self.node.store()))
            }
            None => (false, 0),
        };
        let pins = &self.node.state().pins;
        result(&control::SiteStatus {
            history: book.history(&site).len() as u64,
            pins: sites::describe_pins(&book, pins, |pin| pin.reason.site() == site),
            replication: self.replication(&site),
            site: described,
            complete,
            stored_bytes,
            operations,
            sealed,
        })
    }

    // ----- Sealed sites ---------------------------------------------------

    /// Makes sure that there is a read key for the next version of a site and
    /// that it is on the disk. **Nothing is sealed and nothing is signed before
    /// this has succeeded.** Returns what the keys of the chunks are made with.
    fn prepare_sealed(&mut self, site: SiteId) -> Result<Generation, Failure> {
        let random = core_glue::seal_random(&self.random)?;
        let outcome = self.step(core_glue::prepare_sealed(site, random));
        if let Some(code) = outcome.refused {
            return Err(code.into());
        }
        // Not only what this step has changed: the node says once that a key is
        // to be written, and an earlier attempt may have failed.
        for file in [StateFile::SealedKeys, StateFile::SealedSites] {
            if self.unsaved.contains(&file) {
                self.save(file).map_err(sealed::nothing_published)?;
            }
        }
        let entry = self.node.state().sealed_sites.get(&site);
        entry
            .map(|entry| entry.generation().clone())
            .ok_or_else(|| sealed::not_sealed(&site))
    }

    /// Seals a directory as the next version of a site, in a thread. The
    /// version is signed in [`Daemon::sign_sealed`].
    fn publish_sealed(
        &mut self,
        site: SiteId,
        directory: String,
        title: Option<String>,
    ) -> Result<Reply, Failure> {
        let state = self.node.state();
        let is_new = state.sites.newest(&site).is_none();
        if is_new && state.sealed_sites.get(&site).is_none() {
            // The state of the node was lost before the first version, or the key
            // was brought here. It still says what the site is.
            let random = core_glue::seal_random(&self.random)?;
            self.command(core_glue::create_sealed(site, random))
                .map_err(sealed::nothing_published)?;
        }
        let title = match title {
            Some(title) => clean_title(&title),
            None => self.sealed_title(&site)?,
        };
        let generation = self.prepare_sealed(site)?;
        let meter = Arc::new(sites::Meter::default());
        let numbers = Source::Meter(Arc::clone(&meter));
        let id = self.operations.begin(Work::Publish, Some(site), numbers);
        let job = Sealing {
            site,
            directory,
            title,
            meter,
        };
        self.seal(id, job, generation);
        self.operation(id)
    }

    /// The title of the next version of a sealed site of this computer.
    fn sealed_title(&self, site: &SiteId) -> Result<String, Failure> {
        if let Some(mark) = Mark::load(&self.config.state_dir, site)? {
            return Ok(mark.title);
        }
        // The key of the site was brought here without the mark.
        match block_in_place(|| self.node.sealed_version(site)) {
            Ok((_, version)) => Ok(version.title().to_owned()),
            Err(_) => Err(Failure::new(
                ShellCode::RequestInvalid,
                "the title the site had is not known here; say which one it is to have",
            )),
        }
    }

    fn seal(&self, id: u64, job: Sealing, generation: Generation) {
        let state_dir = self.config.state_dir.clone();
        let (mut store, hold) = self.blobs.for_work();
        self.spawn_work(id, move || {
            let secret = sites::key_of(&state_dir, &job.site)?;
            let builder = SealedBuilder::new(&secret, &generation);
            let source = PathBuf::from(&job.directory);
            let content = sites::seal_files(&source, &state_dir, builder, &mut store, &job.meter)?;
            Ok(sites::Outcome::Sealed {
                job,
                generation,
                content,
                hold,
            })
        });
    }

    /// Signs what was sealed as the next version. Returns its number, or `None`
    /// if everything has to be sealed again, because the person has asked for
    /// other keys meanwhile.
    fn sign_sealed(
        &mut self,
        operation: u64,
        job: Sealing,
        generation: &Generation,
        content: &SealedContent,
    ) -> Result<Option<u64>, Failure> {
        // A new epoch may be due since the work began.
        let present = self.prepare_sealed(job.site)?;
        if present != *generation {
            job.meter.reset();
            self.seal(operation, job, present);
            return Ok(None);
        }
        Mark::new(job.site, &job.title, Some(&job.directory)).save(&self.config.state_dir)?;
        let record = self.publish_content(job.site, content, &job.title)?;
        Ok(Some(record.seq))
    }

    /// Signs and publishes sealed files that are stored. Called only after
    /// [`Daemon::prepare_sealed`].
    fn publish_content(
        &mut self,
        site: SiteId,
        content: &SealedContent,
        title: &str,
    ) -> Result<SiteRecord, Failure> {
        let secret = sites::key_of(&self.config.state_dir, &site)?;
        // Signing stores the head and the root.
        let (mut store, hold) = self.blobs.for_work();
        let state = self.node.state();
        let newest = state.sites.newest(&site);
        let (envelope, record) = sign_sealed_version(
            &mut store,
            &secret,
            &state.sealed_sites,
            &state.sealed_keys,
            newest.map(|(_, envelope)| envelope),
            content,
            title,
            now_ms() / 1000,
        )?;
        self.command(core_glue::published_site(envelope))?;
        drop(hold);
        Ok(record)
    }

    /// A sealed site that is published here.
    fn own_sealed_site(&self, site: &str) -> Result<SiteId, Failure> {
        let site = self.book().resolve(site)?;
        let state_dir = &self.config.state_dir;
        sites::key_of(state_dir, &site)?;
        if sealed::is_sealed(self.node.state(), state_dir, &site)? {
            Ok(site)
        } else {
            Err(sealed::not_sealed(&site))
        }
    }

    fn can_fetch(&self, node: &NodeId) -> bool {
        let trust = &self.node.state().trust;
        trust.allows(node, Ability::BlobFetch, now_ms() / 1000)
    }

    fn share_site(&mut self, parameters: &control::SiteShare) -> Result<Reply, Failure> {
        let site = self.own_sealed_site(&parameters.site)?;
        let node = parameters.node.parse::<NodeId>()?;
        self.command(core_glue::share_sealed(site, node))?;
        result(&control::SiteShared {
            site,
            node,
            can_fetch: self.can_fetch(&node),
        })
    }

    fn unshare_site(&mut self, parameters: &control::SiteUnshare) -> Result<Reply, Failure> {
        let site = self.own_sealed_site(&parameters.site)?;
        let node = parameters.node.parse::<NodeId>()?;
        let state = self.node.state();
        let entry = state.sealed_sites.get(&site);
        if entry.is_none_or(|entry| !entry.is_reader(&node)) {
            return Err(NetworkError::new(
                NetworkCode::PeerUnknown,
                format!("{node} is not a reader of this site"),
            )
            .into());
        }
        let mut consequences = sealed::READER_REMOVED.to_owned();
        if state.trust.reads_sealed(&node) {
            consequences.push('\n');
            consequences.push_str(sealed::STILL_A_READER);
        }
        if !parameters.confirm {
            return Err(Failure::unconfirmed(&consequences));
        }
        self.command(core_glue::unshare_sealed(site, node))?;
        result(&control::SiteUnshared {
            site,
            node,
            consequences,
        })
    }

    /// Publishes what a site has now once more, under a new read key. Nothing
    /// is sealed again but the head, so this is done at once.
    fn rotate_site(&mut self, site: &str) -> Result<Reply, Failure> {
        self.check_enabled()?;
        let site = self.own_sealed_site(site)?;
        let (record, version) = self.node.sealed_version(&site)?;
        let newest = self.node.state().sites.current(&site);
        if newest.is_none_or(|(newest, _)| newest.root != record.root) {
            return Err(NetworkError::new(
                NetworkCode::SiteUnknown,
                "the newest version is withdrawn or not here; publish the site from its files",
            )
            .into());
        }
        self.command(core_glue::rotate_sealed(site))?;
        self.prepare_sealed(site)?;
        let record = self
            .publish_content(site, version.content(), version.title())
            .map_err(|mut failure| {
                if failure.code == NetworkCode::SealFormInvalid.as_str() {
                    failure.message.push_str(
                        " Everything is to be sealed again. Publish the site from its files.",
                    );
                }
                failure
            })?;
        result(&control::SiteRotated {
            site,
            version: record.seq,
            epoch: record.sealed.map_or(0, |sealed| sealed.epoch),
        })
    }

    /// Gives every chunk of a site another key, which needs its files.
    fn reseal_site(&mut self, parameters: control::SiteReseal) -> Result<Reply, Failure> {
        self.check_enabled()?;
        let site = self.own_sealed_site(&parameters.site)?;
        if let Some(running) = self.operations.running(Work::Publish, &site) {
            if parameters.directory.is_some() {
                return Err(Failure::new(
                    ShellCode::Busy,
                    "this site is being published already",
                ));
            }
            self.change_keys(site, parameters.confirm)?;
            // It finds other keys when it wants to sign, and begins again.
            return self.operation(running);
        }
        let known = Mark::load(&self.config.state_dir, &site)?.and_then(|mark| mark.directory);
        let Some(directory) = parameters.directory.or(known) else {
            return Err(Failure::new(
                ShellCode::RequestInvalid,
                "the directory with the files of the site is not known; say which one it is",
            ));
        };
        // Afterwards the next version cannot be made without the files.
        let source = sites::absolute(&directory)?;
        if !source.is_dir() {
            return Err(NetworkError::new(
                NetworkCode::SiteSourceUnreadable,
                format!("{} is not a directory", source.display()),
            )
            .into());
        }
        self.check_work()?;
        self.change_keys(site, parameters.confirm)?;
        self.publish_sealed(site, directory, None)
    }

    /// Notes that the next version of a site has another key for every chunk,
    /// if the person knows what that costs.
    fn change_keys(&mut self, site: SiteId, confirmed: bool) -> Result<(), Failure> {
        if confirmed {
            let random = core_glue::seal_random(&self.random)?;
            self.command(core_glue::reseal(site, random))?;
            return Ok(());
        }
        let bytes = match self.node.state().sites.newest(&site) {
            Some((record, _)) => {
                let store = self.node.store();
                block_in_place(|| Walk::of_version(store, record).map(|walk| walk.size(store)))?
            }
            None => 0,
        };
        Err(Failure::unconfirmed(&sealed::reseal_cost(bytes)))
    }

    /// Writes the files of a site to a directory, readable for its owner.
    fn open_site(&mut self, parameters: &control::SiteOpen) -> Result<Reply, Failure> {
        let target = sites::absolute(&parameters.directory)?;
        let site = self.book().resolve(&parameters.site)?;
        self.check_work()?;
        let (record, version) = self.node.sealed_version(&site)?;
        let Some(hold) = self.blobs.hold_version(&record)? else {
            return Err(NetworkCode::BlobMissing.into());
        };
        let id = self
            .operations
            .begin(Work::Open, Some(site), Source::Nothing);
        let store = self.blobs.for_node();
        self.spawn_work(id, move || {
            version.extract(&store, &target)?;
            drop(hold);
            Ok(sites::Outcome::Opened(record))
        });
        self.operation(id)
    }

    /// The read key of the version that is kept here. The only place where a
    /// key leaves the daemon but for another node.
    fn show_key(&self, site: &str) -> Result<Reply, Failure> {
        let site = self.book().resolve(site)?;
        let (record, _) = self.node.sealed_version(&site)?;
        let key = self.node.state().sealed_keys.for_record(&record);
        let key = key.ok_or_else(|| Failure::from(NetworkCode::SealKeyMissing))?;
        let printed = PrintedKey {
            site,
            epoch: record.sealed.as_ref().map_or(0, |sealed| sealed.epoch),
            key: key.clone(),
        };
        result(&control::ReadKeyText {
            site,
            epoch: printed.epoch,
            text: printed.to_text().as_str().to_owned(),
        })
    }

    fn take_key(&mut self, parameters: control::TakeReadKey) -> Result<Reply, Failure> {
        let parsed = parameters.text.trim().parse::<PrintedKey>();
        core_glue::wipe(&mut parameters.text.into_bytes());
        let key = parsed?;
        let (site, epoch) = (key.site, key.epoch);
        self.command(core_glue::take_key(key))?;
        result(&control::ReadKeyTaken { site, epoch })
    }

    fn settings(&self, consequences: Option<String>) -> control::Settings {
        let settings = &self.node.state().settings;
        control::Settings {
            sealed_keys: settings.sealed_keys,
            hosting_sealed: settings.hosting_sealed,
            consequences,
        }
    }

    fn set_settings(&mut self, parameters: control::SettingsSet) -> Result<Reply, Failure> {
        let settings = &self.node.state().settings;
        let sealed_keys = parameters.sealed_keys.unwrap_or(settings.sealed_keys);
        let hosting = parameters.hosting_sealed.unwrap_or(settings.hosting_sealed);
        let mut consequences: Vec<&str> = Vec::new();
        if settings.sealed_keys && !sealed_keys {
            consequences.push(sealed::KEYS_FORGOTTEN);
        }
        if hosting < settings.hosting_sealed {
            consequences.push(sealed::HOSTING_NARROWED);
        }
        let consequences = Some(consequences.join("\n")).filter(|text| !text.is_empty());
        if let Some(consequences) = consequences.as_deref().filter(|_| !parameters.confirm) {
            return Err(Failure::unconfirmed(consequences));
        }
        self.command(core_glue::configure_sealed(sealed_keys, hosting))?;
        result(&self.settings(consequences))
    }

    /// What there is to know about the keys of a sealed site, and its title if
    /// it can be read here.
    fn sealed_status(&self, site: &SiteId) -> (control::SealedStatus, Option<String>) {
        let state = self.node.state();
        let newest = state.sites.newest(site);
        let opened = self.node.sealed_version(site);
        let publishing = state
            .sealed_sites
            .get(site)
            .map(|entry| control::SealedPublishing {
                epoch: entry.epoch(),
                rotation_due: entry.is_rotation_due(),
                readers: entry
                    .readers()
                    .map(|(node, since)| control::SealedReader {
                        node: *node,
                        since,
                        can_fetch: self.can_fetch(node),
                    })
                    .collect(),
                own_nodes: state
                    .trust
                    .own_nodes()
                    .filter(|node| state.trust.reads_sealed(node))
                    .collect(),
            });
        let (readable_version, code, title) = match opened {
            Ok((record, version)) => (Some(record.seq), None, Some(version.title().to_owned())),
            Err(error) => (None, Some(error.code.as_str().to_owned()), None),
        };
        let status = control::SealedStatus {
            epoch: newest.and_then(|(record, _)| Some(record.sealed.as_ref()?.epoch)),
            readable_version,
            code,
            publishing,
        };
        (status, title)
    }

    // ----- Nodes and messages ---------------------------------------------

    fn revoke(&mut self, node: &str) -> Result<Reply, Failure> {
        let peer = node.parse::<NodeId>()?;
        self.command(core_glue::revoke(peer))?;
        result(&control::Nothing {})
    }

    fn send(&mut self, parameters: control::Send) -> Result<Reply, Failure> {
        self.check_enabled()?;
        let to = parameters.to.parse::<NodeId>()?;
        let id = core_glue::new_message_id(&self.random)?;
        self.command(core_glue::send_message(id.clone(), to, parameters.body))?;
        result(&control::Sent { message_id: id })
    }

    fn read_mailbox(&mut self, parameters: control::ReadMailbox) -> Result<Reply, Failure> {
        let limit = parameters.limit.unwrap_or(DEFAULT_MESSAGES);
        if limit == 0 || limit > MAX_RETURNED_MESSAGES {
            return Err(Failure::new(
                ShellCode::RequestInvalid,
                "from 1 to 1000 messages can be read at once",
            ));
        }
        let messages = self.mailbox.read(limit as usize)?;
        let remaining = self.mailbox.len().saturating_sub(messages.len()) as u64;
        if parameters.clear {
            self.mailbox.remove_oldest(messages.len())?;
        }
        result(&control::Messages {
            messages,
            remaining,
        })
    }

    fn listening(&self) -> Vec<String> {
        self.transport.as_ref().map_or_else(Vec::new, |transport| {
            transport
                .listening()
                .iter()
                .map(SocketAddr::to_string)
                .collect()
        })
    }

    fn status(&self) -> control::Status {
        let state = self.node.state();
        let mut peers: Vec<control::PeerStatus> = Vec::new();
        for entry in state.trust.iter() {
            if entry.revoked_at.is_none() {
                peers.push(self.peer_status(entry.node, &entry.label, true));
            }
        }
        for node in self.links.keys().chain(self.dials.keys()) {
            if peers.iter().all(|peer| peer.node != *node) {
                peers.push(self.peer_status(*node, "", false));
            }
        }
        let hints = self
            .transport
            .as_ref()
            .map_or_else(Vec::new, Transport::hints);
        control::Status {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            node: self.node.id(),
            fingerprint: self.node.id().fingerprint(),
            enabled: state.settings.enabled,
            listen: state.settings.listen,
            listening: self.listening(),
            addresses: hints
                .into_iter()
                .map(|hint| match hint {
                    AddrHint::Direct { addr } => addr,
                    AddrHint::Relay { url } => url,
                })
                .collect(),
            relays: state.settings.relays.clone(),
            peers,
            mailbox: self.mailbox.len() as u64,
            mailbox_dropped: self.mailbox.dropped(),
            unsaved: self.unsaved_names(),
            bind_failure: self
                .bind_failure
                .as_ref()
                .map(|failure| failure.code.clone()),
            gateway: self.gateway.map(|address| address.to_string()),
            pairings: self.waiting.len() as u64,
            operations: self.operations.count_running() as u64,
            slow_streams: self.counters.slow(),
        }
    }

    fn unsaved_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .unsaved
            .iter()
            .map(|file| file.as_str().to_owned())
            .collect();
        if !self.undelivered.is_empty() {
            names.push(MAILBOX_FILE.to_owned());
        }
        names
    }

    fn peer_status(&self, node: NodeId, label: &str, trusted: bool) -> control::PeerStatus {
        let link = self.links.get(&node);
        let connecting = self
            .node
            .link(&node)
            .is_some_and(|link| matches!(link.state(), LinkState::Connecting));
        control::PeerStatus {
            node,
            fingerprint: node.fingerprint(),
            label: label.to_owned(),
            trusted,
            link: if link.is_some() {
                control::Link::Connected
            } else if connecting {
                control::Link::Connecting
            } else {
                control::Link::Disconnected
            },
            path: link.map(|link| match link.path {
                PathKind::Direct => control::Path::Direct,
                PathKind::Relayed => control::Path::Relayed,
                PathKind::Unknown => control::Path::Unknown,
            }),
            since_ms: link.map(|link| link.since_ms),
            streams: self.node.stream_count(&node) as u64,
            outbox: self.node.state().outbox.waiting(&node) as u64,
        }
    }

    fn peers(&self) -> control::Peers {
        let trust = &self.node.state().trust;
        control::Peers {
            peers: trust
                .iter()
                .map(|entry| self.describe_peer(entry))
                .collect(),
        }
    }

    fn describe_peer(&self, entry: &TrustEntry) -> control::Peer {
        control::Peer {
            node: entry.node,
            fingerprint: entry.node.fingerprint(),
            label: entry.label.clone(),
            role: entry.role,
            added_at: entry.added_at,
            revoked_at: entry.revoked_at,
            short_code: self.short_codes.get(&entry.node).cloned(),
            abilities: entry.abilities.clone(),
            domain: entry.domain.clone(),
            revoked_by: self.revoked_by.get(&entry.node).copied(),
            wrong_blobs: self.node.wrong_blobs(&entry.node),
        }
    }
}

/// The failure of a request that was carried out but not written.
fn not_saved(mut failure: Failure) -> Failure {
    failure
        .message
        .push_str(" It was done, but it is not saved yet; the daemon keeps trying.");
    failure
}

fn path_name(path: PathKind) -> &'static str {
    match path {
        PathKind::Direct => "direct",
        PathKind::Relayed => "relayed",
        PathKind::Unknown => "unknown",
    }
}

fn result<T: serde::Serialize>(value: &T) -> Result<Reply, Failure> {
    Ok(Reply::Result(control::to_value(value)?))
}
