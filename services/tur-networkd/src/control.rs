// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The control protocol, version 1.
//!
//! A program of the same person talks to the daemon over a Unix socket. Both
//! sides send JSON objects, one for each line, and each line ends with a line
//! feed. Requests on one connection are answered one after the other, in their
//! order. A request line has at most [`MAX_LINE`] bytes.
//!
//! ```json
//! {"v":1,"id":7,"method":"send","params":{"to":"…","body":"Hello"}}
//! {"v":1,"id":7,"ok":true,"result":{"message_id":"…"}}
//! {"v":1,"id":7,"ok":false,"code":"TUR-NETWORK-PEER-001","message":"…"}
//! ```
//!
//! `params` may be left out for a method that takes none. A name that is not
//! in this description is an error, both in the request and in `params`. If
//! the line is so broken that its `id` cannot be read, the answer has the `id`
//! 0.
//!
//! # Methods
//!
//! | Method | Parameters | Result |
//! |---|---|---|
//! | `status` | – | [`Status`] |
//! | `enable` | – | [`Participation`] |
//! | `disable` | – | [`Participation`] |
//! | `invite` | [`Invite`] | [`Invitation`] |
//! | `join` | [`Join`] | [`Joining`] |
//! | `pairings` | – | [`Pairings`] |
//! | `confirm` | [`Confirm`] | [`Nothing`] |
//! | `reject` | [`Confirm`] | [`Nothing`] |
//! | `peers` | – | [`Peers`] |
//! | `peer_set` | [`PeerSet`] | [`Peer`] |
//! | `revoke` | [`Revoke`] | [`Nothing`] |
//! | `send` | [`Send`] | [`Sent`] |
//! | `mailbox` | [`ReadMailbox`] | [`Messages`] |
//! | `hosting` | – | [`Hosting`] |
//! | `hosting_set` | [`HostingSet`] | [`Hosting`] |
//! | `site_create` | [`SiteCreate`] | [`SiteCreated`] |
//! | `site_publish` | [`SitePublish`] | [`Operation`] |
//! | `site_list` | – | [`Sites`] |
//! | `site_status` | [`SiteName`] | [`SiteStatus`] |
//! | `site_replicate` | [`SiteReplicate`] | [`Replication`] |
//! | `site_fetch` | [`SiteFetch`] | [`Operation`] |
//! | `site_unpin` | [`SiteUnpin`] | [`Nothing`] |
//! | `site_withdraw` | [`SiteName`] | [`Nothing`] |
//! | `site_export` | [`SiteExport`] | [`Operation`] |
//! | `site_import` | [`SiteImport`] | [`Operation`] |
//! | `site_share` | [`SiteShare`] | [`SiteShared`] |
//! | `site_unshare` | [`SiteUnshare`] | [`SiteUnshared`] |
//! | `site_rotate` | [`SiteName`] | [`SiteRotated`] |
//! | `site_reseal` | [`SiteReseal`] | [`Operation`] |
//! | `site_open` | [`SiteOpen`] | [`Operation`] |
//! | `site_read_key` | [`SiteName`] | [`ReadKeyText`] |
//! | `site_read_key_take` | [`TakeReadKey`] | [`ReadKeyTaken`] |
//! | `settings` | – | [`Settings`] |
//! | `settings_set` | [`SettingsSet`] | [`Settings`] |
//! | `store` | – | [`Store`] |
//! | `operations` | – | [`Operations`] |
//! | `names_status` | – | [`NamesStatus`](crate::control_names::NamesStatus) |
//! | `names_resolve` | [`NameOnly`] | [`Resolved`](crate::control_names::Resolved) |
//! | `names_show` | [`NameOnly`] | [`Shown`](crate::control_names::Shown) |
//! | `names_history` | [`AskHistory`] | [`NameHistory`](crate::control_names::NameHistory) |
//! | `names_submit` | [`SubmitName`] | [`Decision`](crate::control_names::Decision) |
//! | `names_wait` | [`AskOperation`] | [`Decision`](crate::control_names::Decision) |
//! | `names_tracked` | – | [`TrackedList`](crate::control_names::TrackedList) |
//! | `names_offers` | [`AskOffers`] | [`Offers`](crate::control_names::Offers) |
//! | `names_state` | [`AskState`] | [`SavedState`](crate::control_names::SavedState) |
//! | `names_contacts` | – | [`ContactList`](crate::control_names::ContactList) |
//! | `names_contact_add` | [`AddContact`] | [`ContactList`](crate::control_names::ContactList) |
//! | `names_contact_remove` | [`RemoveContact`] | [`ContactList`](crate::control_names::ContactList) |
//! | `subscribe` | – | [`Nothing`], then lines of the form [`EventLine`] |
//! | `shutdown` | – | [`Nothing`], then the daemon stops |
//!
//! After `subscribe` the connection carries events only, until one side closes
//! it. A subscriber that does not keep up is disconnected. The events are
//! described in [`crate::notices`].
//!
//! While participation is switched off, `invite`, `join`, `confirm`, `reject`,
//! `send`, `site_publish`, `site_replicate`, `site_fetch`, `site_withdraw`,
//! `site_rotate` and `site_reseal` are refused with `TUR-NETWORK-NODE-009`. While it is on but the setting `listen`
//! is off, `invite` and `join` are refused with `TUR-NETWORK-DAEMON-005`.
//!
//! # Pairing
//!
//! `invite` waits for the person unless `confirm` is false: when the other
//! node has used the ticket, both sides have an entry in `pairings` with the
//! same six digits. The two people compare them, and the one who created the
//! ticket sends `confirm` or `reject`. Nobody is trusted before that.
//!
//! # Work that takes a while
//!
//! `site_publish`, `site_fetch`, `site_export`, `site_import`, `site_reseal`
//! and `site_open` answer at once with an [`Operation`] that is `running`. How
//! it goes on is told by
//! `operations`, by `site_status` for the site, and by the event `operation`
//! when it ends. The daemon answers other requests meanwhile. An operation is
//! remembered until the daemon stops or [`MAX_OPERATIONS`] newer ones exist.
//!
//! # Names
//!
//! The methods that begin with `names_` are described in
//! [`crate::control_names`]. `names_submit` and `names_wait` answer at once with
//! what is known; `names_wait` does not wait, the client asks again. They work
//! while participation is switched off, from what is on the disk.
//!
//! # Sites
//!
//! Where a site is asked for, its identifier or its name on this computer can
//! be given. Directories are absolute paths, because the daemon has another
//! working directory than the client; the daemon reads and writes them with
//! the rights of the person who runs it.
//!
//! How many hosts "answered" is the number of hosts that have answered an
//! audit of the newest version within the last day, those with the same
//! failure domain counted once. It is not the number of copies that exist.
//!
//! The ticket in the result of `invite` is a secret until it is used: whoever
//! has it can become a peer.
//!
//! # Sealed sites
//!
//! A site is sealed if `site_create` says so, and stays it. `site_publish` finds
//! out by itself. Its files, their names and its title can be read by the nodes
//! that are given the read key, and by nobody else.
//!
//! The text in the result of `site_read_key` is that key. Whoever has it can
//! read every version of its epoch for ever, and no later epoch. The daemon
//! writes it nowhere, and neither should a client.
//!
//! What cannot be undone needs `confirm`: `site_unshare`, `site_reseal`,
//! `site_unpin` if the copy is one of a sealed site that can be read here, and
//! `settings_set` if it deletes something. Without it the answer is
//! `TUR-NETWORK-CTRL-006`, its message says what would happen, and nothing has.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tur_network::message::Message;
use tur_network::record::Ability;
use tur_network::settings::HostingSealed;
use tur_network::trust::Role;
use tur_network::{ContentId, NodeId, SiteId};

