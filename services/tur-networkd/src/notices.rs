// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! What the node reports, for the log and for subscribers.
//!
//! # Events for subscribers
//!
//! | Event | Data |
//! |---|---|
//! | `message` | a message that arrived: `id`, `from`, `to`, `sent_at`, `body` |
//! | `message_acknowledged` | `node`, `id`: the other node has the message |
//! | `pairing_waiting` | `node`, `label`, `role`, `short_code`: the people compare the digits now |
//! | `paired` | `node`, `label`, `role`, `short_code` |
//! | `pairing_failed` | `node`, `code` |
//! | `refused` | `node`, `code`: a connection or stream was refused |
//! | `revoked` | `node` |
//! | `revoked_by_own_node` | `node`, `by`, `own_node`: another node of the same person has revoked `node`. The person has to be told, above all if `own_node` is true: a stolen computer could do that to the others |
//! | `revocation_delivered` | `node`, `subject`, `applied`: another node of the same person has dealt with a revocation. If `applied` is false, it still trusts `subject` |
//! | `site_fetched` | `site`, `version`, `root` |
//! | `site_updated` | `site`, `version`, `root`: a later version took the place of the fetched one |
//! | `site_fetch_failed` | `site`, `code` |
//! | `site_hosted` | `site`, `version`, `node`: this node keeps it for `node` now |
//! | `site_withdrawn` | `site`, `version`, `kept`: every version up to this one was withdrawn; `kept` says whether a copy of it stays here |
//! | `site_unpinned` | `site` |
//! | `hosting_changed` | `site`, `asked`, `answered`: how many hosts answered an audit |
//! | `equivocation` | `site`, `version`: the key of the site has signed two versions with this number. It may be in the hands of somebody else |
//! | `sealed_offered` | `site`, `node`: that node gives this one the keys of a sealed site. The person can fetch it |
//! | `sealed_key_arrived` | `site`, `epoch`, `node`: a read key is here now; `node` is null if the person typed it in |
//! | `sealed_key_missing` | `site`, `version`, `epoch`: there is no key for this version. If an earlier one is here and can be read, it stays |
//! | `sealed_unreadable` | `site`, `version`, `code`: its publisher made this version wrongly |
//! | `rotation_due` | `site`: the next version of this sealed site begins a new epoch. Until then nothing has changed for a reader who was taken away |
//! | `store_failed` | `code`: the store of this computer failed or is damaged |
//! | `operation` | work that takes a while has ended: [`crate::control::Operation`] |
//! | `connected` | `node` |
//! | `disconnected` | `node` |
//!
//! Everything about sites is public to whoever knows the identifier of the site,
//! so the log names sites. It never has their titles, which people wrote. Of a
//! sealed site it says no more than its hosts know, and never a key.
//!
//! An invitation is not an event, because its ticket is a secret: only the
//! program that asked for it gets it.

