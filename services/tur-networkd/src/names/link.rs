// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The connections of the ledger protocol, `tur/ledger/1`.
//!
//! They are on the same socket as those of the core and have nothing else in
//! common with them: another name in the handshake, another task that owns
//! them, other limits. Who may connect does not depend on whom this computer
//! trusts.
//!
//! # On the wire
//!
//! There is **one stream** on a connection. The node that dialled opens it, and
//! both write messages of [`tur_names::wire`] to it, each after its length as
//! four bytes, the highest first. There is nothing else: no greeting, no
//! version of its own, and no answer that says which question it belongs to.
//!
//! # Limits
//!
//! A *guest* is a node that is not a witness of the ledger. Everybody can be
//! one, so for a guest there are limits:
//!
//! * at most [`GUESTS`] of them are connected at once;
//! * a message has at most [`GUEST_FRAME`] bytes, and is a request for blocks
//!   or an operation;
//! * at most [`Budget::messages_per_minute`] messages in a minute, among them
//!   at most [`Budget::submissions_per_minute`] operations;
//! * the next message is read only when the one before it was dealt with and
//!   most of the answers to it are sent.
//!
//! For witnesses the limit of a message is the one of the protocol, and there
//! is no limit for their number: witnesses pass on whatever is new to them, and
//! how much that is depends on what others do. The last of the limits above
//! must not hold among them either, or two could wait for each other for ever.
//!
//! In both cases a whole message has to arrive within [`silence`], and at most
//! [`MAX_WAITING`] bytes wait to be sent. What does not fit is dropped. The
//! protocol allows that messages are lost.

use std::sync::Arc;
use std::time::Duration;

use iroh::endpoint::{Connection, RecvStream, SendStream, VarInt};
use iroh::{Endpoint, RelayUrl};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{Instant, timeout, timeout_at};
use tur_names::LedgerId;
use tur_names::wire::{MAX_MESSAGE, Message, PROTOCOL, decode};
use tur_network::NodeId;
use tur_network::record::AddrHint;

use crate::address;
use crate::links::describe;
use crate::transport::CONNECT_TIMEOUT;

/// How many nodes that are not witnesses may be connected.
pub const GUESTS: usize = 64;

/// The longest message of a guest, in bytes. The largest operation with all
/// its signatures fits in.
pub const GUEST_FRAME: usize = 64 * 1024;

/// How many bytes may wait to be sent on one connection.
pub const MAX_WAITING: usize = 4 * 1024 * 1024;

/// How many bytes may still wait when the next message of a guest is read.
const WAITING_LOW: usize = 256 * 1024;

const _: () = assert!(WAITING_LOW + 2 * MAX_MESSAGE <= MAX_WAITING);

/// How long it may take until there is a stream.
const OPEN_TIMEOUT: Duration = Duration::from_secs(10);

/// How long the transport may take to accept [`WRITE_PIECE`] bytes.
const WRITE_TIMEOUT: Duration = Duration::from_secs(30);

const WRITE_PIECE: usize = 16 * 1024;
const READ_BUFFER: usize = 16 * 1024;

/// The bytes before each message.
const LENGTH: usize = 4;

/// Why a connection is closed, as the other side sees it. The numbers are part
/// of the protocol. Where a reason is the same as in [`crate::links`], so is
/// the number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseCode {
    /// This node is not a witness, or not any more, or has no use for the
    /// connection.
    NotWanted,
    /// A newer connection of the same node took its place.
    Replaced,
    /// There are too many guests.
    Busy,
    /// The daemon stops, or its socket is closed.
    Stopping,
    /// More messages than are allowed.
    Flooded,
    /// Something that is not of the protocol, or that only witnesses may send.
    Invalid,
    /// Nothing whole arrived for too long, or nothing was taken.
    Silent,
}

impl CloseCode {
    /// The number on the wire.
    pub const fn number(self) -> u32 {
        match self {
            CloseCode::NotWanted => 1,
            CloseCode::Replaced => 3,
            CloseCode::Busy => 4,
            CloseCode::Stopping => 5,
            CloseCode::Flooded => 6,
            CloseCode::Invalid => 7,
            CloseCode::Silent => 8,
        }
    }

    /// A word for the log.
    pub const fn as_str(self) -> &'static str {
        match self {
            CloseCode::NotWanted => "not wanted",
            CloseCode::Replaced => "replaced",
            CloseCode::Busy => "too many guests",
            CloseCode::Stopping => "stopping",
            CloseCode::Flooded => "too many messages",
            CloseCode::Invalid => "against the protocol",
            CloseCode::Silent => "silent",
        }
    }
}

