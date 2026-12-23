// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The node: everything that happens goes in as an [`Event`], and what is to
//! be done comes out as [`Action`]s.
//!
//! # What the surrounding program does
//!
//! The node contains no sockets, no files and no clock. The program around it
//! (called the shell here) reports events and carries out actions, **in the
//! order they are given**:
//!
//! * It authenticates every connection before it reports it, so that the
//!   [`NodeId`] in an event is proved. It reports every connection, whichever
//!   side made it, and keeps one for each peer.
//! * It answers every [`Action::Connect`] with [`Event::Connected`] or
//!   [`Event::ConnectFailed`].
//! * It sends the [`crate::wire::Open`] frame for every
//!   [`Action::OpenStream`], and reads that frame of a stream the other node
//!   opened before it reports the stream. The [`crate::wire::OpenReply`] is
//!   sent and read by the node, as a frame like any other.
//! * It puts frames together and takes them apart ([`crate::wire`]); the
//!   node sees bodies only. It limits how many streams and connections others
//!   may open.
//! * It closes a stream or connection only after everything sent on it before
//!   is on its way.
//! * [`Event::Disconnected`] ends every stream of that connection. The
//!   streams are not reported one by one.
//! * It sends an [`Event::Tick`] about once a second. Everything that waits,
//!   waits for a tick.
//! * It carries out all actions of one event before it reports the next one.
//!   Blobs that are not needed any more are deleted at a later tick, and rely
//!   on the new pins being on the disk by then.
//! * It reports no further frame of a stream while much of what was to be sent
//!   on that stream is still waiting. A short question for a blob has an
//!   answer of up to 1 MiB, and only the shell knows how fast it leaves.
//!
//! The one thing the node reads and writes itself is its [`BlobStore`], which
//! it is given when it is made. A store in memory makes it as free of input
//! and output as the rest.
//!
//! # My nodes tell each other where my peers are
//!
//! A node gives its own signed address record to every peer. Records of
//! other trusted nodes it passes on only to nodes whose role is
//! [`Role::OwnNode`], and it takes records about others only from such nodes.
//! So the computers of one person help each other to find that person's
//! peers, and nobody else learns who those peers are.
//!
//! # My nodes tell each other whom I revoked
//!
//! A node that is told to revoke another one gives the signed revocation to
//! every other node of the same person, and each of them drops the revoked
//! node as well. [`crate::revocation`] says who is believed, and what this
//! cannot do when a computer was stolen.
//!
//! # A pairing waits for the person
//!
//! A node that presents a valid ticket is not trusted for that alone, unless
//! the invitation says so. Both sides say [`Notice::PairingWaiting`] with the
//! same six digits, and the person at the inviting node answers with
//! [`Command::ConfirmPairing`] or [`Command::RejectPairing`]. Until then the
//! other node is nobody: its connection stays open for the pairing protocol,
//! and every other protocol is refused to it. [`crate::pairing`] says how it
//! ends.
//!
//! # Trusted nodes have limits as well
//!
//! What a trusted node asks for is counted ([`crate::budget`]). A message
//! above the limit is not acknowledged and comes again later, a stream is
//! refused, a blob is said to be missing, and a stream with questions about
//! sites is closed. The person is told once in each window.
//!
//! # A crash in the middle of a delivery
//!
//! For a new message the node says [`Action::Deliver`], then
//! [`Action::Persist`] for the inbox, and then sends the acknowledgement. If
//! the shell stops after the first and before the second is on the disk, the
//! application has the message and the inbox does not know it. The other node
//! has no acknowledgement and sends the message again, and it is delivered a
//! second time, with the same [`Message::id`] and [`Message::from`]. A shell
//! that keeps messages should drop one it has already.
//!
//! # While participation is switched off
//!
//! The node makes no connection and sends nothing. A connection or stream it
//! is told of is closed, and a request is answered with
//! [`Notice::CommandRefused`]. What concerns this computer alone works all the
//! same: revoking a peer, changing what it may do, the hosting settings, and
//! giving up a copy of a site.
//!
//! # Sites
//!
//! What the node does about sites is in the private module `sites`, next to
//! this one. Sealed sites are **an experiment, for test data only**
//! ([`crate::sealed`]). To publish one, the shell
//!
//! 1. sends [`SealedCommand::Prepare`] and carries out its actions. **If
//!    writing a file fails, it stops here**: a version that is signed before
//!    its key is on the disk may be readable by nobody.
//! 2. seals the files with [`crate::sealed::SealedBuilder`], under the
//!    generation in [`NodeState::sealed_sites`];
//! 3. sends [`SealedCommand::Prepare`] once more, because a new epoch may have
//!    become due in the meantime, and signs with
//!    [`crate::sealed::sign_sealed_version`];
//! 4. sends [`Command::PublishedSite`], as for every site.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use serde::Serialize;
use zeroize::Zeroizing;

use crate::admission::{Admission, RateLimiter, decide};
use crate::backoff::{Backoff, LinkState, PathKind, PeerLink};
use crate::blobstore::{BlobStore, Pins};
use crate::budget::{Budget, Budgets, OWN_NODE_FACTOR};
use crate::codes::{NetworkCode, NetworkError};
use crate::content::ContentId;
use crate::envelope::Envelope;
use crate::files::{read_optional, write_atomic};
use crate::hosting::Replication;
use crate::identity::{NodeId, NodeSecret};
use crate::message::{Ack, Inbox, Message, Outbox, RESEND_BACKOFF};
use crate::pairing::{
    Invitation, Inviter, Joiner, PairOutcome, PairReply, PairRequest, PairSecret, PendingPairing,
    Proved, Ticket, WaitingPeer,
};
use crate::record::{Ability, AddrHint, AddressBook, AddressRecord, Revocation, validate_hints};
use crate::revocation::{RevocationAck, RevocationBook, open_revocation};
use crate::seal::SealRandom;
use crate::sealkeys::{PrintedKey, SealedKeys, SealedSites};
use crate::settings::{HostingSealed, Settings};
use crate::site::{SiteBook, SiteId};
use crate::trust::{Role, TrustEntry, TrustStore, clean_label};
use crate::wire::{OPEN_VERSION, OpenReply, Ping, Protocol, decode_body, encode_body};

mod sites;

/// The waits between attempts to connect to one peer.
pub const CONNECT_BACKOFF: Backoff = Backoff {
    base_ms: 1_000,
    max_ms: 300_000,
};

/// How long the node waits before it opens a stream again that was refused or
/// closed, in milliseconds.
pub const REOPEN_MS: u64 = 5_000;

/// How long this node's own address record is valid, in seconds. A new one is
/// made when half of that has passed.
pub const RECORD_LIFETIME: u64 = 2 * 24 * 60 * 60;

/// The longest an invitation may be open, in seconds.
pub const MAX_INVITATION_LIFETIME: u64 = 24 * 60 * 60;

string_enum! {
    /// The files that hold the state of a node.
    pub enum StateFile {
        /// The settings.
        Settings => "settings.json",
        /// The trust list.
        Trust => "trust.json",
        /// The invitations. Holds their secrets.
        Invitations => "invitations.json",
        /// The addresses of trusted nodes.
        AddressBook => "address-book.json",
        /// The messages that wait to be acknowledged.
        Outbox => "outbox.json",
        /// The identifiers of the messages that were delivered.
        Inbox => "inbox.json",
        /// The records of sites, and the names given to them.
        Sites => "sites.json",
        /// Which sites are kept, and why.
        Pins => "pins.json",
        /// The copies of this computer's sites on other nodes.
        Replication => "replication.json",
        /// The revocations other nodes have yet to hear of.
        Revocations => "revocations.json",
        /// The read keys of sealed sites. Holds secrets: whoever has this file
        /// can read those sites.
        SealedKeys => "sealed-keys.json",
        /// The sealed sites that are published here, and their readers.
        SealedSites => "sealed-sites.json",
    }
}

/// Everything a node remembers across a restart, except its key.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NodeState {
    /// The settings.
    pub settings: Settings,
    /// The trust list.
    pub trust: TrustStore,
    /// The invitations of this node.
    pub invitations: Inviter,
    /// Where trusted nodes can be reached.
    pub address_book: AddressBook,
    /// Messages that wait to be acknowledged.
    pub outbox: Outbox,
    /// Which messages were delivered.
    pub inbox: Inbox,
    /// The records of sites, and the names given to them.
    pub sites: SiteBook,
    /// Which sites are kept, and why.
    pub pins: Pins,
    /// The copies of this computer's sites on other nodes.
    pub replication: Replication,
    /// The revocations other nodes of the same person have yet to hear of,
    /// and which ones have been dealt with here.
    pub revocations: RevocationBook,
    /// The read keys of sealed sites.
    pub sealed_keys: SealedKeys,
    /// The sealed sites that are published here, and their readers.
    pub sealed_sites: SealedSites,
}

impl NodeState {
    /// The JSON document of one of the files.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInvalid`], which no state causes.
    pub fn document(&self, file: StateFile) -> Result<String, NetworkError> {
        match file {
            StateFile::Settings => self.settings.to_json(),
            StateFile::Trust => self.trust.to_json(),
            StateFile::Invitations => self.invitations.to_json(),
            StateFile::AddressBook => self.address_book.to_json(),
            StateFile::Outbox => self.outbox.to_json(),
            StateFile::Inbox => self.inbox.to_json(),
            StateFile::Sites => self.sites.to_json(),
            StateFile::Pins => self.pins.to_json(),
            StateFile::Replication => self.replication.to_json(),
            StateFile::Revocations => self.revocations.to_json(),
            StateFile::SealedKeys => self.sealed_keys.to_json(),
            StateFile::SealedSites => self.sealed_sites.to_json(),
        }
    }

    /// Replaces one part of the state by what its document says. `now` is in
    /// Unix seconds.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInvalid`], [`NetworkCode::SettingInvalid`] or
    /// [`NetworkCode::SealKeyFileUnusable`]; nothing is changed then.
    pub fn restore(&mut self, file: StateFile, text: &str, now: u64) -> Result<(), NetworkError> {
        match file {
            StateFile::Settings => self.settings = Settings::from_json(text)?,
            StateFile::Trust => self.trust = TrustStore::from_json(text)?,
            StateFile::Invitations => self.invitations = Inviter::from_json(text)?,
            StateFile::AddressBook => self.address_book = AddressBook::from_json(text, now)?,
            StateFile::Outbox => self.outbox = Outbox::from_json(text)?,
            StateFile::Inbox => self.inbox = Inbox::from_json(text)?,
            StateFile::Sites => self.sites = SiteBook::from_json(text)?,
            StateFile::Pins => self.pins = Pins::from_json(text)?,
            StateFile::Replication => self.replication = Replication::from_json(text)?,
            StateFile::Revocations => self.revocations = RevocationBook::from_json(text)?,
            StateFile::SealedKeys => self.sealed_keys = SealedKeys::from_json(text)?,
            StateFile::SealedSites => self.sealed_sites = SealedSites::from_json(text)?,
        }
        Ok(())
    }

    /// Reads every file of a state directory. A file that is not there leaves
    /// its default. `now` is in Unix seconds.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnreadable`] and those of [`NodeState::restore`],
    /// with the name of the file in the detail;
    /// [`NetworkCode::SealKeyFileUnusable`] also if others have access to the
    /// file with the read keys.
    pub fn load(directory: &Path, now: u64) -> Result<NodeState, NetworkError> {
        let mut state = NodeState::default();
        for &file in StateFile::all() {
            if file == StateFile::SealedKeys {
                state.sealed_keys = SealedKeys::load(&directory.join(file.as_str()))?;
                continue;
            }
            if let Some(text) = read_optional(&directory.join(file.as_str()))? {
                state
                    .restore(file, &text, now)
                    .map_err(|error| in_file(file, &error))?;
            }
        }
        Ok(state)
    }