use crate::control_names::{
    AddContact, AskHistory, AskOffers, AskOperation, AskState, NameOnly, RemoveContact, SubmitName,
};
use crate::errors::{Failure, ShellCode};

/// The version of the protocol.
pub const VERSION: u32 = 1;

/// The largest line a client may send, in bytes. The largest message, with
/// every character escaped, fits in.
pub const MAX_LINE: usize = 256 * 1024;

/// How many messages `mailbox` returns if the request does not say.
pub const DEFAULT_MESSAGES: u32 = 100;

/// How many messages `mailbox` returns at most.
pub const MAX_RETURNED_MESSAGES: u32 = 1_000;

/// For how many minutes an invitation is open if the request does not say.
pub const DEFAULT_MINUTES: u32 = 10;

/// For how many minutes an invitation can be open at most.
pub const MAX_MINUTES: u32 = 24 * 60;

/// How many operations the daemon remembers.
pub const MAX_OPERATIONS: usize = 32;

/// A request line. `params` belongs to the method; see [`Call`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    /// The version, [`VERSION`].
    pub v: u32,
    /// Chosen by the client, and repeated in the answer.
    pub id: u64,
    /// The name of the method.
    pub method: String,
    /// The parameters of the method.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

/// An answer line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Response {
    /// The version, [`VERSION`].
    pub v: u32,
    /// The `id` of the request.
    pub id: u64,
    /// Whether it was done.
    pub ok: bool,
    /// The result, if it was done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    /// The stable code of the reason, if it was not done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// The reason for people, if it was not done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl Response {
    /// The answer to the request `id`.
    pub fn new(id: u64, answer: Result<Value, Failure>) -> Response {
        let (result, failure) = match answer {
            Ok(result) => (Some(result), None),
            Err(failure) => (None, Some(failure)),
        };
        let (code, message) = match failure {
            Some(failure) => (Some(failure.code), Some(failure.message)),
            None => (None, None),
        };
        Response {
            v: VERSION,
            id,
            ok: result.is_some(),
            result,
            code,
            message,
        }
    }

    /// The result, or why there is none.
    ///
    /// # Errors
    ///
    /// The failure in the answer, or [`ShellCode::Internal`] if the answer is
    /// not of this version.
    pub fn into_result(self) -> Result<Value, Failure> {
        if self.v != VERSION {
            return Err(Failure::new(
                ShellCode::Internal,
                "the daemon speaks another version",
            ));
        }
        match self {
            Response {
                ok: true,
                result: Some(result),
                ..
            } => Ok(result),
            Response {
                ok: false,
                code: Some(code),
                message: Some(message),
                ..
            } => Err(Failure { code, message }),
            _ => Err(Failure::new(
                ShellCode::Internal,
                "the answer of the daemon is incomplete",
            )),
        }
    }
}

/// A line a subscriber gets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventLine {
    /// The version, [`VERSION`].
    pub v: u32,
    /// The name of the event.
    pub event: String,
    /// What there is to know about it.
    pub data: Value,
}