/// Closes a connection at once.
pub fn close_now(connection: &Connection, code: CloseCode) {
    connection.close(VarInt::from_u32(code.number()), b"");
}

/// How long a whole message may take to arrive. Every node says something at
/// the beginning of each epoch.
pub fn silence(epoch: Duration) -> Duration {
    epoch * 3 + Duration::from_secs(30)
}

/// A connection by its number, which is never used again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkRef {
    /// The other node, as the transport proved it.
    pub peer: NodeId,
    /// Whether this node dialled.
    pub dialled: bool,
    /// The number within this process.
    pub number: u64,
}

/// What the transport and the tasks of the connections report to the actor.
#[derive(Debug)]
pub enum LinkEvent {
    /// The socket is open.
    Opened(Dialler),
    /// The socket is about to be closed. The sender is dropped when no
    /// connection is left.
    Closing(oneshot::Sender<()>),
    /// Somebody connected.
    Accepted {
        /// Which binding of the socket it came in on.
        generation: u64,
        /// The connection.
        connection: Connection,
    },
    /// An attempt to connect ended. Without a connection it failed.
    Dialled {
        /// The witness.
        peer: NodeId,
        /// The number of the attempt.
        attempt: u64,
        /// The connection.
        connection: Option<Connection>,
    },
    /// A message arrived.
    Message {
        /// The connection.
        link: LinkRef,
        /// The message.
        message: Box<Message>,
        /// Dropped when the message was dealt with. The reader of a guest
        /// waits for that.
        handled: Option<oneshot::Sender<()>>,
    },
    /// A connection ended, not because the actor closed it.
    Ended {
        /// The connection.
        link: LinkRef,
        /// Why, without any text of the other node.
        reason: String,
    },
}

/// Connects to witnesses while the socket is open.
#[derive(Debug, Clone)]
pub struct Dialler {
    /// The socket.
    pub endpoint: Endpoint,
    /// Which binding of the socket it is.
    pub generation: u64,
    /// The relays in the settings.
    pub relays: Vec<RelayUrl>,
    /// Whether addresses of this computer itself are used.
    pub allow_loopback: bool,
}

impl Dialler {
    /// An attempt to connect to a node. `None` if none of the addresses can be
    /// used.
    pub fn dial(
        &self,
        peer: &NodeId,
        hints: &[AddrHint],
    ) -> Option<impl Future<Output = Option<Connection>> + Send + 'static + use<>> {
        let target = address::target(peer, hints, &self.relays, self.allow_loopback)?;
        let endpoint = self.endpoint.clone();
        Some(async move {
            let connect = endpoint.connect(target, PROTOCOL.as_bytes());
            timeout(CONNECT_TIMEOUT, connect).await.ok()?.ok()
        })
    }
}

/// A supply that refills with time. Each use takes one piece out of it.
#[derive(Debug, Clone, Copy)]
struct Supply {
    left: f64,
    size: f64,
    per_second: f64,
    last: Instant,
}

impl Supply {
    fn new(per_minute: u32, now: Instant) -> Supply {
        let size = f64::from(per_minute);
        Supply {
            left: size,
            size,
            per_second: size / 60.0,
            last: now,
        }
    }

    fn take(&mut self, now: Instant) -> bool {
        let passed = now.saturating_duration_since(self.last).as_secs_f64();
        self.last = now;
        self.left = (self.left + passed * self.per_second).min(self.size);
        if self.left < 1.0 {
            return false;
        }
        self.left -= 1.0;
        true
    }
}

/// How much a guest may send.
///
/// The limits are for a minute, but how much an honest follower sends goes by
/// the epochs: a question in each, and every operation that is not decided
/// again in every fourth. So for short epochs there is more.
#[derive(Debug, Clone, Copy)]
pub struct Budget {
    messages: Supply,
    submissions: Supply,
}

impl Budget {
    /// How many messages may arrive in a minute: 120, or six in each epoch.
    pub fn messages_per_minute(epoch: Duration) -> u32 {
        epochs_per_minute(epoch).saturating_mul(6).max(120)
    }

    /// How many of them may be operations: 30, or two in each epoch.
    pub fn submissions_per_minute(epoch: Duration) -> u32 {
        epochs_per_minute(epoch).saturating_mul(2).max(30)
    }

