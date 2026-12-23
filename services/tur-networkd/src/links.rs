// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! One connection with another node, and the streams on it.
//!
//! Each connection has a task, and so has each stream. They only carry bytes:
//! what arrives is reported to the daemon as a [`LinkEvent`], and the daemon
//! alone decides. A stream is one bidirectional QUIC stream. The side that
//! opens it sends the frame [`Open`] at once, because the other side does not
//! see a stream before its first byte.
//!
//! What another node can make this one hold is bounded: the number of its open
//! streams by the transport, the bytes in flight by the windows of the
//! transport, the bytes waiting to be sent by [`MAX_WAITING`], and the time a
//! stream may stay silent before it says what it is for by [`OPEN_TIMEOUT`].
//!
//! # Questions wait until the answers have left
//!
//! A question for a blob is a few bytes, and its answer up to 1 MiB. The node
//! answers at once and does not know how fast the answer leaves; it relies on
//! this module to hold further questions back ([`tur_network::node`]). So the
//! task that reads a stream reports a frame only when
//!
//! 1. the daemon has dealt with the frame before it, so that the answer to that
//!    one is counted, and
//! 2. at most [`WRITE_LOW`] bytes wait to be sent on the same stream.
//!
//! Until then it reads nothing either, so the windows of the transport fill up
//! and the other node has to wait. For a stream that answers questions, that
//! bounds what waits to [`WRITE_LOW`] and one answer, however many questions
//! were sent and however slow the link is.
//!
//! What the node sends without being asked, such as the messages that waited
//! for a connection, is not held back by this. There [`MAX_WAITING`] applies,
//! and a stream above it is closed. It counts bytes and not frames, because a
//! node that keeps many sites sends several hundred short questions at once.
//!
//! A slow link is not a dead one: writing is given up only if the transport
//! takes nothing at all, not even [`WRITE_PIECE`] bytes, for some time.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use iroh::EndpointAddr;
use iroh::endpoint::{Connection, ConnectionError, RecvStream, SendStream, VarInt};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinSet;
use tokio::time::{MissedTickBehavior, interval, sleep, timeout};
use tur_network::NodeId;
use tur_network::backoff::PathKind;
use tur_network::wire::{
    FrameDecoder, MAX_FRAME, OPEN_VERSION, Open, decode_body, encode_body, encode_frame,
};

/// How many bytes may wait to be sent on one stream before no further frame
/// from it is reported.
pub const WRITE_LOW: usize = 1024 * 1024;

/// How many bytes may wait to be sent on one stream at all. If the other side
/// reads more slowly than that, the stream is closed.
pub const MAX_WAITING: usize = 8 * 1024 * 1024;

/// How many bytes are given to the transport at once.
pub const WRITE_PIECE: usize = 16 * 1024;

/// What a frame counts for besides its body, so that empty ones count too.
const FRAME_COST: usize = 64;

// The largest answer, which is a blob and the frame that announces it, always
// fits when a question was let through.
const _: () = assert!(WRITE_LOW + 2 * (MAX_FRAME + FRAME_COST) <= MAX_WAITING);

/// How long a stream may take to open and to say what it is for.
pub const OPEN_TIMEOUT: Duration = Duration::from_secs(10);

/// How long a connection that is to be closed waits for what was sent before.
pub const FLUSH_TIMEOUT: Duration = Duration::from_secs(3);

/// How long the transport may take to accept [`WRITE_PIECE`] bytes.
const WRITE_TIMEOUT: Duration = Duration::from_secs(30);

/// How long a stream that is to be closed waits for what was sent before.
const STREAM_LINGER: Duration = Duration::from_secs(10);

/// How long to wait for the streams of a connection that was lost to report
/// what had arrived.
const DRAIN_TIMEOUT: Duration = Duration::from_secs(5);

/// How often to look which way the bytes travel.
const PATH_INTERVAL: Duration = Duration::from_secs(1);

/// How many requests to open a stream may wait on one connection.
const OPEN_QUEUE: usize = 64;

const READ_BUFFER: usize = 16 * 1024;

/// The code of a stream that is given up. The other side is not told why.
const STREAM_GIVEN_UP: VarInt = VarInt::from_u32(0);