/// A method with its parameters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "method", content = "params", rename_all = "snake_case")]
pub enum Call {
    /// How the daemon is.
    Status(Nothing),
    /// Switch participation on. Opens the network socket if the setting
    /// `listen` is on.
    Enable(Nothing),
    /// Switch participation off. Closes every connection and the socket.
    Disable(Nothing),
    /// Create an invitation.
    Invite(Invite),
    /// Use a ticket.
    Join(Join),
    /// List the pairings that wait for a person.
    Pairings(Nothing),
    /// Trust the node that used a ticket of this one: the digits are the same.
    Confirm(Confirm),
    /// Do not trust the node that used a ticket of this one. The ticket stays
    /// used.
    Reject(Confirm),
    /// List the nodes this one trusts or has revoked.
    Peers(Nothing),
    /// Change what a trusted node may do and where it is said to be.
    PeerSet(PeerSet),
    /// Stop trusting a node, at once.
    Revoke(Revoke),
    /// Send a message.
    Send(Send),
    /// Read the messages that arrived.
    Mailbox(ReadMailbox),
    /// What is kept for others.
    Hosting(Nothing),
    /// Change whether and how much is kept for others.
    HostingSet(HostingSet),
    /// Create the key of a new site.
    SiteCreate(SiteCreate),
    /// Publish a directory as the next version of a site of this computer.
    SitePublish(SitePublish),
    /// List the sites this computer knows.
    SiteList(Nothing),
    /// Everything about one site.
    SiteStatus(SiteName),
    /// Ask for copies on other nodes.
    SiteReplicate(SiteReplicate),
    /// Fetch a site from other nodes.
    SiteFetch(SiteFetch),
    /// Give up the copy of a site that was fetched or imported.
    SiteUnpin(SiteUnpin),
    /// Withdraw every version of a site of this computer so far.
    SiteWithdraw(SiteName),
    /// Write a site to a new directory, to carry it on any medium.
    SiteExport(SiteExport),
    /// Verify a site that was exported, and take it over.
    SiteImport(SiteImport),
    /// Give a node the keys of a sealed site of this computer.
    SiteShare(SiteShare),
    /// Give a node no more keys of a sealed site of this computer.
    SiteUnshare(SiteUnshare),
    /// Publish what a sealed site has now under a new key.
    SiteRotate(SiteName),
    /// Seal everything of a sealed site again with other keys, and publish it.
    SiteReseal(SiteReseal),
    /// Write the files of a sealed site to a new directory, readable.
    SiteOpen(SiteOpen),
    /// Show the read key of a sealed site.
    SiteReadKey(SiteName),
    /// Take a read key that was shown on another computer.
    SiteReadKeyTake(TakeReadKey),
    /// The settings about sealed sites.
    Settings(Nothing),
    /// Change the settings about sealed sites.
    SettingsSet(SettingsSet),
    /// How much is stored, and why.
    Store(Nothing),
    /// List the work that takes a while.
    Operations(Nothing),
    /// How the ledger of names is.
    NamesStatus(Nothing),
    /// What a name shows.
    NamesResolve(NameOnly),
    /// Everything about a name but its history.
    NamesShow(NameOnly),
    /// What happened to a name.
    NamesHistory(AskHistory),
    /// Hand in an operation that was signed elsewhere.
    NamesSubmit(SubmitName),
    /// What became of an operation, as far as it is known now.
    NamesWait(AskOperation),
    /// The operations that are not decided.
    NamesTracked(Nothing),
    /// The names that are offered to somebody.
    NamesOffers(AskOffers),
    /// The whole verified state, for making operations offline.
    NamesState(AskState),
    /// The addresses of witnesses.
    NamesContacts(Nothing),
    /// Add the address of a witness, or replace it.
    NamesContactAdd(AddContact),
    /// Forget the address of a witness.
    NamesContactRemove(RemoveContact),
    /// Be told what happens.
    Subscribe(Nothing),
    /// Stop the daemon.
    Shutdown(Nothing),
}

/// No parameters, or an empty result.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Nothing {}

/// The parameters of `invite`. The other node may then connect and send
/// messages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Invite {
    /// Whose node is invited: `own-node` or `peer`.
    pub role: Role,
    /// What to call it here. Without a label it is what it calls itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// For how many minutes, from 1 to [`MAX_MINUTES`]. Without a number,
    /// [`DEFAULT_MINUTES`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minutes: Option<u32>,
    /// Whether a node that uses the ticket has to wait until the person here
    /// has compared the digits and sent `confirm`. True if it is left out.
    /// False means that whoever has the ticket first is trusted.
    #[serde(default = "yes")]
    pub confirm: bool,
}

fn yes() -> bool {
    true
}

/// The parameters of `join`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Join {
    /// The ticket, as `invite` returned it on the other computer.
    pub ticket: String,
    /// Whose node the other one is: `own-node` or `peer`.
    pub role: Role,
}

/// Leaves the ticket out, because it is a secret.
impl std::fmt::Debug for Join {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Join")
            .field("role", &self.role)
            .finish_non_exhaustive()
    }
}

/// The parameters of `confirm` and `reject`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Confirm {
    /// The identifier of the node, as in `pairings`.
    pub node: String,
}

/// The parameters of `peer_set`. What is left out stays as it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PeerSet {
    /// The identifier of the node.
    pub node: String,
    /// Everything it may do from now on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub abilities: Option<Vec<Ability>>,
    /// Its failure domain: a word for what it shares its fate with, such as
    /// the house it is in. An empty text removes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
}

/// The parameters of `hosting_set`. What is left out stays as it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostingSet {
    /// Whether to keep sites for nodes with the ability `blob-store`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// How many bytes to keep for all of them together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota_bytes: Option<u64>,
    /// How many bytes to keep for each of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per_peer_bytes: Option<u64>,
}

/// The parameters of `site_create`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteCreate {
    /// What to call it on this computer: 1 to 63 characters of a-z, 0-9 and -.
    pub name: String,
    /// The title others will see, at most 80 characters. Without one it is
    /// empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Whether the site is sealed. It cannot be changed later.
    #[serde(default)]
    pub sealed: bool,
}

/// The parameters of `site_publish`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SitePublish {
    /// The site.
    pub site: String,
    /// The directory. Every file in it is published, hidden ones too. Symbolic
    /// links are refused.
    pub directory: String,
    /// A new title. Without one the site keeps the title it has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// The parameters of a method that is about one site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteName {
    /// The site.
    pub site: String,
}

/// The parameters of `site_replicate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteReplicate {
    /// The site, which has to be published here.
    pub site: String,
    /// How many copies, from 0 to 32.
    pub copies: u8,
}