use serde_json::{Value, json};
use tur_network::message::Message;
use tur_network::{NetworkCode, NodeId, Notice, SiteId};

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
        Notice::PairingWaiting {
            peer,
            label,
            role,
            short_code,
        } => {
            let fields = [
                ("peer", Field::Node(*peer)),
                ("role", Field::Text(role.as_str())),
            ];
            logger.write(Level::Info, "pairing_waiting", &fields);
            Some(Published {
                event: "pairing_waiting",
                data: json!({
                    "node": peer,
                    "label": label,
                    "role": role,
                    "short_code": short_code,
                }),
            })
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
        Notice::RevokedByOwnNode { peer, by, own_node } => {
            let fields = [
                ("peer", Field::Node(*peer)),
                ("by", Field::Node(*by)),
                ("own_node", Field::Flag(*own_node)),
            ];
            logger.write(Level::Warning, "revoked_by_own_node", &fields);
            Some(Published {
                event: "revoked_by_own_node",
                data: json!({ "node": peer, "by": by, "own_node": own_node }),
            })
        }
        Notice::RevocationDelivered {
            peer,
            subject,
            applied,
        } => {
            let level = if *applied {
                Level::Info
            } else {
                Level::Warning
            };
            let fields = [
                ("peer", Field::Node(*peer)),
                ("subject", Field::Node(*subject)),
                ("applied", Field::Flag(*applied)),
            ];
            logger.write(level, "revocation_delivered", &fields);
            Some(Published {
                event: "revocation_delivered",
                data: json!({ "node": peer, "subject": subject, "applied": applied }),
            })
        }
        Notice::SiteFetched { site, seq, root } => Some(version(
            logger,
            "site_fetched",
            site,
            *seq,
            &[("root", json!(root))],
        )),
        Notice::SiteUpdated { site, seq, root } => Some(version(
            logger,
            "site_updated",
            site,
            *seq,
            &[("root", json!(root))],
        )),
        Notice::SiteFetchFailed { site, code } => {
            let name = site.to_string();
            let fields = [
                ("site", Field::Text(&name)),
                ("code", Field::Text(code.as_str())),
            ];
            logger.write(Level::Warning, "site_fetch_failed", &fields);
            Some(Published {
                event: "site_fetch_failed",
                data: json!({ "site": site, "code": code }),
            })
        }
        Notice::SiteHosted {
            site,
            seq,
            for_peer,
        } => Some(version(
            logger,
            "site_hosted",
            site,
            *seq,
            &[("node", json!(for_peer))],
        )),
        Notice::SiteWithdrawn {
            site,
            seq_after,
            kept,
        } => Some(version(
            logger,
            "site_withdrawn",
            site,
            *seq_after,
            &[("kept", json!(kept))],
        )),
        Notice::SiteUnpinned { site } => {
            let name = site.to_string();
            logger.write(
                Level::Info,
                "site_unpinned",
                &[("site", Field::Text(&name))],
            );
            Some(Published {
                event: "site_unpinned",
                data: json!({ "site": site }),
            })
        }
        Notice::HostingChanged {
            site,
            asked,
            answered,
        } => {
            let name = site.to_string();
            let fields = [
                ("site", Field::Text(&name)),
                ("asked", Field::Number(u64::from(*asked))),
                ("answered", Field::Number(u64::from(*answered))),
            ];
            logger.write(Level::Info, "hosting_changed", &fields);
            Some(Published {
                event: "hosting_changed",
                data: json!({ "site": site, "asked": asked, "answered": answered }),
            })
        }
        Notice::Equivocation { site, seq } => {
            let name = site.to_string();
            let fields = [
                ("site", Field::Text(&name)),
                ("version", Field::Number(*seq)),
            ];
            logger.write(Level::Error, "equivocation", &fields);
            Some(Published {
                event: "equivocation",
                data: json!({ "site": site, "version": seq }),
            })
        }
        Notice::SealedOffered { site, by } => {
            let name = site.to_string();
            let fields = [("site", Field::Text(&name)), ("peer", Field::Node(*by))];
            logger.write(Level::Info, "sealed_offered", &fields);
            Some(Published {
                event: "sealed_offered",
                data: json!({ "site": site, "node": by }),
            })
        }
        Notice::SealedKeyArrived { site, epoch, from } => {
            let name = site.to_string();
            let mut fields = vec![
                ("site", Field::Text(&name)),
                ("epoch", Field::Number(*epoch)),
            ];
            if let Some(from) = from {
                fields.push(("peer", Field::Node(*from)));
            }
            logger.write(Level::Info, "sealed_key_arrived", &fields);
            Some(Published {
                event: "sealed_key_arrived",
                data: json!({ "site": site, "epoch": epoch, "node": from }),
            })
        }
        Notice::SealedKeyMissing { site, seq, epoch } => {
            let name = site.to_string();
            let fields = [
                ("site", Field::Text(&name)),
                ("version", Field::Number(*seq)),
                ("epoch", Field::Number(*epoch)),
            ];
            logger.write(Level::Warning, "sealed_key_missing", &fields);
            Some(Published {
                event: "sealed_key_missing",
                data: json!({ "site": site, "version": seq, "epoch": epoch }),
            })
        }
        Notice::SealedUnreadable { site, seq, code } => {
            let name = site.to_string();
            let fields = [
                ("site", Field::Text(&name)),
                ("version", Field::Number(*seq)),
                ("code", Field::Text(code.as_str())),
            ];
            logger.write(Level::Warning, "sealed_unreadable", &fields);
            Some(Published {
                event: "sealed_unreadable",
                data: json!({ "site": site, "version": seq, "code": code }),
            })
        }
        Notice::RotationDue { site } => {
            let name = site.to_string();
            logger.write(Level::Info, "rotation_due", &[("site", Field::Text(&name))]);
            Some(Published {
                event: "rotation_due",
                data: json!({ "site": site }),
            })
        }
        Notice::StoreFailed { code } => {
            let fields = [("code", Field::Text(code.as_str()))];
            logger.write(Level::Error, "store_failed", &fields);
            Some(Published {
                event: "store_failed",
                data: json!({ "code": code }),
            })
        }
        _ => {
            let fields = [("detail", Field::Text("not handled by this shell version"))];
            logger.write(Level::Warning, "notice_unknown", &fields);
            None
        }
    }
}