    /// Writes one of the files.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnwritable`].
    pub fn save(&self, file: StateFile, directory: &Path) -> Result<(), NetworkError> {
        // Some of them hold secrets.
        let text = Zeroizing::new(self.document(file)?);
        write_atomic(&directory.join(file.as_str()), &text)
    }
}

fn in_file(file: StateFile, error: &NetworkError) -> NetworkError {
    NetworkError::new(error.code, format!("{file}: {}", error.detail))
}

/// Something that happened. The debug form does not show the body of a frame,
/// because there may be a read key in it.
#[derive(Clone, PartialEq, Eq)]
pub enum Event {
    /// Time has passed. Sent about once a second.
    Tick {
        /// A random number, new for every tick. The waits between attempts
        /// are drawn from it.
        jitter: u64,
        /// 32 bytes from the random generator of the operating system, new for
        /// every tick. They decide which blobs a host is asked for in an audit
        /// and what the right answers are, so a host must not be able to guess
        /// them.
        random: [u8; 32],
    },
    /// The person or an application of this computer asks for something.
    Command(Command),
    /// There is an authenticated connection to a node, whichever side made
    /// it. Reporting one that is there already does no harm.
    Connected {
        /// The node at the other end.
        peer: NodeId,
        /// How its bytes travel.
        path: PathKind,
    },
    /// An attempt asked for with [`Action::Connect`] failed.
    ConnectFailed {
        /// The node that was not reached.
        peer: NodeId,
    },
    /// A connection ended, and every stream of it.
    Disconnected {
        /// The node that was at the other end.
        peer: NodeId,
    },
    /// A stream was opened.
    StreamOpened {
        /// A number for the stream, which no other stream has until this one
        /// is closed.
        stream: u64,
        /// The node at the other end.
        remote: NodeId,
        /// The name of the protocol.
        protocol: String,
        /// Whether the other node opened it.
        by_remote: bool,
        /// For a stream this node opened, the token of its
        /// [`Action::OpenStream`].
        token: Option<u64>,
    },
    /// A stream asked for with [`Action::OpenStream`] could not be opened,
    /// and the connection is still there.
    OpenFailed {
        /// The token of the action.
        token: u64,
    },
    /// A frame arrived.
    Frame {
        /// The stream it arrived on.
        stream: u64,
        /// Its body.
        body: Vec<u8>,
    },
    /// The other node closed a stream, or it broke.
    StreamClosed {
        /// The stream.
        stream: u64,
    },
}

impl fmt::Debug for Event {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Event::Tick { jitter, random } => formatter
                .debug_struct("Tick")
                .field("jitter", jitter)
                .field("random", random)
                .finish(),
            Event::Command(command) => formatter.debug_tuple("Command").field(command).finish(),
            Event::Connected { peer, path } => formatter
                .debug_struct("Connected")
                .field("peer", peer)
                .field("path", path)
                .finish(),
            Event::ConnectFailed { peer } => formatter
                .debug_struct("ConnectFailed")
                .field("peer", peer)
                .finish(),
            Event::Disconnected { peer } => formatter
                .debug_struct("Disconnected")
                .field("peer", peer)
                .finish(),
            Event::StreamOpened {
                stream,
                remote,
                protocol,
                by_remote,
                token,
            } => formatter
                .debug_struct("StreamOpened")
                .field("stream", stream)
                .field("remote", remote)
                .field("protocol", protocol)
                .field("by_remote", by_remote)
                .field("token", token)
                .finish(),
            Event::OpenFailed { token } => formatter
                .debug_struct("OpenFailed")
                .field("token", token)
                .finish(),
            Event::Frame { stream, body } => debug_frame(formatter, "Frame", *stream, body),
            Event::StreamClosed { stream } => formatter
                .debug_struct("StreamClosed")
                .field("stream", stream)
                .finish(),
        }
    }
}

/// Shows on which stream a frame is and how long it is, and nothing of what is
/// in it.
fn debug_frame(
    formatter: &mut fmt::Formatter<'_>,
    name: &str,
    stream: u64,
    body: &[u8],
) -> fmt::Result {
    formatter
        .debug_struct(name)
        .field("stream", &stream)
        .field("bytes", &body.len())
        .field("body", &format_args!(".."))
        .finish()
}

/// What a person or an application of this computer can ask for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Create an invitation. Answered with [`Notice::InvitationCreated`].
    CreateInvitation {
        /// 16 random bytes.
        secret: PairSecret,
        /// What the other node will be.
        role: Role,
        /// What the other node will be allowed. [`Ability::SealKeys`] is left
        /// out: the person gives it to a node that is known, by hand.
        abilities: Vec<Ability>,
        /// The name to use for the other node, instead of the one it gives.
        label: Option<String>,
        /// Whether the person here has to confirm the pairing before the
        /// other node is trusted ([`Notice::PairingWaiting`]). Without it,
        /// whoever presents the ticket first is trusted at once; that is only
        /// for set-ups that nobody attends.
        confirm: bool,
        /// How long the invitation is open, in seconds; at most
        /// [`MAX_INVITATION_LIFETIME`].
        lifetime: u64,
    },
    /// The person compared the six digits, and the other node is to be
    /// trusted. Answered with [`Notice::Paired`]. If the other node is not
    /// connected at the moment, it is trusted as soon as it is back; if it
    /// does not come back in time, the answer is [`Notice::PairingFailed`] and
    /// nobody was trusted.
    ConfirmPairing {
        /// The node.
        peer: NodeId,
    },
    /// The person does not want the pairing that waits. Answered with
    /// [`Notice::PairingFailed`]. The ticket cannot be used again.
    RejectPairing {
        /// The node.
        peer: NodeId,
    },
    /// Use a ticket another person gave. Answered with [`Notice::Paired`] or
    /// [`Notice::PairingFailed`], at the latest when the ticket expires. If
    /// the other person has to confirm it, [`Notice::PairingWaiting`] comes
    /// first.
    Join {
        /// The ticket.
        ticket: Ticket,
        /// What the inviting node will be: [`Role::Peer`] unless the person
        /// says it is their own.
        role: Role,
    },
    /// Send a message. Answered with [`Notice::MessageAcknowledged`] when it
    /// has arrived, however long that takes.
    SendMessage {
        /// 32 random hexadecimal digits.
        id: String,
        /// The node it is for.
        to: NodeId,
        /// The text.
        body: String,
    },
    /// Stop trusting a node, at once, and tell the other nodes of the same
    /// person ([`Notice::RevocationDelivered`]). Asking for it again tells all
    /// of them again.
    RevokePeer {
        /// The node.
        peer: NodeId,
    },
    /// Switch participation on or off.
    SetEnabled(bool),
    /// Where this node can be reached now. Only the shell knows. An empty
    /// list says that it can only make connections itself.
    SetAddresses {
        /// The addresses.
        hints: Vec<AddrHint>,
    },
    /// Change what a trusted node may do, and its failure domain
    /// ([`crate::trust::TrustEntry::domain`]). A node that may no longer store
    /// here loses what is kept for it.
    SetPeer {
        /// The node.
        peer: NodeId,
        /// Everything it may do from now on.
        abilities: Vec<Ability>,
        /// The failure domain, or none.
        domain: Option<String>,
    },
    /// A version of a site of this computer was published
    /// ([`crate::site::publish`]) and everything of it is in the store. It is
    /// announced, and copied as often as was asked for.
    PublishedSite {
        /// The signed record.
        envelope: Envelope,
    },
    /// Ask for copies of a published site on other nodes. A node is asked only
    /// if it may fetch from this one (`blob-fetch`), because that is how it
    /// gets the site. Answered with [`Notice::HostingChanged`].
    SetReplication {
        /// The site.
        site: SiteId,
        /// How many copies, not counting the one here.
        copies: u8,
    },
    /// Fetch a site and keep it up to date. Answered with
    /// [`Notice::SiteFetched`] or [`Notice::SiteFetchFailed`]. Not remembered
    /// across a restart until it is complete.
    FetchSite {
        /// The site.
        site: SiteId,
        /// The node to ask. None asks every connected node.
        from: Option<NodeId>,
    },
    /// Withdraw versions of a site ([`crate::site::SiteWithdrawal`]). They are
    /// not served or kept here any more, and every node known to have them is
    /// asked not to serve them and to delete what it only hosts. A copy that
    /// a person fetched for themselves stays with that person.
    WithdrawSite {
        /// The signed withdrawal.
        envelope: Envelope,
    },
    /// Give up the copy of a site that the person fetched or imported, and any
    /// search for it. This is the only way in which such a copy goes away
    /// without another one taking its place. Answered with
    /// [`Notice::SiteUnpinned`].
    UnpinSite {
        /// The site.
        site: SiteId,
    },
    /// Change whether sites are kept for others, and how much. Switching it
    /// off deletes what is kept; a lower limit only refuses what is new.
    SetHosting {
        /// Whether anything is kept for others.
        enabled: bool,
        /// The most bytes for all other nodes together.
        quota_bytes: u64,
        /// The most bytes for one other node.
        per_peer_bytes: u64,
    },
    /// Something about sealed sites. It works also while participation is
    /// switched off.
    Sealed(SealedCommand),
}

/// What a person can ask for about sealed sites. **An experiment, for test data
/// only.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SealedCommand {
    /// Note that a new site is sealed. Its key pair exists, and no version of
    /// it does. A site cannot become sealed later, and never becomes open.
    Create {
        /// The site.
        site: SiteId,
        /// 48 random bytes.
        random: SealRandom,
    },
    /// Make sure that there is a read key for the next version of a site. It is
    /// a new one if a new epoch is due, and it is written to the disk
    /// ([`Action::Persist`]) before anything can be signed with it. To be sent
    /// before the files are sealed and again before the version is signed.
    Prepare {
        /// The site.
        site: SiteId,
        /// 48 random bytes, new for each command.
        random: SealRandom,
    },
    /// Give a trusted node the key of a site, now and after every new epoch. It
    /// can pass on what it reads to anybody.
    Share {
        /// The site.
        site: SiteId,
        /// The reader.
        with: NodeId,
    },
    /// Give a node no more keys of a site. The next version begins a new epoch.
    /// **The node keeps what it has fetched, and the keys to everything that is
    /// in the site now.** Answered with [`Notice::RotationDue`].
    Unshare {
        /// The site.
        site: SiteId,
        /// The reader.
        node: NodeId,
    },
    /// Begin a new epoch with the next version. Answered with
    /// [`Notice::RotationDue`].
    Rotate {
        /// The site.
        site: SiteId,
    },
    /// Give every chunk another key with the next version, which has to be
    /// sealed from the files, and begin a new epoch. Everything is stored and
    /// sent again. Answered with [`Notice::RotationDue`].
    Reseal {
        /// The site.
        site: SiteId,
        /// 48 random bytes.
        random: SealRandom,
    },
    /// Take a read key that was printed. A record of that site and epoch has to
    /// be known here already. Answered with [`Notice::SealedKeyArrived`] if it is new.
    TakeKey {
        /// The key.
        key: PrintedKey,
    },
    /// Change the settings about sealed sites. Without `sealed_keys` the keys of
    /// sites that are not published here are deleted. A site that may not be
    /// hosted any more is given up.
    Configure {
        /// [`Settings::sealed_keys`].
        sealed_keys: bool,
        /// [`Settings::hosting_sealed`].
        hosting_sealed: HostingSealed,
    },
}