/// The parameters of `site_unpin`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteUnpin {
    /// The site.
    pub site: String,
    /// The person knows that the read keys of a sealed site go with the copy.
    #[serde(default)]
    pub confirm: bool,
}

/// The parameters of `site_fetch`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteFetch {
    /// The site.
    pub site: String,
    /// The only node to ask. Without one, every trusted node is asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
}

/// The parameters of `site_export`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteExport {
    /// The site.
    pub site: String,
    /// A directory that is empty or does not exist.
    pub directory: String,
}

/// The parameters of `site_import`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteImport {
    /// The directory that `site_export` has written.
    pub directory: String,
    /// Of a sealed site, take the version in the package even if it cannot be
    /// read here and the one that is here can.
    #[serde(default)]
    pub replace_readable: bool,
}

/// The parameters of `site_share`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteShare {
    /// The site, which has to be a sealed one that is published here.
    pub site: String,
    /// The identifier of the node, which has to be trusted.
    pub node: String,
}

/// The parameters of `site_unshare`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteUnshare {
    /// The site.
    pub site: String,
    /// The identifier of the node.
    pub node: String,
    /// The person knows what the node keeps.
    #[serde(default)]
    pub confirm: bool,
}

/// The parameters of `site_reseal`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteReseal {
    /// The site.
    pub site: String,
    /// The directory with its files. Without one it is that of the last
    /// version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directory: Option<String>,
    /// The person knows what it costs.
    #[serde(default)]
    pub confirm: bool,
}

/// The parameters of `site_open`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteOpen {
    /// The site.
    pub site: String,
    /// A directory that does not exist. Only its owner can enter it.
    pub directory: String,
}

/// The parameters of `site_read_key_take`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TakeReadKey {
    /// The text, as `site_read_key` returned it on the other computer.
    pub text: String,
}

/// Leaves the text out, because it is a key.
impl std::fmt::Debug for TakeReadKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TakeReadKey").finish_non_exhaustive()
    }
}

/// The parameters of `settings_set`. What is left out stays as it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingsSet {
    /// Whether to ask for the read keys of sealed sites and to keep them. False
    /// deletes those that others have given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sealed_keys: Option<bool>,
    /// For whom sealed sites are hosted. If that is fewer than before, the
    /// copies for the others are deleted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hosting_sealed: Option<HostingSealed>,
    /// The person knows what is deleted.
    #[serde(default)]
    pub confirm: bool,
}

/// The parameters of `revoke`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Revoke {
    /// The identifier of the node.
    pub node: String,
}

/// The parameters of `send`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Send {
    /// The identifier of the node the message is for.
    pub to: String,
    /// The text, at most 16 KiB.
    pub body: String,
}

/// Leaves the text of the message out.
impl std::fmt::Debug for Send {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Send")
            .field("to", &self.to)
            .finish_non_exhaustive()
    }
}

/// The parameters of `mailbox`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadMailbox {
    /// Remove the messages that are returned.
    #[serde(default)]
    pub clear: bool,
    /// How many messages to return, the oldest first, from 1 to
    /// [`MAX_RETURNED_MESSAGES`]. Without a number, [`DEFAULT_MESSAGES`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

/// The result of `status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Status {
    /// The version of the daemon.
    pub version: String,
    /// The identifier of this node.
    pub node: NodeId,
    /// The short form of the identifier.
    pub fingerprint: String,
    /// Whether participation is switched on.
    pub enabled: bool,
    /// The setting `listen`.
    pub listen: bool,
    /// The addresses of the open network sockets. Empty means that there is
    /// none.
    pub listening: Vec<String>,
    /// What this node tells its peers about where it can be reached: direct
    /// addresses, and the relay it is connected to.
    pub addresses: Vec<String>,
    /// The relays in the settings.
    pub relays: Vec<String>,
    /// Every trusted node, and every other node there is a connection with.
    pub peers: Vec<PeerStatus>,
    /// How many messages the mailbox holds.
    pub mailbox: u64,
    /// How many messages were dropped because the mailbox was full, since the
    /// daemon was started.
    pub mailbox_dropped: u64,
    /// The state files that could not be written. The daemon tries again every
    /// second. If it is stopped before it succeeds, what changed is lost.
    pub unsaved: Vec<String>,
    /// The code of the reason why there is no network socket although there
    /// should be one.
    pub bind_failure: Option<String>,
    /// Where the gateway for browsers listens, if there is one.
    pub gateway: Option<String>,
    /// How many pairings wait for a person.
    pub pairings: u64,
    /// How many operations are running.
    pub operations: u64,
    /// How many streams were given up because the other node read too slowly,
    /// since the daemon was started.
    pub slow_streams: u64,
}

/// One node in the result of `status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PeerStatus {
    /// Its identifier.
    pub node: NodeId,
    /// The short form of the identifier.
    pub fingerprint: String,
    /// What it is called here. Empty for a node that is not trusted.
    pub label: String,
    /// Whether it is trusted. A node that is about to pair is not, yet.
    pub trusted: bool,
    /// The state of the connection.
    pub link: Link,
    /// How the bytes travel, if there is a connection.
    pub path: Option<Path>,
    /// Since when there is a connection, in Unix milliseconds.
    pub since_ms: Option<u64>,
    /// How many streams are open on it.
    pub streams: u64,
    /// How many messages to it are not acknowledged.
    pub outbox: u64,
}

/// The state of a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Link {
    /// There is one.
    Connected,
    /// An attempt is being made.
    Connecting,
    /// There is none. If the node is trusted, another attempt will follow.
    Disconnected,
}

/// How the bytes of a connection travel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Path {
    /// Straight from one node to the other.
    Direct,
    /// Through a relay, which cannot read them.
    Relayed,
    /// The transport does not say, or not yet.
    Unknown,
}

