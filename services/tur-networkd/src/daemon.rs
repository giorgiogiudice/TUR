// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The daemon: one task that owns the node and does what it says.
//!
//! Everything else reports to this task over two bounded channels, one for the
//! network and one for the control socket. For each event the node is asked
//! once, and its actions are carried out in their order before the next event
//! is looked at. That includes writing the state files, so this task blocks
//! for the time a write to the disk takes; nothing that follows from a change
//! is sent before the change is saved.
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
//! # When the disk does not cooperate
//!
//! The core has no way to be told that something could not be saved. The daemon
//! then says so in the log and in `status`, answers the request that caused it
//! with a failure, and tries again with every tick. Messages that arrived wait
//! in memory in the meantime.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs::{File, OpenOptions, TryLockError};
use std::net::SocketAddr;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::time::{Duration, Instant};

use iroh::SecretKey;
use iroh::endpoint::Connection;
use ring::rand::SystemRandom;
use tokio::sync::{mpsc, oneshot};
use tokio::task::{AbortHandle, JoinSet};
use tokio::time::{MissedTickBehavior, interval, timeout};
use tur_network::backoff::{LinkState, PathKind};
use tur_network::files::{FILE_MODE, create_private_directory};
use tur_network::message::Message;
use tur_network::pairing::Ticket;
use tur_network::record::AddrHint;
use tur_network::{Action, Event, NetworkCode, NetworkError, Node, NodeId, Notice, StateFile};

use crate::address::{self, Keep};
use crate::config::{Config, effective_uid, refuse_root};
use crate::control::{
    self, Call, DEFAULT_MESSAGES, DEFAULT_MINUTES, MAX_MINUTES, MAX_RETURNED_MESSAGES,
};
use crate::control_server::{ControlSocket, Reply, Request};
use crate::core_glue;
use crate::errors::{Failure, ShellCode};
use crate::links::{
    CloseCode, FLUSH_TIMEOUT, LinkEvent, LinkHandle, LinkRef, StreamHandle, close_now, link,
    path_kind,
};
use crate::log::{Field, Level, Logger, now_ms};
use crate::mailbox::{MAILBOX_FILE, Mailbox};
use crate::notices::{self, Published};
use crate::transport::Transport;