/// Something the shell is to do. The debug form does not show the body of a
/// frame, because there may be a read key in it.
#[derive(Clone, PartialEq, Eq)]
pub enum Action {
    /// Try to connect to a node, once.
    Connect {
        /// The node.
        peer: NodeId,
        /// Where it was last known to be. May be empty; the shell may know
        /// other ways.
        hints: Vec<AddrHint>,
    },
    /// Open a stream on the connection to a node.
    OpenStream {
        /// The node.
        peer: NodeId,
        /// The name of the protocol.
        protocol: String,
        /// Tells the stream when it is reported.
        token: u64,
    },
    /// Send a frame.
    SendFrame {
        /// The stream.
        stream: u64,
        /// The body.
        body: Vec<u8>,
    },
    /// Close a stream. It is not reported as closed.
    CloseStream {
        /// The stream.
        stream: u64,
    },
    /// Close the connection to a node, and give up an attempt to make one.
    CloseConnection {
        /// The node.
        peer: NodeId,
    },
    /// Write one part of the state to the disk ([`Node::state`],
    /// [`NodeState::save`]).
    Persist(StateFile),
    /// Hand a message to the application. It is delivered once as long as the
    /// inbox remembers it ([`crate::message`] says how long that is). It comes
    /// before the [`Action::Persist`] that remembers it, so a crash between the
    /// two repeats a message, with the same identifier, rather than losing it.
    Deliver(Message),
    /// Tell the person, or the log.
    Notify(Notice),
}

impl fmt::Debug for Action {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Action::Connect { peer, hints } => formatter
                .debug_struct("Connect")
                .field("peer", peer)
                .field("hints", hints)
                .finish(),
            Action::OpenStream {
                peer,
                protocol,
                token,
            } => formatter
                .debug_struct("OpenStream")
                .field("peer", peer)
                .field("protocol", protocol)
                .field("token", token)
                .finish(),
            Action::SendFrame { stream, body } => {
                debug_frame(formatter, "SendFrame", *stream, body)
            }
            Action::CloseStream { stream } => formatter
                .debug_struct("CloseStream")
                .field("stream", stream)
                .finish(),
            Action::CloseConnection { peer } => formatter
                .debug_struct("CloseConnection")
                .field("peer", peer)
                .finish(),
            Action::Persist(file) => formatter.debug_tuple("Persist").field(file).finish(),
            Action::Deliver(message) => formatter.debug_tuple("Deliver").field(message).finish(),
            Action::Notify(notice) => formatter.debug_tuple("Notify").field(notice).finish(),
        }
    }
}

/// What the node has to say to the people and programs of this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// An invitation is open. The ticket is given out here only.
    InvitationCreated {
        /// The ticket for the other person.
        ticket: Ticket,
    },
    /// A pairing waits until the person at the inviting node has confirmed
    /// it. Both nodes say this, and nobody is trusted yet. The person at the
    /// joining node reads the digits out; the one at the inviting node
    /// compares them and answers with [`Command::ConfirmPairing`] or
    /// [`Command::RejectPairing`]. A name or digits that nobody expects mean
    /// that somebody else has used the ticket.
    PairingWaiting {
        /// The other node.
        peer: NodeId,
        /// The name it will have here.
        label: String,
        /// What it will be here.
        role: Role,
        /// Six digits, the same on both sides.
        short_code: String,
    },
    /// Two nodes trust each other now.
    Paired {
        /// The other node.
        peer: NodeId,
        /// Its name.
        label: String,
        /// What it is.
        role: Role,
        /// Six digits, the same on both sides, for the people to compare.
        short_code: String,
    },
    /// A pairing did not succeed, on either side.
    PairingFailed {
        /// The other node.
        peer: NodeId,
        /// Why, precisely where it is known.
        code: NetworkCode,
    },
    /// Something of another node was refused here, or another node refused
    /// something ([`NetworkCode::PeerRefused`]). For the log.
    Refused {
        /// The other node.
        peer: NodeId,
        /// Why. Never sent to the other node.
        code: NetworkCode,
    },
    /// A [`Command`] was not carried out.
    CommandRefused {
        /// Why.
        code: NetworkCode,
    },
    /// A message has arrived.
    MessageAcknowledged {
        /// The node it was for.
        peer: NodeId,
        /// Its identifier.
        id: String,
    },
    /// A node is no longer trusted, and its connection is closed.
    Revoked {
        /// The node.
        peer: NodeId,
    },
    /// Another node of the same person has revoked a node, and it was done
    /// here as well: [`Notice::Revoked`] came just before. The person at this
    /// computer did not ask for it, so they have to be told.
    RevokedByOwnNode {
        /// The node that was revoked. If it is this node itself, nothing was
        /// changed here; the other node does not trust this one any more.
        peer: NodeId,
        /// The node that revoked it.
        by: NodeId,
        /// Whether the revoked node is one of the same person as well. That is
        /// what a stolen computer would do to the others. It is to be shown
        /// so that nobody misses it.
        own_node: bool,
    },
    /// Another node of the same person has dealt with a revocation of this
    /// one.
    RevocationDelivered {
        /// The node that has answered.
        peer: NodeId,
        /// The node that was revoked.
        subject: NodeId,
        /// Whether the revoked node is not trusted there any more. If this is
        /// false, the person has to revoke it at that computer.
        applied: bool,
    },
    /// A site the person asked for is here, complete and verified.
    SiteFetched {
        /// The site.
        site: SiteId,
        /// The number of the version.
        seq: u64,
        /// Its tree manifest.
        root: ContentId,
    },
    /// A later version of a site that was fetched has taken its place.
    SiteUpdated {
        /// The site.
        site: SiteId,
        /// The number of the version.
        seq: u64,
        /// Its tree manifest.
        root: ContentId,
    },
    /// A site, or a later version of it, could not be fetched.
    SiteFetchFailed {
        /// The site.
        site: SiteId,
        /// Why.
        code: NetworkCode,
    },
    /// This node keeps a version of a site for another node now.
    SiteHosted {
        /// The site.
        site: SiteId,
        /// The number of the version.
        seq: u64,
        /// The node it is kept for.
        for_peer: NodeId,
    },
    /// The publisher has withdrawn versions of a site that was known here.
    /// They are not served to anybody any more, and what was only hosted is
    /// deleted.
    SiteWithdrawn {
        /// The site.
        site: SiteId,
        /// The last number that is withdrawn.
        seq_after: u64,
        /// Whether a withdrawn copy stays on this computer because it is the
        /// person's own. It stays until [`Command::UnpinSite`].
        kept: bool,
    },
    /// The person gave up their copy of a site. What nothing else needs is
    /// deleted at the next tick.
    SiteUnpinned {
        /// The site.
        site: SiteId,
    },
    /// The number of hosts that answer for a published site has changed:
    /// "3 asked, 2 answered". The copy of this computer is not counted. It is
    /// not the number of copies there are, which nobody can know from here
    /// ([`crate::hosting`]).
    HostingChanged {
        /// The site.
        site: SiteId,
        /// How many copies were asked for.
        asked: u8,
        /// How many hosts answered an audit of the newest version within the
        /// last day, those in one failure domain counted as one.
        answered: u8,
    },
    /// The key of a site has signed two different versions with one number.
    /// The one that came first is kept.
    Equivocation {
        /// The site.
        site: SiteId,
        /// The number.
        seq: u64,
    },
    /// Another node lets this one read a sealed site. It is told once for each
    /// site and node. The key is asked for when the person fetches the site.
    SealedOffered {
        /// The site.
        site: SiteId,
        /// The node that has the key.
        by: NodeId,
    },
    /// A read key of a sealed site is here now, and fits the site.
    SealedKeyArrived {
        /// The site.
        site: SiteId,
        /// The epoch it is for.
        epoch: u64,
        /// The node that gave it. None if the person typed it in.
        from: Option<NodeId>,
    },
    /// There is no key for a version of a sealed site. It is asked for when a
    /// node that has it is connected. If an earlier version is here and can be
    /// read, it stays, and this one is fetched when its key is here.
    SealedKeyMissing {
        /// The site.
        site: SiteId,
        /// The number of the version.
        seq: u64,
        /// The epoch of the key that is missing.
        epoch: u64,
    },
    /// A version of a sealed site does not open with its key, because its
    /// publisher made it wrongly. If an earlier version was here, it stays.
    SealedUnreadable {
        /// The site.
        site: SiteId,
        /// The number of the version.
        seq: u64,
        /// Why.
        code: NetworkCode,
    },
    /// The next version of a sealed site of this computer begins a new epoch.
    /// Until then nothing has changed for a reader who was removed.
    RotationDue {
        /// The site.
        site: SiteId,
    },
    /// The store of this computer failed or is damaged.
    StoreFailed {
        /// Why.
        code: NetworkCode,
    },
}

/// The connection to one node and what is still to be done on it.
#[derive(Debug, Clone, Default)]
struct Session {
    link: PeerLink,
    /// The other node has the records it should have.
    addresses_sent: bool,
    /// No stream is opened before this time.
    reopen_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// This node opened the stream and waits for the reply.
    AwaitReply,
    /// The protocol runs.
    Running,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stream {
    remote: NodeId,
    protocol: Protocol,
    /// This node opened it.
    ours: bool,
    phase: Phase,
}

/// A pairing that waits for the person here. In memory only.
#[derive(Debug, Clone)]
struct Pending {
    pairing: PendingPairing,
    /// The stream the final answer goes to. None while the joiner is away.
    stream: Option<u64>,
    /// The person has confirmed it while the joiner was away.
    confirmed: bool,
}

/// A node of TUR Network.
#[derive(Debug)]
pub struct Node {
    secret: NodeSecret,
    label: String,
    state: NodeState,
    sessions: BTreeMap<NodeId, Session>,
    joins: BTreeMap<NodeId, Joiner>,
    /// The nodes that wait here to be confirmed. There are at most as many as
    /// this person created invitations.
    pending: BTreeMap<NodeId, Pending>,
    streams: BTreeMap<u64, Stream>,
    /// Streams that were asked for and are not open yet, by their token.
    opening: BTreeMap<u64, (NodeId, Protocol)>,
    next_token: u64,
    limiter: RateLimiter,
    budgets: Budgets,
    own_hints: Option<Vec<AddrHint>>,
    own_record: Option<(AddressRecord, Envelope)>,
    jitter: u64,
    store: Box<dyn BlobStore>,
    work: sites::Work,
}

impl Node {
    /// A node with this key and state. `label` is the name it gives itself
    /// when it pairs, and `store` holds the blobs that the pins in the state
    /// are about.
    pub fn new(
        secret: NodeSecret,
        label: &str,
        state: NodeState,
        store: Box<dyn BlobStore>,
    ) -> Node {
        Node {
            secret,
            label: clean_label(label),
            state,
            sessions: BTreeMap::new(),
            joins: BTreeMap::new(),
            pending: BTreeMap::new(),
            streams: BTreeMap::new(),
            opening: BTreeMap::new(),
            next_token: 0,
            limiter: RateLimiter::default(),
            budgets: Budgets::default(),
            own_hints: None,
            own_record: None,
            jitter: 0,
            store,
            work: sites::Work::default(),
        }
    }

    /// The identifier of this node.
    pub fn id(&self) -> NodeId {
        self.secret.node_id()
    }

    /// What the node remembers across a restart.
    pub fn state(&self) -> &NodeState {
        &self.state
    }