/// The result of `enable` and `disable`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Participation {
    /// Whether participation is switched on.
    pub enabled: bool,
    /// The setting `listen`. While it is off, no network socket is opened and
    /// no other node is reached, even if `enabled` is on.
    pub listen: bool,
    /// The addresses of the open network sockets.
    pub listening: Vec<String>,
}

/// The result of `invite`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Invitation {
    /// The text to give to the other person. A secret until it is used.
    pub ticket: String,
    /// Until when it can be used, in Unix seconds.
    pub expires_at: u64,
    /// How many addresses of this node are in the ticket. With none, the other
    /// node cannot find this one.
    pub addresses: u64,
}

/// Leaves the ticket out, because it is a secret.
impl std::fmt::Debug for Invitation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Invitation")
            .field("expires_at", &self.expires_at)
            .field("addresses", &self.addresses)
            .finish_non_exhaustive()
    }
}

/// The result of `join`. Pairing goes on in the background: `pairings` and the
/// event `pairing_waiting` have the digits while the other person has to
/// confirm it, and its end is one of the events `paired` and `pairing_failed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Joining {
    /// The node that created the ticket.
    pub node: NodeId,
}

/// The result of `pairings`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pairings {
    /// Those that wait.
    pub pairings: Vec<Pairing>,
}

/// A pairing that waits for a person, here or at the other computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pairing {
    /// The other node.
    pub node: NodeId,
    /// The short form of its identifier.
    pub fingerprint: String,
    /// What it will be called here.
    pub label: String,
    /// What it will be here.
    pub role: Role,
    /// The six digits that have to be the same on both sides.
    pub short_code: String,
    /// For how many seconds it has been waiting.
    pub age: u64,
    /// Whether this is the side that confirms it. If not, the other person has
    /// to.
    pub confirm_here: bool,
    /// It was confirmed here while the other node was not connected. It is done
    /// when that node comes back.
    pub confirmed: bool,
}

/// The result of `peers`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Peers {
    /// The nodes.
    pub peers: Vec<Peer>,
}

/// One node in the result of `peers`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Peer {
    /// Its identifier.
    pub node: NodeId,
    /// The short form of the identifier.
    pub fingerprint: String,
    /// What it is called here.
    pub label: String,
    /// Whose node it is.
    pub role: Role,
    /// When it was added, in Unix seconds.
    pub added_at: u64,
    /// When it was revoked, in Unix seconds, if it was.
    pub revoked_at: Option<u64>,
    /// The code both people can compare to be sure that nobody is in between.
    /// Known only until the daemon stops.
    pub short_code: Option<String>,
    /// What it may do here.
    pub abilities: Vec<Ability>,
    /// Its failure domain, if the person has given it one.
    pub domain: Option<String>,
    /// If another node of the same person has revoked it, that node. Known only
    /// until the daemon stops.
    pub revoked_by: Option<NodeId>,
    /// How many wrong blobs it has sent since the daemon was started.
    pub wrong_blobs: u32,
}

/// The result of `hosting` and `hosting_set`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hosting {
    /// Whether anything is kept for others.
    pub enabled: bool,
    /// How many bytes may be used for all of them together.
    pub quota_bytes: u64,
    /// How many bytes may be used for each of them.
    pub per_peer_bytes: u64,
    /// How many bytes are used.
    pub used_bytes: u64,
    /// What is kept.
    pub sites: Vec<Pinned>,
}

/// The result of `store`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Store {
    /// How many bytes are stored.
    pub bytes: u64,
    /// In how many blobs.
    pub blobs: u64,
    /// How many of the bytes are kept for others.
    pub hosted_bytes: u64,
    /// Why something is stored. What nothing here needs is deleted soon.
    pub pins: Vec<Pinned>,
}

/// A version of a site that is kept, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pinned {
    /// The site.
    pub site: SiteId,
    /// The tree manifest of the version.
    pub root: ContentId,
    /// Why it is kept.
    pub reason: Reason,
    /// If it is hosted, for which node.
    pub for_node: Option<NodeId>,
    /// Since when, in Unix seconds.
    pub since: u64,
    /// The publisher has withdrawn it. It is kept, but nobody gets it from here.
    pub withdrawn: bool,
}

/// Why a version of a site is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// It was published here.
    Published,
    /// The person fetched or imported it.
    Fetched,
    /// It is kept for another node.
    Hosted,
}

/// The result of `site_create`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteCreated {
    /// The identifier of the new site.
    pub site: SiteId,
    /// Its name on this computer.
    pub name: String,
}

/// The result of `site_share`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteShared {
    /// The site.
    pub site: SiteId,
    /// The new reader.
    pub node: NodeId,
    /// Whether it has the ability `blob-fetch` here. A key is of no use without
    /// the bytes: a reader needs that ability here or at a node that has a
    /// copy.
    pub can_fetch: bool,
}

/// The result of `site_unshare`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteUnshared {
    /// The site.
    pub site: SiteId,
    /// The node that is no reader any more.
    pub node: NodeId,
    /// What it keeps, for people.
    pub consequences: String,
}

/// The result of `site_rotate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteRotated {
    /// The site.
    pub site: SiteId,
    /// The number of the version that was published.
    pub version: u64,
    /// The epoch that begins with it.
    pub epoch: u64,
}

/// The result of `site_read_key`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadKeyText {
    /// The site.
    pub site: SiteId,
    /// For which epoch the key is.
    pub epoch: u64,
    /// The key. Whoever has it can read the site.
    pub text: String,
}

/// Leaves the text out, because it is a key.
impl std::fmt::Debug for ReadKeyText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReadKeyText")
            .field("site", &self.site)
            .field("epoch", &self.epoch)
            .finish_non_exhaustive()
    }
}

/// The result of `site_read_key_take`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadKeyTaken {
    /// The site.
    pub site: SiteId,
    /// For which epoch the key is.
    pub epoch: u64,
}

