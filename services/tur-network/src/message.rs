// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Messages, and how far each one is delivered once and only once.
//!
//! The sender keeps a message in its [`Outbox`] and sends it again until the
//! receiver acknowledges it. The receiver remembers the identifiers it has
//! seen in its [`Inbox`], hands each message to the application the first
//! time only, and acknowledges it every time, because the first
//! acknowledgement may have been lost.
//!
//! Both are written to the disk whenever they change, so an orderly restart
//! loses nothing that is waiting and repeats nothing that was delivered.
//!
//! # What is promised
//!
//! A message is delivered once to the application as long as
//!
//! * the sender does not send it again after the receiver has accepted
//!   [`DEFAULT_REMEMBERED`] (4096) later messages, those of all senders
//!   together. The inbox remembers that many pairs of sender and identifier,
//!   and then forgets the one it has known longest. A message that comes again
//!   after that is delivered again. An honest sender comes to that only if its
//!   acknowledgement is lost and it is away while others send that many;
//! * the receiver does not stop in the moment between the delivery and the
//!   writing of the inbox. Then the sender has no acknowledgement and sends
//!   the message again, and it is delivered a second time. That is chosen: in
//!   the other order a message could be lost.
//!
//! In both cases the second delivery has the **same identifier** and sender as
//! the first, because the sender writes its outbox, with the identifiers, to
//! the disk before it sends anything. An application for which a repeated
//! message matters can drop it by these two.
//!
//! A message is lost only if the sender revokes the receiver or loses its
//! outbox, or the application loses what it was given.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::SCHEMA_VERSION;
use crate::backoff::Backoff;
use crate::codes::{NetworkCode, NetworkError};
use crate::encoding::hex_decode_array;
use crate::files::{check_header, from_document, to_document};
use crate::identity::NodeId;

/// The longest text of a message, in bytes of UTF-8.
pub const MAX_BODY: usize = 16 * 1024;

/// How many messages wait for one peer at most, unless said otherwise.
pub const DEFAULT_QUEUE: usize = 256;

/// How many identifiers an inbox remembers, of all senders together, unless
/// said otherwise. A message is recognised as delivered for that long.
pub const DEFAULT_REMEMBERED: usize = 4096;

/// How long to wait for an acknowledgement before sending again.
pub const RESEND_BACKOFF: Backoff = Backoff {
    base_ms: 5_000,
    max_ms: 60_000,
};

/// The `kind` of the outbox file.
pub const OUTBOX_KIND: &str = "tur-network-outbox";

/// The `kind` of the inbox file.
pub const INBOX_KIND: &str = "tur-network-inbox";

/// A message from one node to another.
///
/// It is not signed: it travels only between its two nodes, over a connection
/// that has authenticated both.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    /// 32 random hexadecimal digits, chosen by the sender's caller.
    pub id: String,
    /// The node that sends it.
    pub from: NodeId,
    /// The node it is for.
    pub to: NodeId,
    /// When it was written, in Unix seconds by the sender's clock.
    pub sent_at: u64,
    /// The text, at most [`MAX_BODY`] bytes.
    pub body: String,
}

impl Message {
    /// Checks the identifier and the length.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::MessageInvalid`] or [`NetworkCode::MessageTooLarge`].
    pub fn validate(&self) -> Result<(), NetworkError> {
        validate_id(&self.id)?;
        if self.body.len() > MAX_BODY {
            return Err(NetworkError::new(
                NetworkCode::MessageTooLarge,
                format!(
                    "the text has {} bytes, the limit is {MAX_BODY}",
                    self.body.len()
                ),
            ));
        }
        Ok(())
    }
}

fn validate_id(id: &str) -> Result<(), NetworkError> {
    if hex_decode_array::<16>(id).is_none() {
        return Err(NetworkError::new(
            NetworkCode::MessageInvalid,
            "a message identifier is 32 hexadecimal digits",
        ));
    }
    Ok(())
}

/// Says that a message arrived.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ack {
    /// The identifier of the message.
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Waiting {
    message: Message,
    attempts: u32,
    next_ms: u64,
}