    /// What a witness lets a guest send.
    pub fn of_guest(epoch: Duration, now: Instant) -> Budget {
        Budget {
            messages: Supply::new(Budget::messages_per_minute(epoch), now),
            submissions: Supply::new(Budget::submissions_per_minute(epoch), now),
        }
    }

    /// What this node sends to a witness as a guest: three quarters of what
    /// is allowed, because the clocks and the network are not exact.
    pub fn of_this_node(epoch: Duration, now: Instant) -> Budget {
        let less = |limit: u32| limit / 4 * 3;
        Budget {
            messages: Supply::new(less(Budget::messages_per_minute(epoch)), now),
            submissions: Supply::new(less(Budget::submissions_per_minute(epoch)), now),
        }
    }

    /// Whether this message is within the limits. It is counted.
    pub fn allows(&mut self, message: &Message, now: Instant) -> bool {
        let counts = !matches!(message, Message::Submit { .. }) || self.submissions.take(now);
        counts && self.messages.take(now)
    }
}

fn epochs_per_minute(epoch: Duration) -> u32 {
    let epoch = epoch.as_millis().max(1);
    u32::try_from(60_000u128.div_ceil(epoch)).unwrap_or(u32::MAX)
}

/// Cuts what arrives into messages.
#[derive(Debug)]
struct Frames {
    limit: usize,
    read: Vec<u8>,
}

/// A message is longer than allowed, or empty.
#[derive(Debug, PartialEq, Eq)]
struct BadLength;

impl Frames {
    fn new(limit: usize) -> Frames {
        Frames {
            limit,
            read: Vec::new(),
        }
    }

    fn push(&mut self, bytes: &[u8]) {
        self.read.extend_from_slice(bytes);
    }

    /// The next message, if all of it is there. A length that is not allowed
    /// is noticed before the message is taken in.
    fn next_frame(&mut self) -> Result<Option<Vec<u8>>, BadLength> {
        let Some(length) = self.read.first_chunk::<LENGTH>() else {
            return Ok(None);
        };
        let length = usize::try_from(u32::from_be_bytes(*length)).map_err(|_| BadLength)?;
        if length == 0 || length > self.limit {
            return Err(BadLength);
        }
        let end = LENGTH + length;
        if self.read.len() < end {
            return Ok(None);
        }
        let body = self.read[LENGTH..end].to_vec();
        self.read.drain(..end);
        Ok(Some(body))
    }
}

/// A message as it is sent. `None` if it is too long, which nothing makes.
pub fn frame(body: &[u8]) -> Option<Arc<Vec<u8>>> {
    if body.len() > MAX_MESSAGE {
        return None;
    }
    let length = u32::try_from(body.len()).ok()?;
    let mut frame = Vec::with_capacity(LENGTH + body.len());
    frame.extend_from_slice(&length.to_be_bytes());
    frame.extend_from_slice(body);
    Some(Arc::new(frame))
}

/// The actor's end of a connection. Dropping it closes the connection.
#[derive(Debug)]
pub struct LinkHandle {
    queue: mpsc::UnboundedSender<Arc<Vec<u8>>>,
    waiting: Arc<watch::Sender<usize>>,
    close: oneshot::Sender<CloseCode>,
}

impl LinkHandle {
    /// Queues a message made by [`frame`]. `false` if it was dropped because
    /// too much waits already, or the connection is broken.
    pub fn send(&self, frame: Arc<Vec<u8>>) -> bool {
        let size = frame.len();
        // Only the actor adds something, so it cannot become more meanwhile.
        if self.waiting.borrow().saturating_add(size) > MAX_WAITING {
            return false;
        }
        // Counted first, because the writer can be quicker than this line.
        self.waiting.send_modify(|waiting| *waiting += size);
        self.queue.send(frame).is_ok()
    }

    /// Closes the connection. That is not reported.
    pub fn close(self, code: CloseCode) {
        let _ = self.close.send(code);
    }
}

/// What the task of a connection has to know.
#[derive(Debug)]
pub struct LinkSettings {
    /// The ledger every message has to be about.
    pub ledger: LedgerId,
    /// The length of an epoch.
    pub epoch: Duration,
    /// The other node is not a witness.
    pub guest: bool,
}

/// How a connection ended.
enum End {
    /// This side ends it, for this reason.
    Here(CloseCode),
    /// The other side or the network did.
    There,
}