/// The result of `settings` and `settings_set`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Whether this node asks for the read keys of sealed sites and keeps them.
    pub sealed_keys: bool,
    /// For whom sealed sites are hosted, if anything is hosted.
    pub hosting_sealed: HostingSealed,
    /// What the change has deleted, for people.
    pub consequences: Option<String>,
}

/// The result of `site_list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sites {
    /// The sites.
    pub sites: Vec<Site>,
}

/// A site this computer knows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Site {
    /// Its identifier.
    pub site: SiteId,
    /// Its names on this computer.
    pub names: Vec<String>,
    /// The title its publisher gave it. For a sealed site of somebody else it is
    /// told by `site_status` only, and only if it can be read.
    pub title: String,
    /// Whether it is sealed.
    pub sealed: bool,
    /// Whether its secret key is on this computer.
    pub own: bool,
    /// The number of the newest version, if there is one here.
    pub version: Option<u64>,
    /// The identifier of the signed record of that version. With the number it
    /// is what a name needs to show this version only.
    pub record: Option<ContentId>,
    /// The tree manifest of that version.
    pub root: Option<ContentId>,
    /// When it was published, in Unix seconds, by the clock of its publisher.
    pub published_at: Option<u64>,
    /// Whether that version was withdrawn.
    pub withdrawn: bool,
}

/// The result of `site_status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteStatus {
    /// The site.
    pub site: Site,
    /// Whether everything of the newest version is on this computer.
    pub complete: bool,
    /// How many bytes of the newest version are stored here. What appears in it
    /// several times is stored once.
    pub stored_bytes: u64,
    /// How many of its versions have their signed record here.
    pub history: u64,
    /// Why versions of it are kept here.
    pub pins: Vec<Pinned>,
    /// The copies on other nodes, if some were ever asked for.
    pub replication: Option<Replication>,
    /// What was done and is being done with it.
    pub operations: Vec<Operation>,
    /// For a sealed site, what there is to know about its keys.
    pub sealed: Option<SealedStatus>,
}

/// The keys of a sealed site, without any key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SealedStatus {
    /// The epoch of the newest version that is known.
    pub epoch: Option<u64>,
    /// The number of the version that is kept here and can be read. It can be
    /// older than the newest one that is known.
    pub readable_version: Option<u64>,
    /// The code of the reason why there is none.
    pub code: Option<String>,
    /// If it is published here, who is given its keys.
    pub publishing: Option<SealedPublishing>,
}

/// Who is given the keys of a sealed site that is published here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SealedPublishing {
    /// The epoch of the last version. Zero before the first one.
    pub epoch: u64,
    /// The next version begins a new epoch, because a reader was taken away.
    pub rotation_due: bool,
    /// Whom the person has chosen.
    pub readers: Vec<SealedReader>,
    /// The nodes of the same person that are given every key, because they have
    /// the ability `seal-keys`.
    pub own_nodes: Vec<NodeId>,
}

/// A reader of a sealed site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SealedReader {
    /// The node.
    pub node: NodeId,
    /// Since when, in Unix seconds.
    pub since: u64,
    /// As in [`SiteShared::can_fetch`].
    pub can_fetch: bool,
}

/// The copies of a site on other nodes. The one on this computer is not
/// counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Replication {
    /// How many were asked for.
    pub asked: u8,
    /// How many hosts have answered an audit of the newest version within the
    /// last day. Those with the same failure domain count as one.
    pub answered: u8,
    /// Whether everything of the newest version is on this computer.
    pub own_copy: bool,
}

/// The result of `operations`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Operations {
    /// The operations, the oldest first.
    pub operations: Vec<Operation>,
}

/// Work that takes a while.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Operation {
    /// Its number, until the daemon stops.
    pub id: u64,
    /// What it does.
    pub kind: Work,
    /// The site. For an import it is not known before the end.
    pub site: Option<SiteId>,
    /// How far it is.
    pub state: Progress,
    /// The stable code of the reason, if it has failed.
    pub code: Option<String>,
    /// The reason for people, if it has failed.
    pub message: Option<String>,
    /// The number of the version, when it is done.
    pub version: Option<u64>,
    /// For `publish`: how many files are done.
    pub files: u64,
    /// For `publish`: how many bytes were read. For `fetch`: how many bytes
    /// other nodes have sent since it began, for everything that was being
    /// fetched or hosted meanwhile. Otherwise zero.
    pub bytes: u64,
    /// For `publish`: how many bytes there are to read.
    pub total_bytes: Option<u64>,
    /// When it began, in Unix milliseconds.
    pub started_ms: u64,
    /// When it ended, in Unix milliseconds.
    pub ended_ms: Option<u64>,
}

/// What an operation does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Work {
    /// `site_publish` and `site_reseal`.
    Publish,
    /// `site_fetch`.
    Fetch,
    /// `site_export`.
    Export,
    /// `site_import`.
    Import,
    /// `site_open`.
    Open,
}

/// How far an operation is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Progress {
    /// It is not done yet.
    Running,
    /// It is done.
    Done,
    /// It was not done; `code` and `message` say why.
    Failed,
}

/// The result of `send`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sent {
    /// The identifier of the message, as in the event `message_acknowledged`.
    pub message_id: String,
}

/// The result of `mailbox`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Messages {
    /// The messages, the oldest first.
    pub messages: Vec<Message>,
    /// How many more there are.
    pub remaining: u64,
}

/// Reads a request line. The number is the `id` for the answer.
pub fn parse_request(line: &[u8]) -> (u64, Result<Call, Failure>) {
    let value: Value = match serde_json::from_slice(line) {
        Ok(value) => value,
        Err(_) => return (0, Err(invalid("the line is not JSON"))),
    };
    let id = value.get("id").and_then(Value::as_u64).unwrap_or(0);
    (id, parse_call(value))
}