/// The file that keeps a second daemon from using the same state.
pub const LOCK_FILE: &str = "daemon.lock";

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
pub async fn run(
    config: Config,
    shutdown: impl Future<Output = ()> + Send,
) -> Result<(), Failure> {
    let uid = effective_uid()?;
    refuse_root(uid, config.allow_root)?;
    create_private_directory(&config.state_dir)?;
    // Held until the end. The system releases it even if the process is
    // killed.
    let _lock = lock(&config.state_dir)?;
    let identity = core_glue::load_identity(&config.state_dir)?;
    let state = core_glue::load_state(&config.state_dir, now_ms() / 1000)?;
    let mailbox = Mailbox::open(&config.state_dir)?;
    let socket = ControlSocket::bind(&config.control, uid)?;

    let (events, mut reports) = mpsc::channel(EVENT_QUEUE);
    let (requests, mut calls) = mpsc::channel(REQUEST_QUEUE);
    let mut server: JoinSet<()> = JoinSet::new();
    server.spawn(socket.serve(requests));

    let mut daemon = Daemon {
        logger: Logger::new(config.verbose_ids),
        node: core_glue::new_node(identity.node, &config.label, state),
        key: identity.transport,
        config,
        random: SystemRandom::new(),
        events,
        numbers: Arc::new(AtomicU64::new(1)),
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

/// Makes sure that this is the only daemon for a state directory.
fn lock(directory: &Path) -> Result<File, Failure> {
    let path = directory.join(LOCK_FILE);
    let unusable = |error: std::io::Error| {
        NetworkError::new(
            NetworkCode::StateUnwritable,
            format!("cannot lock {}: {error}", path.display()),
        )
    };
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(FILE_MODE)
        .open(&path)
        .map_err(unusable)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(Failure::new(
            ShellCode::AlreadyRunning,
            format!("{} is locked", path.display()),
        )),
        Err(TryLockError::Error(error)) => Err(unusable(error).into()),
    }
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
    /// Numbers for streams, counted up by their tasks.
    numbers: Arc<AtomicU64>,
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
        let mut outcome = Outcome::default();
        let mut queue = VecDeque::from([event]);
        while let Some(event) = queue.pop_front() {
            for action in self.node.handle(event, now_ms()) {
                self.carry_out(action, &mut queue, &mut outcome);
            }
        }
        outcome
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
                self.logger
                    .write(Level::Warning, "action_unknown", &fields);
            }
        }
    }

    fn send_frame(&mut self, stream: u64, body: Vec<u8>, queue: &mut VecDeque<Event>) {
        let Some((peer, handle)) = self.streams.get(&stream) else {
            return;
        };
        if handle.send(body) {
            return;
        }
        let fields = [("peer", Field::Node(*peer))];
        self.logger.write(Level::Warning, "stream_stuck", &fields);
        if let Some((_, handle)) = self.streams.remove(&stream) {
            handle.give_up();
        }
        queue.push_back(core_glue::stream_closed(stream));
    }

    fn notify(&mut self, notice: Notice, outcome: &mut Outcome) {
        if let Some(published) = notices::report(self.logger, &notice) {
            self.publish(&published);
        }
        match notice {
            Notice::InvitationCreated { ticket } => outcome.ticket = Some(ticket),
            Notice::CommandRefused { code } => outcome.refused = Some(code),
            Notice::Paired {
                peer, short_code, ..
            } => {
                self.short_codes.insert(peer, short_code);
            }
            Notice::Revoked { peer } => {
                self.short_codes.remove(&peer);
            }
            _ => {}
        }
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
        let result = core_glue::save_state(&self.node, file, &self.config.state_dir);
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
        let settings = &self.node.state().settings;
        let wanted = settings.enabled && settings.listen;
        if !wanted {
            self.bind_failure = None;
            self.next_bind = None;
            self.close_transport(CloseCode::NotWanted).await;
            return Ok(());
        }
        if self.transport.is_some() {
            return Ok(());
        }
        let relays = settings.relays.clone();
        let generation = self.next_number();
        let key = self.key.clone();
        let bound =
            Transport::bind(&self.config, &relays, key, generation, self.events.clone()).await;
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
        let links = &mut self.link_tasks;
        let finish = async { while links.join_next().await.is_some() {} };
        let _ = timeout(FLUSH_TIMEOUT + TICK, finish).await;
        self.link_tasks.shutdown().await;
        transport.close().await;
        self.logger.write(Level::Info, "stopped_listening", &[]);
    }

    fn set_addresses(&mut self, hints: Vec<AddrHint>) {
        let fields = [("count", Field::Number(hints.len() as u64))];
        self.logger.write(Level::Info, "addresses", &fields);
        self.step(core_glue::set_addresses(hints));
    }

    async fn stop(&mut self) -> Result<(), Failure> {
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
        self.subscribers.retain(|subscriber| !subscriber.is_closed());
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
                if self.streams.contains_key(&stream) {
                    self.step(core_glue::frame(stream, body));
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
            Arc::clone(&self.numbers),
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
            Call::Status(_) => result(&self.status()),
            Call::Enable(_) => self.switch(true).await,
            Call::Disable(_) => self.switch(false).await,
            Call::Invite(parameters) => self.invite(parameters),
            Call::Join(parameters) => self.join(&parameters),
            Call::Peers(_) => result(&self.peers()),
            Call::Revoke(parameters) => self.revoke(&parameters.node),
            Call::Send(parameters) => self.send(parameters),
            Call::Mailbox(parameters) => self.read_mailbox(parameters),
        };
        let _ = reply.send(answer);
        None
    }

    fn subscribe(&mut self) -> Result<Reply, Failure> {
        self.subscribers.retain(|subscriber| !subscriber.is_closed());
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
        if let Some(mut failure) = outcome.unsaved {
            failure
                .message
                .push_str(" It was done, but it is not saved yet; the daemon keeps trying.");
            return Err(failure);
        }
        Ok(outcome.ticket)
    }

    async fn switch(&mut self, enabled: bool) -> Result<Reply, Failure> {
        let done = self.command(core_glue::set_enabled(enabled));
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
            u64::from(minutes),
        );
        let ticket = self.command(event)?.ok_or_else(|| {
            Failure::new(ShellCode::Internal, "the node returned no ticket")
        })?;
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
        self.command(core_glue::join(ticket, parameters.role))?;
        result(&control::Joining { node })
    }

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
        let peers = self
            .node
            .state()
            .trust
            .iter()
            .map(|entry| control::Peer {
                node: entry.node,
                fingerprint: entry.node.fingerprint(),
                label: entry.label.clone(),
                role: entry.role,
                added_at: entry.added_at,
                revoked_at: entry.revoked_at,
                short_code: self.short_codes.get(&entry.node).cloned(),
            })
            .collect();
        control::Peers { peers }
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Scratch;

    #[test]
    fn a_state_directory_can_be_locked_once() {
        let scratch = Scratch::new("lock");
        let first = lock(scratch.path()).expect("locked");
        let failure = lock(scratch.path()).expect_err("locked already");
        assert_eq!(failure.code, ShellCode::AlreadyRunning.as_str());
        drop(first);
        assert!(lock(scratch.path()).is_ok());
    }
}