    /// The connection to a node, if there is or should be one.
    pub fn link(&self, peer: &NodeId) -> Option<PeerLink> {
        self.sessions.get(peer).map(|session| session.link)
    }

    /// How many streams are open with a node.
    pub fn stream_count(&self, peer: &NodeId) -> usize {
        self.streams
            .values()
            .filter(|stream| stream.remote == *peer)
            .count()
    }

    /// The one way in. `now_ms` is the time in Unix milliseconds. The actions
    /// are to be carried out in their order.
    pub fn handle(&mut self, event: Event, now_ms: u64) -> Vec<Action> {
        let mut out: Vec<Action> = Vec::new();
        if self.state.settings.enabled {
            self.handle_enabled(event, now_ms, &mut out);
        } else {
            self.handle_disabled(event, now_ms, &mut out);
        }
        out
    }

    fn handle_disabled(&mut self, event: Event, now_ms: u64, out: &mut Vec<Action>) {
        match event {
            Event::Command(command) => match command {
                Command::SetEnabled(true) => self.switch_on(now_ms, out),
                Command::SetEnabled(false) => {}
                Command::RevokePeer { peer } => self.revoke(peer, now_ms, out),
                Command::SetAddresses { hints } => self.set_addresses(hints, now_ms, out),
                Command::SetPeer {
                    peer,
                    abilities,
                    domain,
                } => {
                    if let Err(error) = self.change_peer(peer, abilities, domain, now_ms, out) {
                        refuse_command(error.code, out);
                    }
                }
                Command::SetHosting {
                    enabled,
                    quota_bytes,
                    per_peer_bytes,
                } => self.set_hosting(enabled, quota_bytes, per_peer_bytes, now_ms, out),
                Command::UnpinSite { site } => {
                    if let Err(error) = self.unpin_site(site, out) {
                        refuse_command(error.code, out);
                    }
                }
                Command::Sealed(command) => {
                    if let Err(error) = self.sealed_command(command, now_ms, out) {
                        refuse_command(error.code, out);
                    }
                }
                Command::CreateInvitation { .. }
                | Command::ConfirmPairing { .. }
                | Command::RejectPairing { .. }
                | Command::Join { .. }
                | Command::SendMessage { .. }
                | Command::PublishedSite { .. }
                | Command::SetReplication { .. }
                | Command::FetchSite { .. }
                | Command::WithdrawSite { .. } => refuse_command(NetworkCode::NodeDisabled, out),
            },
            Event::Tick { .. } => self.delete_garbage(out),
            Event::Connected { peer, .. } => out.push(Action::CloseConnection { peer }),
            Event::StreamOpened { stream, .. } => out.push(Action::CloseStream { stream }),
            Event::ConnectFailed { .. }
            | Event::Disconnected { .. }
            | Event::OpenFailed { .. }
            | Event::Frame { .. }
            | Event::StreamClosed { .. } => {}
        }
    }

    fn handle_enabled(&mut self, event: Event, now_ms: u64, out: &mut Vec<Action>) {
        match event {
            Event::Tick { jitter, random } => self.tick(jitter, &random, now_ms, out),
            Event::Command(command) => self.command(command, now_ms, out),
            Event::Connected { peer, path } => self.connected(peer, path, now_ms, out),
            Event::ConnectFailed { peer } => {
                let jitter = self.next_jitter();
                if let Some(session) = self.sessions.get_mut(&peer) {
                    session.link.failed(now_ms, &CONNECT_BACKOFF, jitter);
                }
            }
            Event::Disconnected { peer } => self.disconnected(peer, now_ms),
            Event::StreamOpened {
                stream,
                remote,
                protocol,
                by_remote,
                token,
            } => {
                if by_remote {
                    self.remote_stream(stream, remote, &protocol, now_ms, out);
                } else {
                    self.own_stream(stream, remote, token, out);
                }
            }
            Event::OpenFailed { token } => {
                if let Some((peer, protocol)) = self.opening.remove(&token) {
                    self.wait_to_reopen(&peer, now_ms);
                    self.line_broken(&peer, protocol, now_ms);
                }
            }
            Event::Frame { stream, body } => self.frame(stream, &body, now_ms, out),
            Event::StreamClosed { stream } => {
                self.pending_stream_closed(stream);
                if let Some(entry) = self.streams.remove(&stream)
                    && entry.ours
                {
                    self.wait_to_reopen(&entry.remote, now_ms);
                    self.line_broken(&entry.remote, entry.protocol, now_ms);
                }
            }
        }
    }

    // ----- Requests of this computer ------------------------------------

    fn command(&mut self, command: Command, now_ms: u64, out: &mut Vec<Action>) {
        let result = match command {
            Command::CreateInvitation {
                secret,
                role,
                mut abilities,
                label,
                confirm,
                lifetime,
            } => {
                let now = now_ms / 1000;
                abilities.retain(|ability| *ability != Ability::SealKeys);
                let invitation = Invitation {
                    inviter: self.id(),
                    secret,
                    expires_at: now.saturating_add(lifetime.min(MAX_INVITATION_LIFETIME)),
                    role,
                    abilities,
                    label,
                    confirm,
                    hints: self.own_hints.clone().unwrap_or_default(),
                };
                self.create_invitation(invitation, out)
            }
            Command::ConfirmPairing { peer } => self.confirm_pairing(peer, now_ms, out),
            Command::RejectPairing { peer } => self.reject_pairing(peer, now_ms, out),
            Command::Join { ticket, role } => self.join(ticket, role, now_ms, out),
            Command::SendMessage { id, to, body } => self.send_message(id, to, body, now_ms, out),
            Command::RevokePeer { peer } => {
                self.revoke(peer, now_ms, out);
                Ok(())
            }
            Command::SetEnabled(true) => Ok(()),
            Command::SetEnabled(false) => {
                self.switch_off(now_ms, out);
                Ok(())
            }
            Command::SetAddresses { hints } => {
                self.set_addresses(hints, now_ms, out);
                Ok(())
            }
            Command::SetPeer {
                peer,
                abilities,
                domain,
            } => self.change_peer(peer, abilities, domain, now_ms, out),
            Command::PublishedSite { envelope } => self.published_site(&envelope, now_ms, out),
            Command::SetReplication { site, copies } => {
                self.set_replication(site, copies, now_ms, out)
            }
            Command::FetchSite { site, from } => self.fetch_site(site, from, now_ms, out),
            Command::WithdrawSite { envelope } => self.withdraw_site(&envelope, now_ms, out),
            Command::UnpinSite { site } => self.unpin_site(site, out),
            Command::SetHosting {
                enabled,
                quota_bytes,
                per_peer_bytes,
            } => {
                self.set_hosting(enabled, quota_bytes, per_peer_bytes, now_ms, out);
                Ok(())
            }
            Command::Sealed(command) => self.sealed_command(command, now_ms, out),
        };
        if let Err(error) = result {
            refuse_command(error.code, out);
        }
    }

    fn create_invitation(
        &mut self,
        invitation: Invitation,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        self.check_room()?;
        let ticket = invitation.ticket();
        self.state.invitations.add(invitation)?;
        out.push(Action::Persist(StateFile::Invitations));
        out.push(Action::Notify(Notice::InvitationCreated { ticket }));
        Ok(())
    }

    fn join(
        &mut self,
        ticket: Ticket,
        role: Role,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let joiner = Joiner::new(ticket, self.id(), role, now_ms / 1000)?;
        let peer = joiner.inviter();
        if self.state.trust.active(&peer).is_none() {
            self.check_room()?;
        }
        // The stream on which an earlier ticket of this node waits is no use
        // for this one.
        self.close_own_streams(&peer, Protocol::Pair, out);
        self.joins.insert(peer, joiner);
        // The person is waiting, so an earlier failure does not count.
        let session = self.sessions.entry(peer).or_default();
        session.reopen_ms = 0;
        if matches!(session.link.state(), LinkState::Backoff { .. }) {
            session.link.close();
        }
        self.connect_if_due(peer, now_ms, out);
        self.pump(peer, now_ms, out);
        Ok(())
    }

    /// Whether one more node can be trusted.
    fn check_room(&self) -> Result<(), NetworkError> {
        if self.has_room() {
            Ok(())
        } else {
            Err(NetworkError::new(
                NetworkCode::PeerLimit,
                format!("{} nodes are trusted", self.state.trust.active_count()),
            ))
        }
    }

    fn has_room(&self) -> bool {
        let limit = self.state.settings.max_peers as usize;
        self.state.trust.active_count() < limit
    }

    fn send_message(
        &mut self,
        id: String,
        to: NodeId,
        body: String,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        match self.state.trust.get(&to) {
            None => {
                return Err(NetworkError::new(
                    NetworkCode::PeerUnknown,
                    format!("node {to} is not trusted"),
                ));
            }
            Some(entry) if entry.revoked_at.is_some() => {
                return Err(NetworkError::new(
                    NetworkCode::PeerRevoked,
                    format!("node {to} was revoked"),
                ));
            }
            Some(_) => {}
        }
        let message = Message {
            id,
            from: self.id(),
            to,
            sent_at: now_ms / 1000,
            body,
        };
        self.state.outbox.enqueue(message)?;
        out.push(Action::Persist(StateFile::Outbox));
        self.pump(to, now_ms, out);
        Ok(())
    }

    /// The person here revokes a node, and their other nodes are to know.
    fn revoke(&mut self, peer: NodeId, now_ms: u64, out: &mut Vec<Action>) {
        if let Err(error) = self.drop_peer(peer, now_ms, out) {
            refuse_command(error.code, out);
            return;
        }
        let to: BTreeSet<NodeId> = self.state.trust.own_nodes().collect();
        // Cannot fail: a revocation is small.
        if self
            .state
            .revocations
            .issue(&self.secret, peer, to.clone(), now_ms / 1000)
            .is_ok()
        {
            out.push(Action::Persist(StateFile::Revocations));
        }
        for node in to {
            self.pump(node, now_ms, out);
        }
    }

    /// Ends the trust in a node and everything that came with it.
    fn drop_peer(
        &mut self,
        peer: NodeId,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let read_sealed = self.state.trust.reads_sealed(&peer);
        self.state.trust.revoke(&peer, now_ms / 1000)?;
        self.trust_changed(&peer, read_sealed, true, out);
        // First of all nothing more goes to it or comes from it.
        self.end_pending(peer, NetworkCode::PeerRevoked, out);
        self.close_peer(peer, now_ms, out);
        self.joins.remove(&peer);
        self.budgets.forget(&peer);
        out.push(Action::Persist(StateFile::Trust));
        self.forget_node(&peer, now_ms, out);
        if self.state.outbox.remove_peer(&peer) {
            out.push(Action::Persist(StateFile::Outbox));
        }
        if self.state.address_book.remove(&peer) {
            out.push(Action::Persist(StateFile::AddressBook));
        }
        if self.state.revocations.forget_node(&peer) {
            out.push(Action::Persist(StateFile::Revocations));
        }
        out.push(Action::Notify(Notice::Revoked { peer }));
        Ok(())
    }

    fn switch_on(&mut self, now_ms: u64, out: &mut Vec<Action>) {
        self.state.settings.enabled = true;
        out.push(Action::Persist(StateFile::Settings));
        self.renew_own_record(now_ms);
    }