fn parse_call(value: Value) -> Result<Call, Failure> {
    // Before anything else, because another version can have other properties.
    if value.get("v").and_then(Value::as_u64) != Some(u64::from(VERSION)) {
        return Err(invalid("the version is not 1"));
    }
    let request: Request = from_value(value)?;
    let params = request.params.unwrap_or_else(|| json!({}));
    from_value(json!({ "method": request.method, "params": params }))
}

/// Reads a value of this protocol. The message of the parser can quote the
/// value, which may be a secret, so only its kind is told.
fn from_value<T: DeserializeOwned>(value: Value) -> Result<T, Failure> {
    serde_json::from_value(value)
        .map_err(|_| invalid("a method, a parameter or its value is not known"))
}

fn invalid(detail: &str) -> Failure {
    Failure::new(ShellCode::RequestInvalid, detail)
}

/// The request line for a call, with its line end.
///
/// # Errors
///
/// [`ShellCode::Internal`], which does not happen.
pub fn request_line(id: u64, call: &Call) -> Result<String, Failure> {
    let mut value = to_value(call)?;
    value["v"] = Value::from(VERSION);
    value["id"] = Value::from(id);
    Ok(format!("{value}\n"))
}

/// A result as JSON.
///
/// # Errors
///
/// [`ShellCode::Internal`], which does not happen.
pub fn to_value<T: Serialize>(result: &T) -> Result<Value, Failure> {
    serde_json::to_value(result).map_err(|error| Failure::new(ShellCode::Internal, error))
}