/// The task of a connection, and the handle to it.
pub fn link(
    link: LinkRef,
    settings: LinkSettings,
    connection: Connection,
    events: mpsc::Sender<LinkEvent>,
) -> (LinkHandle, impl Future<Output = ()> + Send + 'static) {
    // Bounded by the bytes in it, in `LinkHandle::send`.
    let (queue, queued) = mpsc::unbounded_channel();
    let waiting = Arc::new(watch::Sender::new(0));
    let (close, close_request) = oneshot::channel();
    let task = Task {
        link,
        settings,
        connection,
        waiting: Arc::clone(&waiting),
        events,
    };
    let handle = LinkHandle {
        queue,
        waiting,
        close,
    };
    (handle, run(task, queued, close_request))
}

struct Task {
    link: LinkRef,
    settings: LinkSettings,
    connection: Connection,
    waiting: Arc<watch::Sender<usize>>,
    events: mpsc::Sender<LinkEvent>,
}

async fn run(
    task: Task,
    queued: mpsc::UnboundedReceiver<Arc<Vec<u8>>>,
    close_request: oneshot::Receiver<CloseCode>,
) {
    let end = tokio::select! {
        code = close_request => {
            // Asked for by the actor, or the actor is gone.
            close_now(&task.connection, code.unwrap_or(CloseCode::Stopping));
            return;
        }
        end = carry(&task, queued) => end,
    };
    let reason = match end {
        End::Here(code) => {
            close_now(&task.connection, code);
            format!("closed here: {}", code.as_str())
        }
        End::There => {
            let reason = task.connection.close_reason();
            // If only the stream ended, the connection is of no use either.
            close_now(&task.connection, CloseCode::NotWanted);
            reason.map_or_else(|| "the stream ended".to_owned(), |error| describe(&error))
        }
    };
    let link = task.link;
    let _ = task.events.send(LinkEvent::Ended { link, reason }).await;
}

async fn carry(task: &Task, queued: mpsc::UnboundedReceiver<Arc<Vec<u8>>>) -> End {
    let connection = &task.connection;
    let open = async {
        if task.link.dialled {
            connection.open_bi().await
        } else {
            connection.accept_bi().await
        }
    };
    let (send, recv) = match timeout(OPEN_TIMEOUT, open).await {
        Ok(Ok(stream)) => stream,
        Ok(Err(_)) => return End::There,
        Err(_) => return End::Here(CloseCode::Silent),
    };
    tokio::select! {
        end = read(task, recv) => end,
        end = write(task, send, queued) => end,
        second = connection.accept_bi() => match second {
            Ok(_) => End::Here(CloseCode::Invalid),
            Err(_) => End::There,
        },
    }
}

async fn read(task: &Task, mut recv: RecvStream) -> End {
    let settings = &task.settings;
    let limit = if settings.guest {
        GUEST_FRAME
    } else {
        MAX_MESSAGE
    };
    let mut frames = Frames::new(limit);
    let mut buffer = vec![0u8; READ_BUFFER];
    let mut budget = settings
        .guest
        .then(|| Budget::of_guest(settings.epoch, Instant::now()));
    let mut waiting = task.waiting.subscribe();
    let patience = silence(settings.epoch);
    let mut deadline = Instant::now() + patience;
    loop {
        loop {
            let body = match frames.next_frame() {
                Ok(Some(body)) => body,
                Ok(None) => break,
                Err(BadLength) => return End::Here(CloseCode::Invalid),
            };
            let Ok(message) = decode(settings.ledger, &body) else {
                return End::Here(CloseCode::Invalid);
            };
            if let Some(budget) = &mut budget {
                let known = matches!(message, Message::GetBlocks { .. } | Message::Submit { .. });
                if !known {
                    return End::Here(CloseCode::Invalid);
                }
                if !budget.allows(&message, Instant::now()) {
                    return End::Here(CloseCode::Flooded);
                }
            }
            let (handled, wait) = if settings.guest {
                let (handled, wait) = oneshot::channel();
                (Some(handled), Some(wait))
            } else {
                (None, None)
            };
            let event = LinkEvent::Message {
                link: task.link,
                message: Box::new(message),
                handled,
            };
            if task.events.send(event).await.is_err() {
                return End::Here(CloseCode::Stopping);
            }
            if let Some(wait) = wait {
                // Ends when the sender is dropped, which is all that happens.
                let _ = wait.await;
                let _ = waiting
                    .wait_for(|bytes| *bytes <= WAITING_LOW)
                    .await
                    .is_ok();
            }
            deadline = Instant::now() + patience;
        }
        match timeout_at(deadline, recv.read(&mut buffer)).await {
            Ok(Ok(Some(count))) => frames.push(&buffer[..count]),
            Ok(Ok(None) | Err(_)) => return End::There,
            Err(_) => return End::Here(CloseCode::Silent),
        }
    }
}