    fn switch_off(&mut self, now_ms: u64, out: &mut Vec<Action>) {
        let waiting: Vec<NodeId> = self.pending.keys().copied().collect();
        for peer in waiting {
            self.end_pending(peer, NetworkCode::NodeDisabled, out);
        }
        let peers: Vec<NodeId> = self.sessions.keys().copied().collect();
        for peer in peers {
            self.close_peer(peer, now_ms, out);
        }
        self.joins.clear();
        self.stop_fetching();
        self.state.settings.enabled = false;
        out.push(Action::Persist(StateFile::Settings));
    }

    fn set_addresses(&mut self, hints: Vec<AddrHint>, now_ms: u64, out: &mut Vec<Action>) {
        if let Err(error) = validate_hints(&hints) {
            refuse_command(error.code, out);
            return;
        }
        if self.own_hints.as_ref() == Some(&hints) {
            return;
        }
        self.own_hints = Some(hints);
        if self.state.settings.enabled {
            self.issue_own_record(now_ms);
            let peers: Vec<NodeId> = self.sessions.keys().copied().collect();
            for peer in peers {
                self.pump(peer, now_ms, out);
            }
        }
    }

    // ----- Time ---------------------------------------------------------

    fn tick(&mut self, jitter: u64, random: &[u8; 32], now_ms: u64, out: &mut Vec<Action>) {
        self.jitter = jitter;
        let now = now_ms / 1000;
        if self.state.address_book.prune(now) {
            out.push(Action::Persist(StateFile::AddressBook));
        }
        if self.state.invitations.prune(now) {
            out.push(Action::Persist(StateFile::Invitations));
        }
        self.renew_own_record(now_ms);
        self.expire_joins(now, out);
        self.expire_pending(now, out);
        self.close_unwanted(now_ms, out);
        self.sites_tick(random, now_ms, out);
        for peer in self.wanted_peers(now) {
            self.connect_if_due(peer, now_ms, out);
            self.pump(peer, now_ms, out);
        }
    }

    /// A random number drawn from the one of the last tick, so that several
    /// peers do not wait for exactly the same time.
    fn next_jitter(&mut self) -> u64 {
        // One step of a linear congruential generator. The low bits of its
        // state are poor and are not used.
        self.jitter = self
            .jitter
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.jitter >> 16
    }

    fn renew_own_record(&mut self, now_ms: u64) {
        let now = now_ms / 1000;
        let fresh = self
            .own_record
            .as_ref()
            .is_some_and(|(record, _)| now.saturating_add(RECORD_LIFETIME / 2) < record.expires_at);
        if !fresh {
            self.issue_own_record(now_ms);
        }
    }

    /// Signs a new address record, if the shell has said where this node can
    /// be reached.
    fn issue_own_record(&mut self, now_ms: u64) {
        let Some(hints) = self.own_hints.clone() else {
            return;
        };
        // The time makes the number grow across restarts as well.
        let last = self.own_record.as_ref().map_or(0, |(record, _)| record.seq);
        let now = now_ms / 1000;
        let record = AddressRecord {
            node: self.id(),
            seq: now_ms.max(last.saturating_add(1)),
            issued_at: now,
            expires_at: now.saturating_add(RECORD_LIFETIME),
            hints,
        };
        // Cannot fail: a record with valid addresses is small.
        if let Ok(envelope) = Envelope::seal(&self.secret, AddressRecord::KIND, &record) {
            self.own_record = Some((record, envelope));
            for session in self.sessions.values_mut() {
                session.addresses_sent = false;
            }
        }
    }

    fn expire_joins(&mut self, now: u64, out: &mut Vec<Action>) {
        let expired: Vec<(NodeId, NetworkCode)> = self
            .joins
            .iter()
            .filter_map(|(peer, joiner)| joiner.expiry(now).map(|code| (*peer, code)))
            .collect();
        for (peer, code) in expired {
            self.joins.remove(&peer);
            self.close_own_streams(&peer, Protocol::Pair, out);
            out.push(Action::Notify(Notice::PairingFailed { peer, code }));
        }
    }

    /// Ends the pairings that nobody has confirmed in time.
    fn expire_pending(&mut self, now: u64, out: &mut Vec<Action>) {
        let expired: Vec<NodeId> = self
            .pending
            .iter()
            .filter(|(_, pending)| pending.pairing.is_over(now))
            .map(|(peer, _)| *peer)
            .collect();
        for peer in expired {
            self.end_pending(peer, NetworkCode::PairingUnconfirmed, out);
        }
    }

    /// Closes connections that have lost their reason, such as that of an
    /// unknown node after the last invitation was used.
    fn close_unwanted(&mut self, now_ms: u64, out: &mut Vec<Action>) {
        let now = now_ms / 1000;
        let unwanted: Vec<NodeId> = self
            .sessions
            .keys()
            .copied()
            .filter(|peer| self.check_connection(peer, now).is_err())
            .collect();
        for peer in unwanted {
            self.close_peer(peer, now_ms, out);
        }
    }

    /// The nodes this one keeps a connection to: every trusted one, and those
    /// it is about to pair with.
    fn wanted_peers(&self, now: u64) -> Vec<NodeId> {
        let mut peers: Vec<NodeId> = self
            .state
            .trust
            .iter()
            .map(|entry| entry.node)
            .filter(|peer| self.state.trust.allows(peer, Ability::Connect, now))
            .collect();
        for peer in self.joins.keys() {
            if !peers.contains(peer) {
                peers.push(*peer);
            }
        }
        peers
    }

    // ----- Connections --------------------------------------------------

    /// Whether there may be a connection with a node, or the reason why not.
    fn check_connection(&self, peer: &NodeId, now: u64) -> Result<(), NetworkCode> {
        if self.joins.contains_key(peer) {
            return Ok(());
        }
        match self.state.trust.get(peer) {
            Some(entry) if entry.revoked_at.is_some() => Err(NetworkCode::PeerRevoked),
            Some(_) if self.state.trust.allows(peer, Ability::Connect, now) => Ok(()),
            Some(_) => Err(NetworkCode::AbilityMissing),
            None if self.can_pair_with(peer, now) => Ok(()),
            None => Err(NetworkCode::PeerUnknown),
        }
    }

    /// Whether a pairing with this node waits here, or an invitation is open
    /// that it could use.
    fn can_pair_with(&self, peer: &NodeId, now: u64) -> bool {
        if self.pending.contains_key(peer) {
            return true;
        }
        self.state.invitations.is_open(now)
            && (self.state.trust.active(peer).is_some() || self.has_room())
    }

    fn connect_if_due(&mut self, peer: NodeId, now_ms: u64, out: &mut Vec<Action>) {
        let session = self.sessions.entry(peer).or_default();
        if !session.link.is_due(now_ms) {
            return;
        }
        session.link.connecting();
        let hints = self.hints_for(&peer);
        out.push(Action::Connect { peer, hints });
    }

    /// Where a node was last known to be: a ticket is newer than any record.
    fn hints_for(&self, peer: &NodeId) -> Vec<AddrHint> {
        if let Some(joiner) = self.joins.get(peer) {
            return joiner.hints().to_vec();
        }
        self.state
            .address_book
            .get(peer)
            .map(|record| record.hints.clone())
            .unwrap_or_default()
    }

    fn connected(&mut self, peer: NodeId, path: PathKind, now_ms: u64, out: &mut Vec<Action>) {
        if let Err(code) = self.check_connection(&peer, now_ms / 1000) {
            // There is a connection now, whether or not one was known.
            self.sessions.insert(peer, Session::default());
            self.close_peer(peer, now_ms, out);
            out.push(Action::Notify(Notice::Refused { peer, code }));
            return;
        }
        let session = self.sessions.entry(peer).or_default();
        let is_new = !session.link.is_connected();
        if is_new {
            session.addresses_sent = false;
            session.reopen_ms = 0;
        }
        session.link.connected(path);
        if is_new {
            self.line_opened(peer);
        }
        self.pump(peer, now_ms, out);
    }

    fn disconnected(&mut self, peer: NodeId, now_ms: u64) {
        self.forget_streams(&peer);
        self.line_closed(&peer, now_ms);
        let wanted = self.joins.contains_key(&peer) || self.state.trust.active(&peer).is_some();
        if !wanted {
            self.sessions.remove(&peer);
            return;
        }
        let jitter = self.next_jitter();
        if let Some(session) = self.sessions.get_mut(&peer) {
            session.link.lost(now_ms, &CONNECT_BACKOFF, jitter);
        }
    }

    /// Closes everything there is with a node: each stream, then the
    /// connection or the attempt to make one.
    fn close_peer(&mut self, peer: NodeId, now_ms: u64, out: &mut Vec<Action>) {
        let streams: Vec<u64> = self
            .streams
            .iter()
            .filter(|(_, entry)| entry.remote == peer)
            .map(|(stream, _)| *stream)
            .collect();
        for stream in streams {
            out.push(Action::CloseStream { stream });
        }
        self.forget_streams(&peer);
        self.line_closed(&peer, now_ms);
        if self.sessions.remove(&peer).is_some() {
            out.push(Action::CloseConnection { peer });
        }
    }

    fn forget_streams(&mut self, peer: &NodeId) {
        self.streams.retain(|_, entry| entry.remote != *peer);
        if let Some(pending) = self.pending.get_mut(peer) {
            pending.stream = None;
        }
        self.opening.retain(|_, (remote, _)| *remote != *peer);
    }

    /// Closes the streams of this protocol that this node opened, or asked to
    /// have opened, with a node.
    fn close_own_streams(&mut self, peer: &NodeId, protocol: Protocol, out: &mut Vec<Action>) {
        let streams: Vec<u64> = self
            .streams
            .iter()
            .filter(|(_, entry)| entry.ours && entry.remote == *peer && entry.protocol == protocol)
            .map(|(stream, _)| *stream)
            .collect();
        for stream in streams {
            self.finish_stream(stream, out);
        }
        self.opening
            .retain(|_, (remote, wanted)| *remote != *peer || *wanted != protocol);
    }

    // ----- Streams ------------------------------------------------------

    /// Opens the streams that are needed with a connected node and are not
    /// there, and sends the messages that are due.
    fn pump(&mut self, peer: NodeId, now_ms: u64, out: &mut Vec<Action>) {
        let Some(session) = self.sessions.get(&peer) else {
            return;
        };
        if !session.link.is_connected() {
            return;
        }
        let may_open = now_ms >= session.reopen_ms;
        let addresses_sent = session.addresses_sent;
        if may_open && self.joins.contains_key(&peer) {
            self.open_once(peer, Protocol::Pair, out);
        }
        let now = now_ms / 1000;
        if !self.state.trust.allows(&peer, Ability::Connect, now) {
            return;
        }
        let has_revocation = self.state.revocations.next_for(&peer).is_some();
        if may_open && has_revocation && self.is_own_node(&peer) {
            self.open_once(peer, Protocol::Revoke, out);
        }
        if may_open && !addresses_sent {
            if self.records_for(&peer, now).is_empty() {
                self.mark_addresses_sent(&peer);
            } else {
                self.open_once(peer, Protocol::Address, out);
            }
        }
        if self.state.outbox.waiting(&peer) > 0 {
            if let Some(stream) = self.running_stream(&peer, Protocol::Message) {
                self.send_due_messages(peer, stream, now_ms, out);
            } else if may_open {
                self.open_once(peer, Protocol::Message, out);
            }
        }
        self.pump_sites(peer, now_ms, out);
    }