impl Waiting {
    fn new(message: Message) -> Waiting {
        Waiting {
            message,
            attempts: 0,
            next_ms: 0,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OutboxFile {
    schema_version: u32,
    kind: String,
    messages: Vec<Message>,
}

/// The messages that wait to be acknowledged, in the order they were written,
/// for each peer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outbox {
    limit: usize,
    queues: BTreeMap<NodeId, VecDeque<Waiting>>,
}

impl Default for Outbox {
    fn default() -> Outbox {
        Outbox::with_limit(DEFAULT_QUEUE)
    }
}

impl Outbox {
    /// An empty outbox that holds this many messages for each peer.
    pub fn with_limit(limit: usize) -> Outbox {
        Outbox {
            limit,
            queues: BTreeMap::new(),
        }
    }

    /// Adds a message to the queue of the node it is for.
    ///
    /// # Errors
    ///
    /// Those of [`Message::validate`]; [`NetworkCode::MessageDuplicate`] if
    /// one with the same identifier waits already; [`NetworkCode::OutboxFull`]
    /// if the queue is full. No message is ever dropped to make room.
    pub fn enqueue(&mut self, message: Message) -> Result<(), NetworkError> {
        message.validate()?;
        let waiting = self.waiting(&message.to);
        if waiting >= self.limit {
            return Err(NetworkError::new(
                NetworkCode::OutboxFull,
                format!("{waiting} messages wait for node {}", message.to),
            ));
        }
        let queue = self.queues.entry(message.to).or_default();
        if queue.iter().any(|entry| entry.message.id == message.id) {
            return Err(NetworkError::new(
                NetworkCode::MessageDuplicate,
                format!("message {} waits already", message.id),
            ));
        }
        queue.push_back(Waiting::new(message));
        Ok(())
    }

    /// How many messages wait for a peer.
    pub fn waiting(&self, peer: &NodeId) -> usize {
        self.queues.get(peer).map_or(0, VecDeque::len)
    }

    /// The messages to send to a peer now, in order, for the first time or
    /// again. Each is then not due before `backoff.base_ms` and a random time
    /// after that, which grows with every attempt. `jitter` is any random
    /// number.
    pub fn due(
        &mut self,
        peer: &NodeId,
        now_ms: u64,
        backoff: &Backoff,
        jitter: u64,
    ) -> Vec<Message> {
        let mut messages: Vec<Message> = Vec::new();
        if let Some(queue) = self.queues.get_mut(peer) {
            for entry in queue.iter_mut().filter(|entry| entry.next_ms <= now_ms) {
                let delay = backoff.delay_ms(entry.attempts, jitter);
                entry.attempts = entry.attempts.saturating_add(1);
                entry.next_ms = now_ms.saturating_add(backoff.base_ms).saturating_add(delay);
                messages.push(entry.message.clone());
            }
        }
        messages
    }

    /// Makes everything that waits for a peer due at once. Called when there
    /// is a new stream to it: what was sent on the old one may be lost, and
    /// sending all of it again keeps the order.
    pub fn restart(&mut self, peer: &NodeId) {
        if let Some(queue) = self.queues.get_mut(peer) {
            for entry in queue.iter_mut() {
                entry.attempts = 0;
                entry.next_ms = 0;
            }
        }
    }

    /// A peer acknowledged a message. Returns whether it was waiting; an
    /// acknowledgement of another peer's message changes nothing.
    pub fn on_ack(&mut self, peer: &NodeId, id: &str) -> bool {
        let Some(queue) = self.queues.get_mut(peer) else {
            return false;
        };
        let before = queue.len();
        queue.retain(|entry| entry.message.id != id);
        let found = queue.len() != before;
        if queue.is_empty() {
            self.queues.remove(peer);
        }
        found
    }

    /// Drops everything that waits for a peer that was revoked. Returns
    /// whether there was anything.
    pub fn remove_peer(&mut self, peer: &NodeId) -> bool {
        self.queues.remove(peer).is_some()
    }

    /// The JSON document of the outbox.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInvalid`], which no outbox causes.
    pub fn to_json(&self) -> Result<String, NetworkError> {
        to_document(&OutboxFile {
            schema_version: SCHEMA_VERSION,
            kind: OUTBOX_KIND.to_owned(),
            messages: self
                .queues
                .values()
                .flatten()
                .map(|entry| entry.message.clone())
                .collect(),
        })
    }

    /// Reads the document of [`Outbox::to_json`]. Every message is due at
    /// once. The limit is that of [`Outbox::default`].
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInvalid`].
    pub fn from_json(text: &str) -> Result<Outbox, NetworkError> {
        let file: OutboxFile = from_document(text)?;
        check_header(file.schema_version, &file.kind, OUTBOX_KIND)?;
        let mut outbox = Outbox::default();
        for message in file.messages {
            outbox
                .enqueue(message)
                .map_err(|error| NetworkError::new(NetworkCode::StateInvalid, error.detail))?;
        }
        Ok(outbox)
    }
}

/// A message that was seen: who sent it, and its identifier. The sender is
/// part of it so that one peer cannot use up the identifiers of another.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Seen {
    from: NodeId,
    id: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct InboxFile {
    schema_version: u32,
    kind: String,
    seen: Vec<Seen>,
}

/// Which messages have been delivered already, as far back as it remembers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inbox {
    limit: usize,
    order: VecDeque<Seen>,
    seen: BTreeSet<Seen>,
}

impl Default for Inbox {
    fn default() -> Inbox {
        Inbox::with_limit(DEFAULT_REMEMBERED)
    }
}

impl Inbox {
    /// An empty inbox that remembers this many identifiers.
    pub fn with_limit(limit: usize) -> Inbox {
        Inbox {
            limit,
            order: VecDeque::new(),
            seen: BTreeSet::new(),
        }
    }

    /// Whether a message is new, and so to be delivered. It is remembered
    /// from now on; the identifier seen longest ago is forgotten if there are
    /// too many. The message is to be acknowledged either way.
    pub fn accept(&mut self, message: &Message) -> bool {
        self.remember(Seen {
            from: message.from,
            id: message.id.clone(),
        })
    }

    fn remember(&mut self, seen: Seen) -> bool {
        if !self.seen.insert(seen.clone()) {
            return false;
        }
        self.order.push_back(seen);
        while self.order.len() > self.limit {
            if let Some(oldest) = self.order.pop_front() {
                self.seen.remove(&oldest);
            }
        }
        true
    }

    /// How many identifiers are remembered.
    pub fn remembered(&self) -> usize {
        self.order.len()
    }

    /// The JSON document of the inbox.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInvalid`], which no inbox causes.
    pub fn to_json(&self) -> Result<String, NetworkError> {
        to_document(&InboxFile {
            schema_version: SCHEMA_VERSION,
            kind: INBOX_KIND.to_owned(),
            seen: self.order.iter().cloned().collect(),
        })
    }

    /// Reads the document of [`Inbox::to_json`]. The limit is that of
    /// [`Inbox::default`].
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInvalid`].
    pub fn from_json(text: &str) -> Result<Inbox, NetworkError> {
        let file: InboxFile = from_document(text)?;
        check_header(file.schema_version, &file.kind, INBOX_KIND)?;
        let mut inbox = Inbox::default();
        for seen in file.seen {
            validate_id(&seen.id)
                .map_err(|error| NetworkError::new(NetworkCode::StateInvalid, error.detail))?;
            inbox.remember(seen);
        }
        Ok(inbox)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::secret;

    const NOW_MS: u64 = 1_800_000_000_000;

    fn alice() -> NodeId {
        secret(1).node_id()
    }

    fn bob() -> NodeId {
        secret(2).node_id()
    }

    fn message(number: u32) -> Message {
        Message {
            id: format!("{number:032x}"),
            from: alice(),
            to: bob(),
            sent_at: NOW_MS / 1000,
            body: format!("message {number}"),
        }
    }

    fn due(outbox: &mut Outbox, now_ms: u64) -> Vec<Message> {
        outbox.due(&bob(), now_ms, &RESEND_BACKOFF, 0)
    }

    #[test]
    fn a_message_has_limits() {
        assert_eq!(message(1).validate(), Ok(()));
        let mut long = message(1);
        long.body = "x".repeat(MAX_BODY);
        assert_eq!(long.validate(), Ok(()));
        long.body.push('x');
        let error = long.validate().expect_err("too long");
        assert_eq!(error.code, NetworkCode::MessageTooLarge);
        let ids: [String; 4] = [
            String::new(),
            "1".to_owned(),
            "A".repeat(32),
            "0".repeat(33),
        ];
        for id in ids {
            let mut wrong = message(1);
            wrong.id = id;
            let error = wrong.validate().expect_err("no identifier");
            assert_eq!(error.code, NetworkCode::MessageInvalid, "{}", wrong.id);
        }
    }

    #[test]
    fn a_message_is_sent_again_until_it_is_acknowledged() {
        let mut outbox = Outbox::default();
        outbox.enqueue(message(1)).expect("queued");
        assert_eq!(due(&mut outbox, NOW_MS), vec![message(1)]);
        assert!(due(&mut outbox, NOW_MS + 4999).is_empty());
        assert_eq!(due(&mut outbox, NOW_MS + 5000), vec![message(1)]);
        outbox.enqueue(message(2)).expect("queued");
        assert_eq!(due(&mut outbox, NOW_MS + 5001), vec![message(2)]);

        // Everything again, in order, on a new stream.
        outbox.restart(&bob());
        assert_eq!(
            due(&mut outbox, NOW_MS + 5002),
            vec![message(1), message(2)]
        );

        // Only the node the message is for can acknowledge it.
        assert!(!outbox.on_ack(&alice(), &message(1).id));
        assert!(outbox.on_ack(&bob(), &message(1).id));
        assert!(!outbox.on_ack(&bob(), &message(1).id));
        assert_eq!(outbox.waiting(&bob()), 1);
        assert!(outbox.on_ack(&bob(), &message(2).id));
        assert_eq!(outbox, Outbox::default());
    }

    #[test]
    fn the_wait_between_attempts_grows() {
        let mut outbox = Outbox::default();
        outbox.enqueue(message(1)).expect("queued");
        let mut now_ms = NOW_MS;
        let mut waits: Vec<u64> = Vec::new();
        for _ in 0..6 {
            // The longest random time there is after this many attempts.
            let jitter = RESEND_BACKOFF.ceiling_ms(waits.len() as u32);
            let sent = outbox.due(&bob(), now_ms, &RESEND_BACKOFF, jitter);
            assert_eq!(sent.len(), 1);
            let wait = RESEND_BACKOFF.base_ms + jitter;
            assert!(due(&mut outbox, now_ms + wait - 1).is_empty());
            waits.push(wait);
            now_ms += wait;
        }
        assert_eq!(waits, vec![10_000, 15_000, 25_000, 45_000, 65_000, 65_000]);
    }

    #[test]
    fn a_full_queue_refuses_and_drops_nothing() {
        let mut outbox = Outbox::with_limit(2);
        outbox.enqueue(message(1)).expect("queued");
        let error = outbox.enqueue(message(1)).expect_err("the same again");
        assert_eq!(error.code, NetworkCode::MessageDuplicate);
        outbox.enqueue(message(2)).expect("queued");
        let error = outbox.enqueue(message(3)).expect_err("full");
        assert_eq!(error.code, NetworkCode::OutboxFull);
        assert_eq!(due(&mut outbox, NOW_MS), vec![message(1), message(2)]);
        // Another peer has a queue of its own.
        let mut other = message(3);
        other.to = alice();
        assert_eq!(outbox.enqueue(other), Ok(()));
        assert!(outbox.remove_peer(&bob()));
        assert!(!outbox.remove_peer(&bob()));
        assert_eq!(outbox.waiting(&bob()), 0);
        assert_eq!(outbox.waiting(&alice()), 1);
    }

    #[test]
    fn an_inbox_forgets_the_oldest_first() {
        let mut inbox = Inbox::with_limit(2);
        assert!(inbox.accept(&message(1)));
        assert!(!inbox.accept(&message(1)));
        assert!(inbox.accept(&message(2)));
        assert!(inbox.accept(&message(3)));
        assert_eq!(inbox.remembered(), 2);
        assert!(!inbox.accept(&message(2)));
        assert!(!inbox.accept(&message(3)));
        // Forgotten, so it counts as new.
        assert!(inbox.accept(&message(1)));

        // The same identifier of another sender is another message.
        let mut other = message(1);
        other.from = bob();
        assert!(inbox.accept(&other));
    }

    /// Sends five messages over a connection that loses things in a fixed
    /// pattern, with both sides restarted in the middle.
    #[test]
    fn each_message_is_delivered_exactly_once() {
        let mut outbox = Outbox::default();
        let mut inbox = Inbox::default();
        let mut delivered: Vec<String> = Vec::new();
        for number in 1..=5 {
            outbox.enqueue(message(number)).expect("queued");
        }
        let mut now_ms = NOW_MS;
        let mut step: u32 = 0;
        while outbox.waiting(&bob()) > 0 {
            assert!(step < 200, "it never ends");
            for sent in outbox.due(&bob(), now_ms, &RESEND_BACKOFF, u64::from(step) * 977) {
                step += 1;
                // Every third message is lost on the way.
                if step.is_multiple_of(3) {
                    continue;
                }
                // Every second one that arrives, arrives twice.
                let copies = if step.is_multiple_of(2) { 2 } else { 1 };
                for _ in 0..copies {
                    if inbox.accept(&sent) {
                        delivered.push(sent.id.clone());
                    }
                }
                // Every fourth acknowledgement is lost.
                if !step.is_multiple_of(4) {
                    outbox.on_ack(&bob(), &sent.id);
                }
            }
            // Both sides stop and start again after every round.
            outbox = Outbox::from_json(&outbox.to_json().expect("written")).expect("read");
            inbox = Inbox::from_json(&inbox.to_json().expect("written")).expect("read");
            now_ms += 1000;
        }
        delivered.sort_unstable();
        let expected: Vec<String> = (1..=5).map(|number| message(number).id).collect();
        assert_eq!(delivered, expected);
    }

    /// The receiver stops after a delivery and before its inbox is on the disk.
    #[test]
    fn a_message_repeated_after_a_crash_has_the_same_identifier() {
        let mut outbox = Outbox::default();
        outbox.enqueue(message(1)).expect("queued");
        let mut inbox = Inbox::default();
        let on_disk = inbox.to_json().expect("written");
        let first = due(&mut outbox, NOW_MS);
        assert!(inbox.accept(&first[0]));

        // Both sides start again from what they had written.
        let mut inbox = Inbox::from_json(&on_disk).expect("read");
        let mut outbox = Outbox::from_json(&outbox.to_json().expect("written")).expect("read");
        let second = due(&mut outbox, NOW_MS);
        assert_eq!(second, first);
        assert!(inbox.accept(&second[0]));
        assert!(!inbox.accept(&second[0]));
    }

    #[test]
    fn both_files_are_strict() {
        let mut outbox = Outbox::default();
        outbox.enqueue(message(1)).expect("queued");
        let text = outbox.to_json().expect("written");
        assert_eq!(Outbox::from_json(&text), Ok(outbox));
        for wrong in [
            text.replace(OUTBOX_KIND, INBOX_KIND),
            text.replace("\"body\"", "\"text\""),
            text.replace("\"id\": \"0", "\"id\": \"x"),
        ] {
            assert_ne!(wrong, text);
            let error = Outbox::from_json(&wrong).expect_err("refused");
            assert_eq!(error.code, NetworkCode::StateInvalid);
        }

        let mut inbox = Inbox::default();
        assert!(inbox.accept(&message(1)));
        let text = inbox.to_json().expect("written");
        assert_eq!(Inbox::from_json(&text), Ok(inbox));
        let wrong = text.replace("\"id\": \"0", "\"id\": \"x");
        assert!(Inbox::from_json(&wrong).is_err());
    }
}