async fn write(
    task: &Task,
    mut send: SendStream,
    mut queued: mpsc::UnboundedReceiver<Arc<Vec<u8>>>,
) -> End {
    while let Some(frame) = queued.recv().await {
        for piece in frame.chunks(WRITE_PIECE) {
            match timeout(WRITE_TIMEOUT, send.write_all(piece)).await {
                Ok(Ok(())) => {}
                Ok(Err(_)) => return End::There,
                Err(_) => return End::Here(CloseCode::Silent),
            }
        }
        task.waiting.send_modify(|waiting| *waiting -= frame.len());
    }
    // The handle is gone, and `run` closes the connection because of that.
    std::future::pending().await
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPOCH: Duration = Duration::from_secs(10);

    fn question() -> Message {
        Message::GetBlocks {
            after: 0,
            tip: "0".repeat(64).parse().expect("an identifier"),
        }
    }

    #[test]
    fn messages_are_cut_at_their_lengths() {
        let mut frames = Frames::new(10);
        let mut bytes: Vec<u8> = Vec::new();
        for body in [b"one".as_slice(), b"0123456789".as_slice()] {
            bytes.extend_from_slice(&frame(body).expect("short enough"));
        }
        for byte in &bytes[..bytes.len() - 1] {
            assert!(!matches!(frames.next_frame(), Err(BadLength)));
            frames.push(&[*byte]);
        }
        // The first one was taken out above, when it was whole.
        assert_eq!(frames.next_frame(), Ok(None));
        frames.push(&bytes[bytes.len() - 1..]);
        assert_eq!(frames.next_frame(), Ok(Some(b"0123456789".to_vec())));
        assert_eq!(frames.next_frame(), Ok(None));
    }

    #[test]
    fn a_length_that_is_not_allowed_is_noticed_at_once() {
        for length in [0u32, 11, u32::MAX] {
            let mut frames = Frames::new(10);
            frames.push(&length.to_be_bytes());
            assert_eq!(frames.next_frame(), Err(BadLength), "{length}");
        }
        assert!(frame(&vec![0; MAX_MESSAGE + 1]).is_none());
    }

    #[test]
    fn a_guest_has_a_budget_that_refills() {
        let start = Instant::now();
        let mut budget = Budget::of_guest(EPOCH, start);
        let limit = Budget::messages_per_minute(EPOCH);
        assert_eq!(limit, 120);
        assert_eq!(Budget::submissions_per_minute(EPOCH), 30);
        for _ in 0..limit {
            assert!(budget.allows(&question(), start));
        }
        assert!(!budget.allows(&question(), start));
        let later = start + Duration::from_millis(600);
        assert!(budget.allows(&question(), later));
        assert!(!budget.allows(&question(), later));
        // It never becomes more than a minute's worth.
        let much_later = start + Duration::from_secs(3600);
        for _ in 0..limit {
            assert!(budget.allows(&question(), much_later));
        }
        assert!(!budget.allows(&question(), much_later));
    }

    #[test]
    fn short_epochs_allow_more_and_this_node_uses_less() {
        let short = Duration::from_millis(500);
        assert_eq!(Budget::messages_per_minute(short), 720);
        assert_eq!(Budget::submissions_per_minute(short), 240);
        let now = Instant::now();
        let mut own = Budget::of_this_node(EPOCH, now);
        let sent = (0..200).filter(|_| own.allows(&question(), now)).count();
        assert_eq!(sent, 90);
    }

    #[test]
    fn every_close_code_has_a_number_of_its_own() {
        let codes = [
            CloseCode::NotWanted,
            CloseCode::Replaced,
            CloseCode::Busy,
            CloseCode::Stopping,
            CloseCode::Flooded,
            CloseCode::Invalid,
            CloseCode::Silent,
        ];
        for (index, code) in codes.iter().enumerate() {
            for other in &codes[index + 1..] {
                assert_ne!(code.number(), other.number());
            }
        }
        assert_eq!(
            CloseCode::Busy.number(),
            crate::links::CloseCode::Busy.number()
        );
    }
}
