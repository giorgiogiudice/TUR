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
//! | `peers` | – | [`Peers`] |
//! | `revoke` | [`Revoke`] | [`Nothing`] |
//! | `send` | [`Send`] | [`Sent`] |
//! | `mailbox` | [`ReadMailbox`] | [`Messages`] |
//! | `subscribe` | – | [`Nothing`], then lines of the form [`EventLine`] |
//! | `shutdown` | – | [`Nothing`], then the daemon stops |
//!
//! After `subscribe` the connection carries events only, until one side closes
//! it. A subscriber that does not keep up is disconnected. The events are
//! described in [`crate::notices`].
//!
//! While participation is switched off, `invite`, `join` and `send` are
//! refused with `TUR-NETWORK-NODE-009`. While it is on but the setting `listen`
//! is off, `invite` and `join` are refused with `TUR-NETWORK-DAEMON-005`.
//!
//! The ticket in the result of `invite` is a secret until it is used: whoever
//! has it can become a peer.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tur_network::NodeId;
use tur_network::message::Message;
use tur_network::trust::Role;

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
    /// List the nodes this one trusts or has revoked.
    Peers(Nothing),
    /// Stop trusting a node, at once.
    Revoke(Revoke),
    /// Send a message.
    Send(Send),
    /// Read the messages that arrived.
    Mailbox(ReadMailbox),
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

/// The result of `join`. Pairing goes on in the background; its end is one of
/// the events `paired` and `pairing_failed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Joining {
    /// The node that created the ticket.
    pub node: NodeId,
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
            }),
            Call::Invite(Invite {
                role: Role::Peer,
                label: None,
                minutes: None,
            }),
            Call::Join(Join {
                ticket: "tur-pair:x".to_owned(),
                role: Role::Peer,
            }),
            Call::Peers(Nothing {}),
            Call::Revoke(Revoke {
                node: "x".to_owned(),
            }),
            Call::Send(Send {
                to: "x".to_owned(),
                body: "one\ntwo".to_owned(),
            }),
            Call::Mailbox(ReadMailbox {
                clear: true,
                limit: Some(3),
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
    }
}