/// Why a connection is closed, as the other side sees it. The numbers are part
/// of the protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseCode {
    /// There is no reason for a connection, or none any more. A node that is
    /// not trusted gets the same answer as one that was revoked.
    NotWanted,
    /// Both nodes dialled at the same time, and the other connection stays.
    Collision,
    /// A newer connection with the same node took its place.
    Replaced,
    /// There are too many connections.
    Busy,
    /// The daemon stops.
    Stopping,
}

impl CloseCode {
    /// The number on the wire.
    pub const fn number(self) -> u32 {
        match self {
            CloseCode::NotWanted => 1,
            CloseCode::Collision => 2,
            CloseCode::Replaced => 3,
            CloseCode::Busy => 4,
            CloseCode::Stopping => 5,
        }
    }
}

/// Closes a connection at once. What was not sent yet is lost.
pub fn close_now(connection: &Connection, code: CloseCode) {
    connection.close(VarInt::from_u32(code.number()), b"");
}

/// Which connection something happened on. The number is never used again, so
/// a report about a connection that was replaced is recognised.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkRef {
    /// The other node.
    pub peer: NodeId,
    /// The number of the connection within this process.
    pub number: u64,
}

/// What the tasks report to the daemon.
#[derive(Debug)]
pub enum LinkEvent {
    /// An attempt to connect ended. Without a connection it failed.
    Dialled {
        /// The node that was dialled.
        peer: NodeId,
        /// The number of the attempt.
        attempt: u64,
        /// The connection.
        connection: Option<Connection>,
    },
    /// Another node connected.
    Accepted {
        /// Which binding of the socket it came in on.
        generation: u64,
        /// The connection.
        connection: Connection,
    },
    /// The addresses of this node may have changed.
    AddressesChanged {
        /// Which binding of the socket they belong to.
        generation: u64,
        /// The addresses.
        address: EndpointAddr,
    },
    /// A connection ended, not because this side closed it.
    Lost {
        /// The connection.
        link: LinkRef,
        /// What the transport says, without any text of the other node.
        reason: String,
    },
    /// The bytes of a connection travel another way now.
    PathChanged {
        /// The connection.
        link: LinkRef,
        /// The way.
        path: PathKind,
    },
    /// A stream that was asked for is open, or could not be opened.
    OwnStream {
        /// The connection.
        link: LinkRef,
        /// The token of the request.
        token: u64,
        /// The name of the protocol.
        protocol: String,
        /// The stream.
        stream: Option<StreamHandle>,
    },
    /// The other node opened a stream.
    RemoteStream {
        /// The connection.
        link: LinkRef,
        /// The name of the protocol, as the other node wrote it.
        protocol: String,
        /// The stream.
        stream: StreamHandle,
    },
    /// A whole frame arrived.
    Frame {
        /// The number of the stream.
        stream: u64,
        /// The body of the frame.
        body: Vec<u8>,
    },
    /// The other node ended a stream, or it broke.
    StreamClosed {
        /// The number of the stream.
        stream: u64,
    },
}

/// How far a stream is, for its reader.
#[derive(Debug, Default)]
struct Flow {
    /// How many frames the daemon has dealt with.
    handled: u64,
    /// How many bytes wait to be sent.
    waiting: usize,
    /// Nothing is sent any more.
    ended: bool,
}

/// What became of a frame that was to be sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Queued {
    /// It will be sent.
    Yes,
    /// Too much waits already. The stream is of no use any more.
    Full,
    /// The stream is broken.
    Broken,
}

/// What the streams of all connections count together.
#[derive(Debug, Default)]
pub struct Counters {
    /// The last number that was given to a stream.
    numbers: AtomicU64,
    /// Streams that were given up because the other side read too slowly.
    slow: AtomicU64,
}

impl Counters {
    /// How many streams were given up because the other side read too slowly.
    pub fn slow(&self) -> u64 {
        self.slow.load(Ordering::Relaxed)
    }
}

/// The daemon's end of a stream. Dropping it closes the stream after what was
/// sent before is on its way.
#[derive(Debug)]
pub struct StreamHandle {
    number: u64,
    queue: mpsc::UnboundedSender<Vec<u8>>,
    flow: Arc<watch::Sender<Flow>>,
    counters: Arc<Counters>,
    end: watch::Sender<bool>,
}