    /// Asks for a stream of this protocol, unless this node has one or has
    /// asked for one already.
    fn open_once(&mut self, peer: NodeId, protocol: Protocol, out: &mut Vec<Action>) {
        let open = self
            .streams
            .values()
            .any(|entry| entry.ours && entry.remote == peer && entry.protocol == protocol);
        let opening = self
            .opening
            .values()
            .any(|(remote, wanted)| *remote == peer && *wanted == protocol);
        if open || opening {
            return;
        }
        let token = self.next_token;
        self.next_token = self.next_token.wrapping_add(1);
        self.opening.insert(token, (peer, protocol));
        out.push(Action::OpenStream {
            peer,
            protocol: protocol.as_str().to_owned(),
            token,
        });
    }

    fn wait_to_reopen(&mut self, peer: &NodeId, now_ms: u64) {
        if let Some(session) = self.sessions.get_mut(peer) {
            session.reopen_ms = now_ms.saturating_add(REOPEN_MS);
        }
    }

    /// A stream this node asked for is open.
    fn own_stream(
        &mut self,
        stream: u64,
        remote: NodeId,
        token: Option<u64>,
        out: &mut Vec<Action>,
    ) {
        let asked = token.and_then(|token| self.opening.remove(&token));
        match asked {
            Some((peer, protocol)) if peer == remote => {
                self.streams.insert(
                    stream,
                    Stream {
                        remote,
                        protocol,
                        ours: true,
                        phase: Phase::AwaitReply,
                    },
                );
            }
            // Not wanted any more, or never asked for.
            _ => out.push(Action::CloseStream { stream }),
        }
    }

    /// Another node opened a stream.
    fn remote_stream(
        &mut self,
        stream: u64,
        remote: NodeId,
        protocol: &str,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) {
        match self.admit(&remote, protocol, now_ms) {
            Ok(protocol) => {
                self.streams.insert(
                    stream,
                    Stream {
                        remote,
                        protocol,
                        ours: false,
                        phase: Phase::Running,
                    },
                );
                if let Some(session) = self.sessions.get_mut(&remote) {
                    session.link.settled();
                }
                send(stream, &OpenReply::accepted(), out);
            }
            Err(code) => {
                // The reply is the same whatever the reason.
                send(stream, &OpenReply::refused(), out);
                out.push(Action::CloseStream { stream });
                self.report_refusal(remote, code, now_ms, out);
            }
        }
    }

    fn admit(
        &mut self,
        remote: &NodeId,
        protocol: &str,
        now_ms: u64,
    ) -> Result<Protocol, NetworkCode> {
        let known = self.state.trust.get(remote).is_some();
        let wanted = Protocol::from_text(protocol);
        if !known && wanted == Some(Protocol::Pair) && !self.limiter.allow(remote, now_ms) {
            return Err(NetworkCode::RateLimited);
        }
        let now = now_ms / 1000;
        let open_invitations = self.can_pair_with(remote, now);
        let admission = decide(remote, protocol, &self.state.trust, open_invitations, now);
        if let Admission::Refuse(code) = admission {
            return Err(code);
        }
        let protocol = wanted.ok_or(NetworkCode::ProtocolUnknown)?;
        if known {
            let open = self
                .streams
                .values()
                .filter(|entry| {
                    !entry.ours && entry.remote == *remote && entry.protocol == protocol
                })
                .count() as u64;
            if open >= self.budget_of(remote, Budget::Streams) {
                return Err(NetworkCode::StreamsOverBudget);
            }
        }
        Ok(protocol)
    }

    // ----- Budgets ------------------------------------------------------

    /// How much of something a trusted node may use.
    fn budget_of(&self, peer: &NodeId, budget: Budget) -> u64 {
        let settings = &self.state.settings;
        let limit = match budget {
            Budget::Messages => u64::from(settings.peer_messages_per_minute),
            Budget::Streams => u64::from(settings.peer_streams_per_protocol),
            Budget::BlobBytes => settings.peer_blob_bytes_per_hour,
            Budget::SiteQuestions => u64::from(settings.peer_site_questions_per_minute),
        };
        if self.is_own_node(peer) {
            limit.saturating_mul(OWN_NODE_FACTOR)
        } else {
            limit
        }
    }

    /// Counts what a node asks for. Returns whether it is within its budget.
    fn spend(&mut self, peer: &NodeId, budget: Budget, amount: u64, now_ms: u64) -> bool {
        let limit = self.budget_of(peer, budget);
        self.budgets.spend(peer, budget, amount, limit, now_ms)
    }

    /// Tells the person that something was refused; if the reason is a budget
    /// that is used up, only once in each window.
    fn report_refusal(
        &mut self,
        peer: NodeId,
        code: NetworkCode,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) {
        let is_known =
            Budget::of_code(code).is_some_and(|budget| !self.budgets.report(&peer, budget, now_ms));
        if !is_known {
            out.push(Action::Notify(Notice::Refused { peer, code }));
        }
    }

    fn frame(&mut self, stream: u64, body: &[u8], now_ms: u64, out: &mut Vec<Action>) {
        // A frame can still be on its way when its stream is closed here.
        let Some(entry) = self.streams.get(&stream).copied() else {
            return;
        };
        let peer = entry.remote;
        let result = match (entry.phase, entry.protocol, entry.ours) {
            (Phase::AwaitReply, _, _) => self.open_reply(stream, entry, body, now_ms, out),
            (Phase::Running, Protocol::Pair, true) => {
                self.pair_reply(stream, peer, body, now_ms, out)
            }
            (Phase::Running, Protocol::Pair, false) => {
                self.pair_request(stream, peer, body, now_ms, out)
            }
            (Phase::Running, Protocol::Message, true) => self.acknowledged(peer, body, out),
            (Phase::Running, Protocol::Message, false) => {
                self.message(stream, peer, body, now_ms, out)
            }
            (Phase::Running, Protocol::Address, false) => {
                self.address_record(peer, body, now_ms, out)
            }
            (Phase::Running, Protocol::Ping, false) => answer_ping(stream, body, out),
            (Phase::Running, Protocol::Revoke, true) => {
                self.revocation_answered(stream, peer, body, out)
            }
            (Phase::Running, Protocol::Revoke, false) => {
                self.revocation(stream, peer, body, now_ms, out)
            }
            (Phase::Running, Protocol::Blob, true) => self.blob_reply(peer, body, now_ms, out),
            (Phase::Running, Protocol::Blob, false) => {
                self.blob_request(stream, peer, body, now_ms, out)
            }
            (Phase::Running, Protocol::Site, true) => self.site_reply(peer, body, now_ms, out),
            (Phase::Running, Protocol::Site, false) => {
                self.site_request(stream, peer, body, now_ms, out)
            }
            (Phase::Running, Protocol::Host, true) => self.host_reply(peer, body, now_ms, out),
            (Phase::Running, Protocol::Host, false) => {
                self.host_request(stream, peer, body, now_ms, out)
            }
            (Phase::Running, Protocol::Key, true) => self.key_reply(peer, body, now_ms, out),
            (Phase::Running, Protocol::Key, false) => {
                self.key_request(stream, peer, body, now_ms, out)
            }
            (Phase::Running, Protocol::Address | Protocol::Ping, true) => Err(NetworkError::new(
                NetworkCode::FrameInvalid,
                "nothing is expected on this stream",
            )),
        };
        if let Err(error) = result {
            self.streams.remove(&stream);
            self.pending_stream_closed(stream);
            out.push(Action::CloseStream { stream });
            self.report_refusal(peer, error.code, now_ms, out);
            if entry.ours {
                self.wait_to_reopen(&peer, now_ms);
                self.line_broken(&peer, entry.protocol, now_ms);
            }
        }
    }

    /// The other node says whether it accepts a stream of this one.
    fn open_reply(
        &mut self,
        stream: u64,
        entry: Stream,
        body: &[u8],
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let peer = entry.remote;
        let reply: OpenReply = decode_body(body)?;
        if reply.v != OPEN_VERSION {
            return Err(NetworkError::new(
                NetworkCode::FrameInvalid,
                "the reply has an unknown version",
            ));
        }
        if !reply.ok {
            if entry.protocol == Protocol::Pair {
                self.end_join(stream, peer, NetworkCode::PairRefused, now_ms, out);
                return Ok(());
            }
            if entry.protocol == Protocol::Host {
                // It hosts nothing for this node, and is not asked again soon.
                self.offer_ended(&peer, now_ms, out);
            }
            return Err(NetworkError::new(
                NetworkCode::PeerRefused,
                format!("node {peer} refused {}", entry.protocol),
            ));
        }
        if let Some(open) = self.streams.get_mut(&stream) {
            open.phase = Phase::Running;
        }
        if let Some(session) = self.sessions.get_mut(&peer) {
            session.link.settled();
        }
        match entry.protocol {
            Protocol::Pair => self.send_pair_request(stream, peer, out)?,
            Protocol::Address => self.send_records(stream, peer, now_ms, out),
            Protocol::Revoke => self.send_next_revocation(stream, peer, out),
            Protocol::Message => {
                self.state.outbox.restart(&peer);
                self.send_due_messages(peer, stream, now_ms, out);
            }
            Protocol::Blob | Protocol::Site | Protocol::Host | Protocol::Key => {
                self.pump_sites(peer, now_ms, out);
            }
            Protocol::Ping => {}
        }
        Ok(())
    }

    // ----- Pairing ------------------------------------------------------

    fn send_pair_request(
        &mut self,
        stream: u64,
        peer: NodeId,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let Some(joiner) = self.joins.get_mut(&peer) else {
            return Err(ticket_expired());
        };
        let request = joiner.request(&peer, &self.label)?;
        send(stream, &request, out);
        Ok(())
    }

    /// This node invited, and another one presents its proof.
    fn pair_request(
        &mut self,
        stream: u64,
        peer: NodeId,
        body: &[u8],
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let request: PairRequest = decode_body(body)?;
        if self.pending.contains_key(&peer) {
            self.pair_again(stream, peer, &request, now_ms, out);
            return Ok(());
        }
        let own = self.id();
        let now = now_ms / 1000;
        let answer = self
            .state
            .invitations
            .answer(&own, &peer, &request, &self.label, now);
        out.push(Action::Persist(StateFile::Invitations));
        match answer.outcome {
            Ok(Proved::Trusted(outcome)) => {
                self.trust_node(outcome.entry.clone(), false, out)?;
                send(stream, &answer.reply, out);
                self.finish_stream(stream, out);
                self.paired(outcome, now_ms, out);
            }
            Ok(Proved::Waiting(pairing)) => {
                send(stream, &answer.reply, out);
                out.push(waiting_notice(pairing.shown()));
                let pending = Pending {
                    pairing,
                    stream: Some(stream),
                    confirmed: false,
                };
                self.pending.insert(peer, pending);
            }
            Err(error) => {
                send(stream, &answer.reply, out);
                self.finish_stream(stream, out);
                out.push(Action::Notify(Notice::PairingFailed {
                    peer,
                    code: error.code,
                }));
            }
        }
        Ok(())
    }

    /// A node whose pairing waits here is back after its connection or its
    /// stream was lost.
    fn pair_again(
        &mut self,
        stream: u64,
        peer: NodeId,
        request: &PairRequest,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) {
        let Some(pending) = self.pending.get_mut(&peer) else {
            return;
        };
        if !pending.pairing.is_repeated_by(request) {
            // It has the ticket of another invitation, perhaps. One pairing
            // at a time, or the person could confirm what they did not see.
            // The other invitation stays as it is.
            send(stream, &PairReply::refused(), out);
            self.finish_stream(stream, out);
            out.push(Action::Notify(Notice::Refused {
                peer,
                code: NetworkCode::ProofInvalid,
            }));
            return;
        }
        let earlier = pending.stream.replace(stream);
        let confirmed = pending.confirmed;
        let waiting = pending.pairing.waiting_reply();
        if let Some(earlier) = earlier.filter(|earlier| *earlier != stream) {
            self.finish_stream(earlier, out);
        }
        if confirmed {
            if let Err(error) = self.confirm_pairing(peer, now_ms, out) {
                self.end_pending(peer, error.code, out);
            }
        } else {
            send(stream, &waiting, out);
        }
    }