/// A line for a subscriber, with its line end.
pub fn event_line(event: &str, data: Value) -> String {
    let line = json!({ "v": VERSION, "event": event, "data": data });
    format!("{line}\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calls() -> Vec<Call> {
        vec![
            Call::Status(Nothing {}),
            Call::Enable(Nothing {}),
            Call::Disable(Nothing {}),
            Call::Invite(Invite {
                role: Role::OwnNode,
                label: Some("Kitchen".to_owned()),
                minutes: Some(5),
                confirm: false,
            }),
            Call::Invite(Invite {
                role: Role::Peer,
                label: None,
                minutes: None,
                confirm: true,
            }),
            Call::Join(Join {
                ticket: "tur-pair:x".to_owned(),
                role: Role::Peer,
            }),
            Call::Peers(Nothing {}),
            Call::Revoke(Revoke {
                node: "x".to_owned(),
            }),
            Call::Pairings(Nothing {}),
            Call::Confirm(Confirm {
                node: "x".to_owned(),
            }),
            Call::Reject(Confirm {
                node: "x".to_owned(),
            }),
            Call::PeerSet(PeerSet {
                node: "x".to_owned(),
                abilities: Some(vec![Ability::Connect, Ability::BlobStore]),
                domain: Some("home".to_owned()),
            }),
            Call::PeerSet(PeerSet {
                node: "x".to_owned(),
                abilities: None,
                domain: None,
            }),
            Call::Hosting(Nothing {}),
            Call::HostingSet(HostingSet {
                enabled: Some(true),
                quota_bytes: Some(u64::MAX),
                per_peer_bytes: None,
            }),
            Call::SiteCreate(SiteCreate {
                name: "garden".to_owned(),
                title: Some("My garden".to_owned()),
                sealed: false,
            }),
            Call::SiteCreate(SiteCreate {
                name: "diary".to_owned(),
                title: None,
                sealed: true,
            }),
            Call::SitePublish(SitePublish {
                site: "garden".to_owned(),
                directory: "/a b".to_owned(),
                title: None,
            }),
            Call::SiteList(Nothing {}),
            Call::SiteStatus(SiteName {
                site: "garden".to_owned(),
            }),
            Call::SiteReplicate(SiteReplicate {
                site: "garden".to_owned(),
                copies: 3,
            }),
            Call::SiteFetch(SiteFetch {
                site: "garden".to_owned(),
                from: Some("x".to_owned()),
            }),
            Call::SiteUnpin(SiteUnpin {
                site: "garden".to_owned(),
                confirm: false,
            }),
            Call::SiteWithdraw(SiteName {
                site: "garden".to_owned(),
            }),
            Call::SiteExport(SiteExport {
                site: "garden".to_owned(),
                directory: "/a".to_owned(),
            }),
            Call::SiteImport(SiteImport {
                directory: "/a".to_owned(),
                replace_readable: true,
            }),
            Call::SiteShare(SiteShare {
                site: "diary".to_owned(),
                node: "x".to_owned(),
            }),
            Call::SiteUnshare(SiteUnshare {
                site: "diary".to_owned(),
                node: "x".to_owned(),
                confirm: true,
            }),
            Call::SiteRotate(SiteName {
                site: "diary".to_owned(),
            }),
            Call::SiteReseal(SiteReseal {
                site: "diary".to_owned(),
                directory: Some("/a".to_owned()),
                confirm: false,
            }),
            Call::SiteOpen(SiteOpen {
                site: "diary".to_owned(),
                directory: "/a".to_owned(),
            }),
            Call::SiteReadKey(SiteName {
                site: "diary".to_owned(),
            }),
            Call::SiteReadKeyTake(TakeReadKey {
                text: "x".to_owned(),
            }),
            Call::Settings(Nothing {}),
            Call::SettingsSet(SettingsSet {
                sealed_keys: Some(true),
                hosting_sealed: Some(HostingSealed::Nobody),
                confirm: true,
            }),
            Call::Store(Nothing {}),
            Call::Operations(Nothing {}),
            Call::Send(Send {
                to: "x".to_owned(),
                body: "one\ntwo".to_owned(),
            }),
            Call::Mailbox(ReadMailbox {
                clear: true,
                limit: Some(3),
            }),
            Call::NamesStatus(Nothing {}),
            Call::NamesResolve(NameOnly {
                name: "a.alt".to_owned(),
            }),
            Call::NamesShow(NameOnly {
                name: "a.alt".to_owned(),
            }),
            Call::NamesHistory(AskHistory {
                name: "a.alt".to_owned(),
                skip: 2,
                limit: Some(3),
            }),
            Call::NamesSubmit(SubmitName {
                operation: "{\n\"v\":1}".to_owned(),
            }),
            Call::NamesWait(AskOperation {
                operation: "x".to_owned(),
            }),
            Call::NamesTracked(Nothing {}),
            Call::NamesOffers(AskOffers {
                key: "x".to_owned(),
            }),
            Call::NamesState(AskState {
                even_if_stale: true,
            }),
            Call::NamesContacts(Nothing {}),
            Call::NamesContactAdd(AddContact {
                contact: "x@192.0.2.7:1".to_owned(),
            }),
            Call::NamesContactRemove(RemoveContact {
                node: "x".to_owned(),
            }),
            Call::Subscribe(Nothing {}),
            Call::Shutdown(Nothing {}),
        ]
    }

    fn code(line: &str) -> (u64, String) {
        let (id, call) = parse_request(line.as_bytes());
        (id, call.expect_err("refused").code)
    }

    #[test]
    fn every_call_survives_the_way_through_a_line() {
        for (id, call) in (1..).zip(calls()) {
            let line = request_line(id, &call).expect("a line");
            assert_eq!(line.matches('\n').count(), 1, "{line}");
            assert_eq!(parse_request(line.as_bytes()), (id, Ok(call)));
        }
    }

    #[test]
    fn parameters_may_be_left_out_if_there_are_none() {
        let (id, call) = parse_request(br#"{"v":1,"id":3,"method":"status"}"#);
        assert_eq!((id, call), (3, Ok(Call::Status(Nothing {}))));
        let (_, call) = parse_request(br#"{"v":1,"id":3,"method":"mailbox"}"#);
        assert_eq!(call, Ok(Call::Mailbox(ReadMailbox::default())));
    }

    #[test]
    fn an_invitation_waits_for_the_person_unless_told_otherwise() {
        let line = br#"{"v":1,"id":3,"method":"invite","params":{"role":"peer"}}"#;
        let (_, call) = parse_request(line);
        let Ok(Call::Invite(invite)) = call else {
            panic!("another call");
        };
        assert!(invite.confirm);
    }

    #[test]
    fn what_is_not_described_is_refused() {
        let invalid = ShellCode::RequestInvalid.as_str().to_owned();
        for (line, id) in [
            ("", 0),
            ("nonsense", 0),
            ("[]", 0),
            (r#"{"v":1,"method":"status"}"#, 0),
            (r#"{"v":1,"id":-1,"method":"status"}"#, 0),
            (r#"{"id":4,"method":"status"}"#, 4),
            (r#"{"v":2,"id":4,"method":"status"}"#, 4),
            (r#"{"v":1,"id":4,"method":"format_disk"}"#, 4),
            (r#"{"v":1,"id":4,"method":"status","extra":1}"#, 4),
            (r#"{"v":1,"id":4,"method":"status","params":{"a":1}}"#, 4),
            (r#"{"v":1,"id":4,"method":"send","params":{"to":"x"}}"#, 4),
            (r#"{"v":1,"id":4,"method":"send"}"#, 4),
            (
                r#"{"v":1,"id":4,"method":"invite","params":{"role":"admin"}}"#,
                4,
            ),
            (
                r#"{"v":1,"id":4,"method":"peer_set","params":{"node":"x","abilities":["root"]}}"#,
                4,
            ),
            (
                r#"{"v":1,"id":4,"method":"site_replicate","params":{"site":"x","copies":256}}"#,
                4,
            ),
            (r#"{"v":1,"id":4,"method":"site_fetch"}"#, 4),
            (r#"{"v":1,"id":4,"method":"site_read_key_take"}"#, 4),
            (
                r#"{"v":1,"id":4,"method":"settings_set","params":{"hosting_sealed":"all"}}"#,
                4,
            ),
        ] {
            assert_eq!(code(line), (id, invalid.clone()), "{line}");
        }
    }

    #[test]
    fn answers_carry_a_result_or_a_reason() {
        let good = Response::new(5, Ok(json!({ "a": 1 })));
        let text = serde_json::to_string(&good).expect("JSON");
        assert_eq!(text, r#"{"v":1,"id":5,"ok":true,"result":{"a":1}}"#);
        assert_eq!(good.into_result(), Ok(json!({ "a": 1 })));

        let failure = Failure::new(ShellCode::NotListening, "why");
        let bad = Response::new(6, Err(failure.clone()));
        let text = serde_json::to_string(&bad).expect("JSON");
        let read: Response = serde_json::from_str(&text).expect("an answer");
        assert!(!read.ok);
        assert_eq!(read.into_result(), Err(failure));
    }

    #[test]
    fn secrets_and_messages_are_not_in_the_debug_text() {
        let join = Join {
            ticket: "tur-pair:secret".to_owned(),
            role: Role::Peer,
        };
        assert!(!format!("{join:?}").contains("secret"));
        let send = Send {
            to: "x".to_owned(),
            body: "private".to_owned(),
        };
        assert!(!format!("{send:?}").contains("private"));
        let take = TakeReadKey {
            text: "private".to_owned(),
        };
        assert!(!format!("{take:?}").contains("private"));
        let call = Call::SiteReadKeyTake(take);
        assert!(!format!("{call:?}").contains("private"));
        let shown = ReadKeyText {
            site: SiteId::from_bytes([1; 32]),
            epoch: 1,
            text: "private".to_owned(),
        };
        assert!(!format!("{shown:?}").contains("private"));
        // A registration nobody has seen yet, with its salt.
        let submit = SubmitName {
            operation: "private".to_owned(),
        };
        assert!(!format!("{submit:?}").contains("private"));
    }
}