impl StreamHandle {
    /// The number of the stream within this process.
    pub fn number(&self) -> u64 {
        self.number
    }

    /// Queues the body of a frame.
    pub fn send(&self, body: Vec<u8>) -> Queued {
        let cost = cost_of(&body);
        // Only the daemon adds something, so it cannot become more meanwhile.
        if self.flow.borrow().waiting.saturating_add(cost) > MAX_WAITING {
            self.counters.slow.fetch_add(1, Ordering::Relaxed);
            return Queued::Full;
        }
        // Counted first, because the writer can be quicker than this line.
        self.flow.send_modify(|flow| flow.waiting += cost);
        if self.queue.send(body).is_ok() {
            Queued::Yes
        } else {
            Queued::Broken
        }
    }

    /// The daemon has dealt with a frame of this stream, and has queued what
    /// there is to answer.
    pub fn handled(&self) {
        self.flow.send_modify(|flow| flow.handled += 1);
    }

    /// Gives the stream up, with everything that waits.
    pub fn give_up(self) {
        let _ = self.end.send(true);
    }
}

fn cost_of(body: &[u8]) -> usize {
    body.len().saturating_add(FRAME_COST)
}

/// The other end of a [`StreamHandle`], for the task of the stream.
struct StreamTask {
    number: u64,
    queue: mpsc::UnboundedReceiver<Vec<u8>>,
    flow: Arc<watch::Sender<Flow>>,
    counters: Arc<Counters>,
    end: watch::Receiver<bool>,
}

fn stream_pair(counters: &Arc<Counters>) -> (StreamHandle, StreamTask) {
    let number = counters.numbers.fetch_add(1, Ordering::Relaxed) + 1;
    // Bounded by the bytes in it, in `StreamHandle::send`.
    let (queue, waiting) = mpsc::unbounded_channel();
    let flow = Arc::new(watch::Sender::new(Flow::default()));
    let (end, ended) = watch::channel(false);
    let handle = StreamHandle {
        number,
        queue,
        flow: Arc::clone(&flow),
        counters: Arc::clone(counters),
        end,
    };
    let task = StreamTask {
        number,
        queue: waiting,
        flow,
        counters: Arc::clone(counters),
        end: ended,
    };
    (handle, task)
}

#[derive(Debug)]
struct OpenRequest {
    protocol: String,
    token: u64,
}

#[derive(Debug)]
struct CloseRequest {
    code: CloseCode,
    flush: bool,
}

/// The daemon's end of a connection. Dropping it closes the connection at
/// once.
#[derive(Debug)]
pub struct LinkHandle {
    open: mpsc::Sender<OpenRequest>,
    close: oneshot::Sender<CloseRequest>,
}

impl LinkHandle {
    /// Asks for a stream. `false` means that there will be no answer.
    pub fn open(&self, protocol: String, token: u64) -> bool {
        self.open.try_send(OpenRequest { protocol, token }).is_ok()
    }

    /// Closes the connection. With `flush`, after what was sent on streams
    /// whose handles are dropped is on its way, but not later than
    /// [`FLUSH_TIMEOUT`]. A connection closed like this is not reported as
    /// lost.
    pub fn close(self, code: CloseCode, flush: bool) {
        let _ = self.close.send(CloseRequest { code, flush });
    }
}

/// The task of a connection, and the handle to it.
pub fn link(
    link: LinkRef,
    connection: Connection,
    counters: Arc<Counters>,
    events: mpsc::Sender<LinkEvent>,
) -> (LinkHandle, impl Future<Output = ()> + Send + 'static) {
    let (open, open_requests) = mpsc::channel(OPEN_QUEUE);
    let (close, close_request) = oneshot::channel();
    let context = Context {
        link,
        connection,
        counters,
        events,
    };
    (
        LinkHandle { open, close },
        run_link(context, open_requests, close_request),
    )
}

/// What every task of a connection needs.
#[derive(Clone)]
struct Context {
    link: LinkRef,
    connection: Connection,
    counters: Arc<Counters>,
    events: mpsc::Sender<LinkEvent>,
}