    fn pending_stream_closed(&mut self, stream: u64) {
        for pending in self.pending.values_mut() {
            if pending.stream == Some(stream) {
                pending.stream = None;
            }
        }
    }

    /// The person has compared the digits.
    fn confirm_pairing(
        &mut self,
        peer: NodeId,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let now = now_ms / 1000;
        if self.pending.contains_key(&peer) && self.state.trust.active(&peer).is_none() {
            self.check_room()?;
        }
        let Some(pending) = self.pending.get_mut(&peer) else {
            return Err(no_pairing(&peer));
        };
        if pending.pairing.is_over(now) {
            self.end_pending(peer, NetworkCode::PairingUnconfirmed, out);
            return Ok(());
        }
        let Some(stream) = pending.stream else {
            pending.confirmed = true;
            return Ok(());
        };
        let (outcome, accept) = pending.pairing.clone().confirm(now);
        // Trusted here first, so that the other node never trusts one that
        // does not trust it.
        self.trust_node(outcome.entry.clone(), false, out)?;
        self.pending.remove(&peer);
        send(stream, &accept, out);
        self.finish_stream(stream, out);
        self.paired(outcome, now_ms, out);
        Ok(())
    }

    /// The person does not want this node.
    fn reject_pairing(
        &mut self,
        peer: NodeId,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        if !self.end_pending(peer, NetworkCode::PairingRejected, out) {
            return Err(no_pairing(&peer));
        }
        if self.check_connection(&peer, now_ms / 1000).is_err() {
            self.close_peer(peer, now_ms, out);
        }
        Ok(())
    }

    /// Ends a pairing that waits here, without trust. Returns whether there
    /// was one.
    fn end_pending(&mut self, peer: NodeId, code: NetworkCode, out: &mut Vec<Action>) -> bool {
        let Some(pending) = self.pending.remove(&peer) else {
            return false;
        };
        if let Some(stream) = pending.stream {
            send(stream, &PairReply::refused(), out);
            self.finish_stream(stream, out);
        }
        out.push(Action::Notify(Notice::PairingFailed { peer, code }));
        true
    }

    /// This node uses a ticket, and the inviter has answered.
    fn pair_reply(
        &mut self,
        stream: u64,
        peer: NodeId,
        body: &[u8],
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let reply: PairReply = decode_body(body)?;
        if matches!(reply, PairReply::Waiting { .. }) {
            return self.pair_waiting(stream, peer, &reply, now_ms, out);
        }
        let Some(joiner) = self.joins.remove(&peer) else {
            return Err(ticket_expired());
        };
        match joiner.finish(&peer, &reply, now_ms / 1000) {
            Ok(outcome) => {
                // The person used a ticket of this very node, which is the
                // one thing that brings back a node that was revoked.
                self.trust_node(outcome.entry.clone(), true, out)?;
                self.finish_stream(stream, out);
                self.paired(outcome, now_ms, out);
            }
            Err(error) => self.end_join(stream, peer, error.code, now_ms, out),
        }
        Ok(())
    }

    /// This node uses a ticket, and the inviter's person is being asked.
    fn pair_waiting(
        &mut self,
        stream: u64,
        peer: NodeId,
        reply: &PairReply,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let Some(joiner) = self.joins.get_mut(&peer) else {
            return Err(ticket_expired());
        };
        match joiner.wait(&peer, reply, now_ms / 1000) {
            Ok(Some(shown)) => out.push(waiting_notice(shown)),
            Ok(None) => {}
            Err(error) => self.end_join(stream, peer, error.code, now_ms, out),
        }
        Ok(())
    }

    /// A pairing this node asked for has failed for good.
    fn end_join(
        &mut self,
        stream: u64,
        peer: NodeId,
        code: NetworkCode,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) {
        self.joins.remove(&peer);
        self.finish_stream(stream, out);
        if self.check_connection(&peer, now_ms / 1000).is_err() {
            self.close_peer(peer, now_ms, out);
        }
        out.push(Action::Notify(Notice::PairingFailed { peer, code }));
    }

    /// Puts a node that has paired on the trust list. `again` is for the one
    /// case that brings back a revoked one ([`TrustStore::reinstate`]).
    fn trust_node(
        &mut self,
        entry: TrustEntry,
        again: bool,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let peer = entry.node;
        let read_sealed = self.state.trust.reads_sealed(&peer);
        if again {
            self.state.trust.reinstate(entry)?;
        } else {
            self.state.trust.add(entry)?;
        }
        // It may have been a node with more abilities until now.
        self.trust_changed(&peer, read_sealed, false, out);
        out.push(Action::Persist(StateFile::Trust));
        Ok(())
    }

    fn paired(&mut self, outcome: PairOutcome, now_ms: u64, out: &mut Vec<Action>) {
        let peer = outcome.entry.node;
        // An earlier revocation of this node is not to go out any more.
        let mut changed = self.state.revocations.withdraw(&peer);
        if outcome.entry.role != Role::OwnNode {
            changed |= self.state.revocations.forget_node(&peer);
        }
        if changed {
            out.push(Action::Persist(StateFile::Revocations));
        }
        out.push(Action::Notify(Notice::Paired {
            peer,
            label: outcome.entry.label,
            role: outcome.entry.role,
            short_code: outcome.short_code,
        }));
        self.pump(peer, now_ms, out);
    }

    /// Closes a stream that has done its work.
    fn finish_stream(&mut self, stream: u64, out: &mut Vec<Action>) {
        self.streams.remove(&stream);
        out.push(Action::CloseStream { stream });
    }

    // ----- Revocations --------------------------------------------------

    /// Sends the next revocation the other node has to know of, one at a time,
    /// and closes the stream after the last one.
    fn send_next_revocation(&mut self, stream: u64, peer: NodeId, out: &mut Vec<Action>) {
        match self.state.revocations.next_for(&peer) {
            Some(envelope) => send(stream, envelope, out),
            None => self.finish_stream(stream, out),
        }
    }

    /// Another node of this person has dealt with a revocation.
    fn revocation_answered(
        &mut self,
        stream: u64,
        peer: NodeId,
        body: &[u8],
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let ack: RevocationAck = decode_body(body)?;
        let Some(subject) = self.state.revocations.answered(&peer, &ack.id) else {
            return Err(NetworkError::new(
                NetworkCode::FrameInvalid,
                "the answer is about no revocation that waits",
            ));
        };
        out.push(Action::Persist(StateFile::Revocations));
        out.push(Action::Notify(Notice::RevocationDelivered {
            peer,
            subject,
            applied: ack.applied,
        }));
        self.send_next_revocation(stream, peer, out);
        Ok(())
    }

    /// Another node says that it has revoked one.
    fn revocation(
        &mut self,
        stream: u64,
        peer: NodeId,
        body: &[u8],
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let envelope: Envelope = decode_body(body)?;
        let revocation = open_revocation(&envelope)?;
        if revocation.issuer != peer {
            return Err(NetworkError::new(
                NetworkCode::RecordSigner,
                format!("node {peer} passed on a revocation of another node"),
            ));
        }
        let applied = if self.is_own_node(&peer) {
            self.take_revocation(&revocation, now_ms, out)
        } else {
            out.push(Action::Notify(Notice::Refused {
                peer,
                code: NetworkCode::RevocationRefused,
            }));
            false
        };
        // The revoked node may be the one at the other end.
        if self.streams.contains_key(&stream) {
            let id = envelope.id();
            send(stream, &RevocationAck { id, applied }, out);
        }
        Ok(())
    }