/// Something about a version of a site, with what else there is to say.
fn version(
    logger: Logger,
    event: &'static str,
    site: &SiteId,
    number: u64,
    more: &[(&str, Value)],
) -> Published {
    let name = site.to_string();
    let fields = [
        ("site", Field::Text(&name)),
        ("version", Field::Number(number)),
    ];
    logger.write(Level::Info, event, &fields);
    let mut data = json!({ "site": site, "version": number });
    for (name, value) in more {
        data[*name] = value.clone();
    }
    Published { event, data }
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
    use tur_network::trust::Role;
    use tur_network::{ContentId, SiteSecret};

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

    #[test]
    fn what_a_person_must_not_miss_is_published() {
        let peer = NodeId::from_bytes([1; 32]);
        let by = NodeId::from_bytes([2; 32]);
        let site = SiteSecret::from_seed([3; 32]).site_id();
        let root = ContentId::of(b"root");
        let logger = Logger::new(false);
        let data = |notice: Notice, event: &str| {
            let published = report(logger, &notice).expect("published");
            assert_eq!(published.event, event);
            published.data
        };

        let waiting = data(
            Notice::PairingWaiting {
                peer,
                label: "Kitchen".to_owned(),
                role: Role::Peer,
                short_code: "123456".to_owned(),
            },
            "pairing_waiting",
        );
        assert_eq!(waiting["short_code"], "123456");
        let revoked = data(
            Notice::RevokedByOwnNode {
                peer,
                by,
                own_node: true,
            },
            "revoked_by_own_node",
        );
        assert_eq!(revoked["by"], by.to_string());
        assert_eq!(revoked["own_node"], true);
        let fetched = data(Notice::SiteFetched { site, seq: 4, root }, "site_fetched");
        assert_eq!(fetched["site"], site.to_string());
        assert_eq!(fetched["version"], 4);
        assert_eq!(fetched["root"], root.to_string());
        let code = NetworkCode::BlobUnavailable;
        let failed = data(Notice::SiteFetchFailed { site, code }, "site_fetch_failed");
        assert_eq!(failed["code"], code.as_str());
        data(Notice::Equivocation { site, seq: 4 }, "equivocation");
        data(Notice::StoreFailed { code }, "store_failed");
    }

    #[test]
    fn the_notices_about_sealed_sites_are_published() {
        let by = NodeId::from_bytes([2; 32]);
        let site = SiteSecret::from_seed([3; 32]).site_id();
        let data = |notice: Notice, event: &str| {
            let published = report(Logger::new(false), &notice).expect("published");
            assert_eq!(published.event, event);
            assert_eq!(published.data["site"], site.to_string());
            published.data
        };
        let offered = data(Notice::SealedOffered { site, by }, "sealed_offered");
        assert_eq!(offered["node"], by.to_string());
        for from in [Some(by), None] {
            let notice = Notice::SealedKeyArrived {
                site,
                epoch: 2,
                from,
            };
            let arrived = data(notice, "sealed_key_arrived");
            assert_eq!(arrived["epoch"], 2);
            assert_eq!(arrived["node"], json!(from));
        }
        let notice = Notice::SealedKeyMissing {
            site,
            seq: 5,
            epoch: 2,
        };
        let missing = data(notice, "sealed_key_missing");
        assert_eq!(missing["version"], 5);
        assert_eq!(missing["epoch"], 2);
        let code = NetworkCode::SealFormInvalid;
        let notice = Notice::SealedUnreadable { site, seq: 5, code };
        assert_eq!(data(notice, "sealed_unreadable")["code"], code.as_str());
        data(Notice::RotationDue { site }, "rotation_due");
    }
}