async fn run_link(
    context: Context,
    mut open_requests: mpsc::Receiver<OpenRequest>,
    mut close_request: oneshot::Receiver<CloseRequest>,
) {
    let connection = context.connection.clone();
    // Tells streams that are not reported yet that they never will be.
    let (closing, closing_seen) = watch::channel(false);
    let mut streams: JoinSet<()> = JoinSet::new();
    let mut path = path_kind(&connection);
    let mut look = interval(PATH_INTERVAL);
    look.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let request = loop {
        tokio::select! {
            request = &mut close_request => {
                break Some(request.unwrap_or(CloseRequest {
                    code: CloseCode::Stopping,
                    flush: false,
                }));
            }
            _ = connection.closed() => break None,
            accepted = connection.accept_bi() => {
                let Ok((send, recv)) = accepted else {
                    break None;
                };
                streams.spawn(remote_stream(context.clone(), send, recv, closing_seen.clone()));
            }
            Some(request) = open_requests.recv() => {
                streams.spawn(own_stream(context.clone(), request, closing_seen.clone()));
            }
            _ = look.tick() => {
                let current = path_kind(&connection);
                if current != path {
                    path = current;
                    let event = LinkEvent::PathChanged { link: context.link, path };
                    if context.events.send(event).await.is_err() {
                        break None;
                    }
                }
            }
            Some(_) = streams.join_next() => {}
        }
    };
    if let Some(request) = request {
        let _ = closing.send(true);
        if request.flush {
            let _ = timeout(FLUSH_TIMEOUT, join_all(&mut streams)).await;
        }
        close_now(&connection, request.code);
    } else {
        // The streams first report what had arrived before the end.
        let _ = timeout(DRAIN_TIMEOUT, join_all(&mut streams)).await;
        let reason = connection
            .close_reason()
            .map_or_else(|| "closed".to_owned(), |error| describe(&error));
        let link = context.link;
        let _ = context.events.send(LinkEvent::Lost { link, reason }).await;
    }
}

async fn join_all(tasks: &mut JoinSet<()>) {
    while tasks.join_next().await.is_some() {}
}

/// Why a connection ended. The text the other node can send along is left out:
/// this goes to the log.
pub(crate) fn describe(error: &ConnectionError) -> String {
    match error {
        ConnectionError::ApplicationClosed(close) => {
            format!("closed by the other node, code {}", close.error_code)
        }
        ConnectionError::TimedOut => "timed out".to_owned(),
        ConnectionError::Reset => "reset by the other node".to_owned(),
        ConnectionError::LocallyClosed => "closed on this side".to_owned(),
        _ => "broken".to_owned(),
    }
}

/// How the bytes of a connection travel at the moment.
pub fn path_kind(connection: &Connection) -> PathKind {
    let paths = connection.paths();
    for path in paths.iter() {
        if path.is_selected() {
            if path.is_relay() {
                return PathKind::Relayed;
            }
            if path.is_ip() {
                return PathKind::Direct;
            }
        }
    }
    PathKind::Unknown
}

async fn own_stream(context: Context, request: OpenRequest, mut closing: watch::Receiver<bool>) {
    let opened = tokio::select! {
        opened = timeout(OPEN_TIMEOUT, open(&context.connection, &request.protocol)) => {
            opened.ok().flatten()
        }
        _ = closing.changed() => return,
    };
    let link = context.link;
    let OpenRequest { protocol, token } = request;
    let Some((send, recv)) = opened else {
        let event = LinkEvent::OwnStream {
            link,
            token,
            protocol,
            stream: None,
        };
        let _ = context.events.send(event).await;
        return;
    };
    let (handle, task) = stream_pair(&context.counters);
    let event = LinkEvent::OwnStream {
        link,
        token,
        protocol,
        stream: Some(handle),
    };
    if context.events.send(event).await.is_ok() {
        carry(task, send, recv, FrameDecoder::new(), &context.events).await;
    }
}

/// Opens a stream and says at once what it is for.
async fn open(connection: &Connection, protocol: &str) -> Option<(SendStream, RecvStream)> {
    let open = Open {
        v: OPEN_VERSION,
        protocol: protocol.to_owned(),
    };
    let body = encode_body(&open).ok()?;
    let frame = encode_frame(&body).ok()?;
    let (mut send, recv) = connection.open_bi().await.ok()?;
    send.write_all(&frame).await.ok()?;
    Some((send, recv))
}