    /// Acts on a revocation of another node of this person. Returns whether
    /// the revoked node is not trusted here after that.
    fn take_revocation(
        &mut self,
        revocation: &Revocation,
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> bool {
        let subject = revocation.subject;
        let by = revocation.issuer;
        if subject == self.id() {
            // Nothing to do here but to say so.
            out.push(Action::Notify(Notice::RevokedByOwnNode {
                peer: subject,
                by,
                own_node: true,
            }));
            return false;
        }
        let Some(entry) = self.state.trust.get(&subject) else {
            return true;
        };
        let is_active = entry.revoked_at.is_none();
        let own_node = entry.role == Role::OwnNode;
        if is_active
            && !self
                .state
                .revocations
                .is_current(revocation, entry.added_at)
        {
            out.push(Action::Notify(Notice::Refused {
                peer: by,
                code: NetworkCode::RevocationOld,
            }));
            return false;
        }
        if is_active && self.drop_peer(subject, now_ms, out).is_ok() {
            out.push(Action::Notify(Notice::RevokedByOwnNode {
                peer: subject,
                by,
                own_node,
            }));
        }
        if self.state.revocations.remember(revocation) {
            out.push(Action::Persist(StateFile::Revocations));
        }
        true
    }

    // ----- Addresses ----------------------------------------------------

    /// The records a node is to have: that of this node, and, for a node of
    /// the same person, those of the other trusted nodes.
    fn records_for(&self, peer: &NodeId, now: u64) -> Vec<Envelope> {
        let mut records: Vec<Envelope> = self
            .own_record
            .iter()
            .map(|(_, envelope)| envelope.clone())
            .collect();
        if self.is_own_node(peer) {
            for (record, envelope) in self.state.address_book.iter() {
                let trusted = self.state.trust.active(&record.node).is_some();
                if trusted && record.node != *peer && now < record.expires_at {
                    records.push(envelope.clone());
                }
            }
        }
        records
    }

    fn is_own_node(&self, peer: &NodeId) -> bool {
        self.state
            .trust
            .active(peer)
            .is_some_and(|entry| entry.role == Role::OwnNode)
    }

    fn mark_addresses_sent(&mut self, peer: &NodeId) {
        if let Some(session) = self.sessions.get_mut(peer) {
            session.addresses_sent = true;
        }
    }

    /// Sends the records, one in each frame, and closes the stream.
    fn send_records(&mut self, stream: u64, peer: NodeId, now_ms: u64, out: &mut Vec<Action>) {
        for envelope in self.records_for(&peer, now_ms / 1000) {
            send(stream, &envelope, out);
        }
        self.mark_addresses_sent(&peer);
        self.finish_stream(stream, out);
    }

    /// Another node sends a record, its own or one it passes on.
    fn address_record(
        &mut self,
        peer: NodeId,
        body: &[u8],
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let envelope: Envelope = decode_body(body)?;
        let subject = envelope.claimed_signer();
        if subject != peer {
            if !self.is_own_node(&peer) {
                return Err(NetworkError::new(
                    NetworkCode::RecordSigner,
                    format!("node {peer} may not pass on records of others"),
                ));
            }
            // The other node of this person may know nodes this one does not.
            if self.state.trust.active(&subject).is_none() {
                return Ok(());
            }
        }
        if self.state.address_book.insert(&envelope, now_ms / 1000)? {
            out.push(Action::Persist(StateFile::AddressBook));
            self.pass_on(peer, subject, now_ms, out);
        }
        Ok(())
    }

    /// Lets the other nodes of this person know of a new record. A record is
    /// passed on only when it is new here, so it does not go round for ever.
    fn pass_on(&mut self, from: NodeId, subject: NodeId, now_ms: u64, out: &mut Vec<Action>) {
        let peers: Vec<NodeId> = self
            .sessions
            .keys()
            .copied()
            .filter(|peer| *peer != from && *peer != subject && self.is_own_node(peer))
            .collect();
        for peer in peers {
            if let Some(session) = self.sessions.get_mut(&peer) {
                session.addresses_sent = false;
            }
            self.pump(peer, now_ms, out);
        }
    }

    // ----- Messages -----------------------------------------------------

    /// The stream of this protocol that this node opened and the other one
    /// accepted.
    fn running_stream(&self, peer: &NodeId, protocol: Protocol) -> Option<u64> {
        self.streams
            .iter()
            .find(|(_, entry)| {
                entry.ours
                    && entry.remote == *peer
                    && entry.protocol == protocol
                    && entry.phase == Phase::Running
            })
            .map(|(stream, _)| *stream)
    }

    fn send_due_messages(&mut self, peer: NodeId, stream: u64, now_ms: u64, out: &mut Vec<Action>) {
        let jitter = self.next_jitter();
        let messages = self
            .state
            .outbox
            .due(&peer, now_ms, &RESEND_BACKOFF, jitter);
        for message in messages {
            send(stream, &message, out);
        }
    }

    /// A message arrives.
    fn message(
        &mut self,
        stream: u64,
        peer: NodeId,
        body: &[u8],
        now_ms: u64,
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        if !self.spend(&peer, Budget::Messages, 1, now_ms) {
            // Not acknowledged, so the other node sends it again later.
            self.report_refusal(peer, NetworkCode::MessagesOverBudget, now_ms, out);
            return Ok(());
        }
        let message: Message = decode_body(body)?;
        message.validate()?;
        if message.from != peer || message.to != self.id() {
            return Err(NetworkError::new(
                NetworkCode::MessageMisaddressed,
                format!("node {peer} sent a message that is not from it to this node"),
            ));
        }
        // The abilities may have changed since the stream was opened.
        let now = now_ms / 1000;
        if !self.state.trust.allows(&peer, Ability::Message, now) {
            return Err(NetworkError::new(
                NetworkCode::AbilityMissing,
                format!("node {peer} may not send messages"),
            ));
        }
        let ack = Ack {
            id: message.id.clone(),
        };
        if self.state.inbox.accept(&message) {
            out.push(Action::Deliver(message));
            out.push(Action::Persist(StateFile::Inbox));
        }
        send(stream, &ack, out);
        Ok(())
    }

    /// The other node has a message of this one.
    fn acknowledged(
        &mut self,
        peer: NodeId,
        body: &[u8],
        out: &mut Vec<Action>,
    ) -> Result<(), NetworkError> {
        let ack: Ack = decode_body(body)?;
        if self.state.outbox.on_ack(&peer, &ack.id) {
            out.push(Action::Persist(StateFile::Outbox));
            out.push(Action::Notify(Notice::MessageAcknowledged {
                peer,
                id: ack.id,
            }));
        }
        Ok(())
    }
}

fn refuse_command(code: NetworkCode, out: &mut Vec<Action>) {
    out.push(Action::Notify(Notice::CommandRefused { code }));
}

fn waiting_notice(shown: WaitingPeer) -> Action {
    Action::Notify(Notice::PairingWaiting {
        peer: shown.peer,
        label: shown.label,
        role: shown.role,
        short_code: shown.short_code,
    })
}

fn ticket_expired() -> NetworkError {
    NetworkError::new(
        NetworkCode::InvitationExpired,
        "the ticket expired in the meantime",
    )
}

fn no_pairing(peer: &NodeId) -> NetworkError {
    NetworkError::new(
        NetworkCode::PairingUnknown,
        format!("no pairing with node {peer} waits to be confirmed"),
    )
}

fn answer_ping(stream: u64, body: &[u8], out: &mut Vec<Action>) -> Result<(), NetworkError> {
    let ping: Ping = decode_body(body)?;
    send(stream, &ping, out);
    Ok(())
}

/// Sends a value as a frame. Everything this node sends is far below the
/// limit of a frame; if it were not, the stream would be closed.
fn send<T: Serialize>(stream: u64, value: &T, out: &mut Vec<Action>) {
    match encode_body(value) {
        Ok(body) => out.push(Action::SendFrame { stream, body }),
        Err(_) => out.push(Action::CloseStream { stream }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blobstore::MemoryStore;
    use crate::testing::{Scratch, secret};

    const NOW_MS: u64 = 1_800_000_000_000;

    fn peer(number: u8) -> NodeId {
        secret(number).node_id()
    }

    /// Node 1, switched on, with a trusted node 2 of the given role.
    fn node(role: Role) -> Node {
        let mut state = NodeState::default();
        state.settings.enabled = true;
        for (number, role) in [(2, role), (3, Role::Peer)] {
            let entry = TrustEntry {
                node: peer(number),
                label: String::new(),
                role,
                abilities: vec![Ability::Connect, Ability::Message],
                added_at: 0,
                revoked_at: None,
                domain: None,
            };
            state.trust.add(entry).expect("added");
        }
        Node::new(secret(1), "one", state, Box::new(MemoryStore::new()))
    }

    fn connect(node: &mut Node, number: u8) -> Vec<Action> {
        let event = Event::Connected {
            peer: peer(number),
            path: PathKind::Direct,
        };
        node.handle(event, NOW_MS)
    }

    fn open(node: &mut Node, number: u8, stream: u64, protocol: Protocol) -> Vec<Action> {
        let event = Event::StreamOpened {
            stream,
            remote: peer(number),
            protocol: protocol.as_str().to_owned(),
            by_remote: true,
            token: None,
        };
        node.handle(event, NOW_MS)
    }

    fn frame<T: Serialize>(node: &mut Node, stream: u64, value: &T) -> Vec<Action> {
        let body = encode_body(value).expect("encoded");
        node.handle(Event::Frame { stream, body }, NOW_MS)
    }

    fn sealed_record(number: u8) -> Envelope {
        let record = AddressRecord {
            node: peer(number),
            seq: 1,
            issued_at: NOW_MS / 1000,
            expires_at: NOW_MS / 1000 + 60,
            hints: Vec::new(),
        };
        Envelope::seal(&secret(number), AddressRecord::KIND, &record).expect("sealed")
    }

    #[test]
    fn a_ping_comes_back() {
        let mut node = node(Role::Peer);
        connect(&mut node, 2);
        let body = encode_body(&OpenReply::accepted()).expect("encoded");
        assert_eq!(
            open(&mut node, 2, 7, Protocol::Ping),
            vec![Action::SendFrame { stream: 7, body }]
        );
        let ping = Ping { v: 1, nonce: 42 };
        let body = encode_body(&ping).expect("encoded");
        assert_eq!(
            frame(&mut node, 7, &ping),
            vec![Action::SendFrame { stream: 7, body }]
        );
        // A frame that is no ping closes the stream, and what comes after it
        // is not looked at.
        let actions = frame(&mut node, 7, &"ping");
        assert!(actions.contains(&Action::CloseStream { stream: 7 }));
        assert_eq!(frame(&mut node, 7, &ping), Vec::new());
    }

    #[test]
    fn the_debug_form_of_a_frame_does_not_show_its_body() {
        let body = b"a secret".to_vec();
        let event = Event::Frame {
            stream: 7,
            body: body.clone(),
        };
        let expected = "Frame { stream: 7, bytes: 8, body: .. }";
        assert_eq!(format!("{event:?}"), expected);
        let action = Action::SendFrame { stream: 7, body };
        assert_eq!(format!("{action:?}"), format!("Send{expected}"));
        let close = Action::CloseStream { stream: 7 };
        assert_eq!(format!("{close:?}"), "CloseStream { stream: 7 }");
    }

    #[test]
    fn records_of_others_come_from_own_nodes_only() {
        for (role, kept) in [(Role::OwnNode, true), (Role::Peer, false)] {
            let mut node = node(role);
            connect(&mut node, 2);
            open(&mut node, 2, 7, Protocol::Address);
            let actions = frame(&mut node, 7, &sealed_record(3));
            let book = &node.state().address_book;
            assert_eq!(book.get(&peer(3)).is_some(), kept);
            let refused = Action::Notify(Notice::Refused {
                peer: peer(2),
                code: NetworkCode::RecordSigner,
            });
            assert_eq!(actions.contains(&refused), !kept);
        }
        // Not even an own node adds a node that is not trusted here.
        let mut node = node(Role::OwnNode);
        connect(&mut node, 2);
        open(&mut node, 2, 7, Protocol::Address);
        assert_eq!(frame(&mut node, 7, &sealed_record(4)), Vec::new());
        assert_eq!(node.state().address_book.get(&peer(4)), None);
        // Its own record is taken from everybody who is trusted.
        frame(&mut node, 7, &sealed_record(2));
        assert!(node.state().address_book.get(&peer(2)).is_some());
    }

    #[test]
    fn a_message_in_the_name_of_another_is_refused() {
        let mut node = node(Role::Peer);
        connect(&mut node, 2);
        open(&mut node, 2, 7, Protocol::Message);
        let message = Message {
            id: "0".repeat(32),
            from: peer(3),
            to: peer(1),
            sent_at: 0,
            body: "hello".to_owned(),
        };
        let actions = frame(&mut node, 7, &message);
        let refused = Action::Notify(Notice::Refused {
            peer: peer(2),
            code: NetworkCode::MessageMisaddressed,
        });
        assert_eq!(actions, vec![Action::CloseStream { stream: 7 }, refused]);
    }

    #[test]
    fn a_stream_nobody_asked_for_is_closed() {
        let mut node = node(Role::Peer);
        connect(&mut node, 2);
        let event = Event::StreamOpened {
            stream: 9,
            remote: peer(2),
            protocol: Protocol::Message.as_str().to_owned(),
            by_remote: false,
            token: Some(77),
        };
        assert_eq!(
            node.handle(event, NOW_MS),
            vec![Action::CloseStream { stream: 9 }]
        );
    }

    #[test]
    fn the_trust_list_has_a_limit() {
        let mut node = node(Role::Peer);
        node.state.settings.max_peers = 2;
        let command = Command::CreateInvitation {
            secret: PairSecret::from_bytes([9; 16]),
            role: Role::Peer,
            abilities: vec![Ability::Connect],
            label: None,
            confirm: true,
            lifetime: 600,
        };
        assert_eq!(
            node.handle(Event::Command(command), NOW_MS),
            vec![Action::Notify(Notice::CommandRefused {
                code: NetworkCode::PeerLimit
            })]
        );
    }

    #[test]
    fn the_state_survives_a_restart() {
        let scratch = Scratch::new("node-state");
        let now = NOW_MS / 1000;
        assert_eq!(
            NodeState::load(scratch.path(), now),
            Ok(NodeState::default())
        );
        let mut node = node(Role::OwnNode);
        let command = Command::SendMessage {
            id: "0".repeat(32),
            to: peer(2),
            body: "hello".to_owned(),
        };
        let actions = node.handle(Event::Command(command), NOW_MS);
        assert_eq!(actions, vec![Action::Persist(StateFile::Outbox)]);
        for &file in StateFile::all() {
            node.state().save(file, scratch.path()).expect("saved");
        }
        let loaded = NodeState::load(scratch.path(), now).expect("loaded");
        assert_eq!(&loaded, node.state());

        let path = scratch.path().join(StateFile::Inbox.as_str());
        write_atomic(&path, "{}").expect("written");
        let error = NodeState::load(scratch.path(), now).expect_err("refused");
        assert_eq!(error.code, NetworkCode::StateInvalid);
        assert!(error.detail.contains("inbox.json"), "{}", error.detail);
    }
}
