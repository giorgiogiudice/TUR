// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! What the node reports, for the log and for subscribers.
//!
//! # Events for subscribers
//!
//! | Event | Data |
//! |---|---|
//! | `message` | a message that arrived: `id`, `from`, `to`, `sent_at`, `body` |
//! | `message_acknowledged` | `node`, `id`: the other node has the message |
//! | `paired` | `node`, `label`, `role`, `short_code` |
//! | `pairing_failed` | `node`, `code` |
//! | `refused` | `node`, `code`: a connection or stream was refused |
//! | `revoked` | `node` |
//! | `connected` | `node` |
//! | `disconnected` | `node` |
//!
//! An invitation is not an event, because its ticket is a secret: only the
//! program that asked for it gets it.

use serde_json::{Value, json};
use tur_network::message::Message;
use tur_network::{NetworkCode, NodeId, Notice};

use crate::log::{Field, Level, Logger};

/// An event for subscribers.
#[derive(Debug, Clone, PartialEq)]
pub struct Published {
    /// Its name.
    pub event: &'static str,
    /// Its data.
    pub data: Value,
}

/// A message arrived. The log is told who sent it, but nothing of it.
pub fn delivered(logger: Logger, message: &Message) -> Published {
    logger.write(
        Level::Info,
        "message_delivered",
        &[("peer", Field::Node(message.from))],
    );
    Published {
        event: "message",
        data: json!(message),
    }
}

/// Something about a node, without more to say.
pub fn about(event: &'static str, node: &NodeId) -> Published {
    Published {
        event,
        data: json!({ "node": node }),
    }
}

/// Logs a notice of the node, and returns what subscribers are told.
// The last arm is for notices the core will have later. Until then the
// compiler sees that nothing reaches it.
#[allow(unreachable_patterns)]
pub fn report(logger: Logger, notice: &Notice) -> Option<Published> {
    match notice {
        Notice::InvitationCreated { .. } => {
            logger.write(Level::Info, "invitation_created", &[]);
            None
        }
        Notice::Paired {
            peer,
            label,
            role,
            short_code,
        } => {
            let fields = [
                ("peer", Field::Node(*peer)),
                ("role", Field::Text(role.as_str())),
            ];
            logger.write(Level::Info, "paired", &fields);
            Some(Published {
                event: "paired",
                data: json!({
                    "node": peer,
                    "label": label,
                    "role": role,
                    "short_code": short_code,
                }),
            })
        }
        Notice::PairingFailed { peer, code } => {
            Some(with_code(logger, "pairing_failed", peer, *code))
        }
        Notice::Refused { peer, code } => Some(with_code(logger, "refused", peer, *code)),
        Notice::CommandRefused { code } => {
            let fields = [("code", Field::Text(code.as_str()))];
            logger.write(Level::Warning, "command_refused", &fields);
            None
        }
        Notice::MessageAcknowledged { peer, id } => {
            let fields = [("peer", Field::Node(*peer))];
            logger.write(Level::Info, "message_acknowledged", &fields);
            Some(Published {
                event: "message_acknowledged",
                data: json!({ "node": peer, "id": id }),
            })
        }
        Notice::Revoked { peer } => {
            logger.write(Level::Info, "revoked", &[("peer", Field::Node(*peer))]);
            Some(about("revoked", peer))
        }
        _ => {
            let fields = [("detail", Field::Text("not handled by this shell version"))];
            logger.write(Level::Warning, "notice_unknown", &fields);
            None
        }
    }
}

fn with_code(logger: Logger, event: &'static str, peer: &NodeId, code: NetworkCode) -> Published {
    let fields = [
        ("peer", Field::Node(*peer)),
        ("code", Field::Text(code.as_str())),
    ];
    logger.write(Level::Warning, event, &fields);
    Published {
        event,
        data: json!({ "node": peer, "code": code }),
    }
}

#[cfg(test)]
mod tests {
    use tur_network::pairing::{PairSecret, Ticket};

    use super::*;

    #[test]
    fn an_invitation_is_not_published() {
        let ticket = Ticket {
            inviter: NodeId::from_bytes([1; 32]),
            secret: PairSecret::from_bytes([2; 16]),
            expires_at: 5,
            hints: Vec::new(),
        };
        let notice = Notice::InvitationCreated { ticket };
        assert_eq!(report(Logger::new(false), &notice), None);
    }

    #[test]
    fn a_refusal_is_published_with_its_code() {
        let peer = NodeId::from_bytes([1; 32]);
        let notice = Notice::Refused {
            peer,
            code: NetworkCode::PeerRevoked,
        };
        let published = report(Logger::new(false), &notice).expect("published");
        assert_eq!(published.event, "refused");
        assert_eq!(published.data["node"], peer.to_string());
        assert_eq!(published.data["code"], NetworkCode::PeerRevoked.as_str());
    }
}