async fn remote_stream(
    context: Context,
    mut send: SendStream,
    mut recv: RecvStream,
    mut closing: watch::Receiver<bool>,
) {
    let mut decoder = FrameDecoder::new();
    let open = tokio::select! {
        open = timeout(OPEN_TIMEOUT, read_open(&mut recv, &mut decoder)) => open.ok().flatten(),
        _ = closing.changed() => None,
    };
    let Some(open) = open else {
        let _ = send.reset(STREAM_GIVEN_UP);
        let _ = recv.stop(STREAM_GIVEN_UP);
        return;
    };
    let (handle, task) = stream_pair(&context.counters);
    let event = LinkEvent::RemoteStream {
        link: context.link,
        protocol: open.protocol,
        stream: handle,
    };
    if context.events.send(event).await.is_ok() {
        carry(task, send, recv, decoder, &context.events).await;
    }
}

/// Reads the first frame of a stream. What follows it stays in the decoder.
async fn read_open(recv: &mut RecvStream, decoder: &mut FrameDecoder) -> Option<Open> {
    let mut buffer = vec![0u8; READ_BUFFER];
    loop {
        if let Some(body) = decoder.next_frame().ok()? {
            let open: Open = decode_body(&body).ok()?;
            return (open.v == OPEN_VERSION).then_some(open);
        }
        let count = recv.read(&mut buffer).await.ok()??;
        decoder.push(&buffer[..count]).ok()?;
    }
}

/// Carries the frames of a stream both ways until both ways have ended.
async fn carry(
    task: StreamTask,
    send: SendStream,
    recv: RecvStream,
    decoder: FrameDecoder,
    events: &mpsc::Sender<LinkEvent>,
) {
    let StreamTask {
        number,
        queue,
        flow,
        counters,
        end,
    } = task;
    let progress = flow.subscribe();
    tokio::join!(
        read_frames(number, recv, decoder, (progress, end.clone()), events),
        write_frames(send, queue, &flow, &counters, end),
    );
}

async fn read_frames(
    stream: u64,
    mut recv: RecvStream,
    mut decoder: FrameDecoder,
    (mut progress, mut end): (watch::Receiver<Flow>, watch::Receiver<bool>),
    events: &mpsc::Sender<LinkEvent>,
) {
    let mut buffer = vec![0u8; READ_BUFFER];
    let mut usable = true;
    let mut reported: u64 = 0;
    while usable {
        // First what is in the decoder already.
        match decoder.next_frame() {
            Ok(Some(body)) => {
                if !may_report(reported, &mut progress, &mut end).await {
                    return;
                }
                reported += 1;
                let event = LinkEvent::Frame { stream, body };
                if !report(event, events, &mut end).await {
                    return;
                }
                continue;
            }
            Ok(None) => {}
            Err(_) => break,
        }
        let read = tokio::select! {
            read = recv.read(&mut buffer) => read,
            _ = end.changed() => return,
        };
        usable = match read {
            Ok(Some(count)) => decoder.push(&buffer[..count]).is_ok(),
            Ok(None) | Err(_) => false,
        };
    }
    report(LinkEvent::StreamClosed { stream }, events, &mut end).await;
}

/// Waits until the next frame can be reported: see the top of this file.
/// `false` if the daemon has closed the stream meanwhile.
async fn may_report(
    reported: u64,
    progress: &mut watch::Receiver<Flow>,
    end: &mut watch::Receiver<bool>,
) -> bool {
    let ready = |flow: &Flow| flow.handled >= reported && (flow.ended || flow.waiting <= WRITE_LOW);
    tokio::select! {
        waited = progress.wait_for(ready) => waited.is_ok(),
        _ = end.changed() => false,
    }
}

/// Reports something, unless the daemon has closed the stream meanwhile.
async fn report(
    event: LinkEvent,
    events: &mpsc::Sender<LinkEvent>,
    end: &mut watch::Receiver<bool>,
) -> bool {
    tokio::select! {
        sent = events.send(event) => sent.is_ok(),
        _ = end.changed() => false,
    }
}

async fn write_frames(
    mut send: SendStream,
    mut queue: mpsc::UnboundedReceiver<Vec<u8>>,
    flow: &watch::Sender<Flow>,
    counters: &Counters,
    end: watch::Receiver<bool>,
) {
    let finished = tokio::select! {
        finished = write_queue(&mut send, &mut queue, flow, counters) => finished,
        () = until_given_up(end) => false,
    };
    // Nothing that waits will leave any more, so nobody is to wait for it.
    flow.send_modify(|flow| flow.ended = true);
    if !finished {
        let _ = send.reset(STREAM_GIVEN_UP);
    }
}

/// Writes what is queued until the daemon drops its end, and then waits until
/// the other side has it all.
async fn write_queue(
    send: &mut SendStream,
    queue: &mut mpsc::UnboundedReceiver<Vec<u8>>,
    flow: &watch::Sender<Flow>,
    counters: &Counters,
) -> bool {
    while let Some(body) = queue.recv().await {
        let Ok(frame) = encode_frame(&body) else {
            return false;
        };
        for piece in frame.chunks(WRITE_PIECE) {
            match timeout(WRITE_TIMEOUT, send.write_all(piece)).await {
                Ok(Ok(())) => {}
                Ok(Err(_)) => return false,
                Err(_) => {
                    counters.slow.fetch_add(1, Ordering::Relaxed);
                    return false;
                }
            }
        }
        let cost = cost_of(&body);
        flow.send_modify(|flow| flow.waiting = flow.waiting.saturating_sub(cost));
    }
    send.finish().is_ok() && send.stopped().await.is_ok()
}

/// Waits until writing is to stop even if not everything was sent: at once if
/// the daemon says so, or some time after it closed the stream.
async fn until_given_up(mut end: watch::Receiver<bool>) {
    let told = end.changed().await.is_ok();
    let at_once = told && *end.borrow();
    if !at_once {
        sleep(STREAM_LINGER).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether the reader would go on now.
    async fn goes_on(
        reported: u64,
        progress: &mut watch::Receiver<Flow>,
        end: &mut watch::Receiver<bool>,
    ) -> bool {
        timeout(
            Duration::from_millis(20),
            may_report(reported, progress, end),
        )
        .await
        .unwrap_or(false)
    }

    #[tokio::test]
    async fn a_question_waits_until_the_answers_have_left() {
        let (handle, mut task) = stream_pair(&Arc::new(Counters::default()));
        let mut progress = task.flow.subscribe();
        assert!(goes_on(0, &mut progress, &mut task.end).await);
        // The daemon has not dealt with the first one yet.
        assert!(!goes_on(1, &mut progress, &mut task.end).await);
        assert_eq!(handle.send(vec![0; WRITE_LOW]), Queued::Yes);
        handle.handled();
        // It has, and the answer waits.
        assert!(!goes_on(1, &mut progress, &mut task.end).await);
        task.flow.send_modify(|flow| flow.waiting = WRITE_LOW);
        assert!(goes_on(1, &mut progress, &mut task.end).await);
        // Where nothing is sent any more, nobody waits for it.
        assert_eq!(handle.send(vec![0; WRITE_LOW]), Queued::Yes);
        assert!(!goes_on(1, &mut progress, &mut task.end).await);
        task.flow.send_modify(|flow| flow.ended = true);
        assert!(goes_on(1, &mut progress, &mut task.end).await);
        // A stream the daemon closed ends the waiting.
        drop(handle);
        assert!(!may_report(9, &mut progress, &mut task.end).await);
    }

    #[test]
    fn what_waits_is_counted_in_bytes() {
        let counters = Arc::new(Counters::default());
        let (handle, task) = stream_pair(&counters);
        // Far more frames than would fit if each could be a large one.
        for _ in 0..2_000 {
            assert_eq!(handle.send(vec![0; 100]), Queued::Yes);
        }
        assert_eq!(counters.slow(), 0);
        assert_eq!(handle.send(vec![0; MAX_WAITING]), Queued::Full);
        assert_eq!(counters.slow(), 1);
        drop(task);
        assert_eq!(handle.send(vec![0; 100]), Queued::Broken);
        assert_eq!(counters.slow(), 1);
    }
}
