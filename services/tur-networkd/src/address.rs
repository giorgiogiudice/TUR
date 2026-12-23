// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Addresses in the words of the core and in those of the transport, and the
//! rule for two connections with the same node.

use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::time::Duration;

use iroh::{EndpointAddr, EndpointId, PublicKey, RelayUrl};
use tur_network::NodeId;
use tur_network::record::{AddrHint, MAX_HINTS};

/// How long after a connection was made another one with the same node counts
/// as made at the same time. It is longer than an attempt can take, so that
/// two attempts that crossed are always seen as such.
pub const COLLISION_WINDOW: Duration = Duration::from_secs(15);

/// The node a connection of the transport is with. The transport has checked
/// that the other side holds the key.
pub fn node_of(id: &EndpointId) -> NodeId {
    NodeId::from_bytes(*id.as_bytes())
}

/// What this node tells its peers about where it can be reached.
///
/// `known` is what the transport found out, `bound` the addresses of its
/// sockets. Relays come first: they are the ones that work from anywhere. An
/// address without a host is no address, and loopback addresses are left out
/// unless `allow_loopback` is set. Nothing else is left out, also not
/// addresses of the local network. There are at most [`MAX_HINTS`].
pub fn hints(known: &EndpointAddr, bound: &[SocketAddr], allow_loopback: bool) -> Vec<AddrHint> {
    let relays = known.relay_urls().map(|url| AddrHint::Relay {
        url: url.to_string(),
    });
    let direct: BTreeSet<SocketAddr> = known
        .ip_addrs()
        .copied()
        .chain(bound.iter().copied())
        .filter(|address| is_usable(address, allow_loopback))
        .collect();
    let direct = direct.into_iter().map(|address| AddrHint::Direct {
        addr: address.to_string(),
    });
    relays
        .chain(direct)
        .filter(|hint| hint.validate().is_ok())
        .take(MAX_HINTS)
        .collect()
}

/// Where to dial a node, or `None` if none of the addresses can be used.
///
/// The addresses come from a ticket or from the other node. A relay in them is
/// used only if it is also one of `own_relays`: this computer never contacts a
/// server because somebody else named it.
pub fn target(
    peer: &NodeId,
    hints: &[AddrHint],
    own_relays: &[RelayUrl],
    allow_loopback: bool,
) -> Option<EndpointAddr> {
    let id = PublicKey::from_bytes(peer.as_bytes()).ok()?;
    let mut address = EndpointAddr::new(id);
    for hint in hints {
        match hint {
            AddrHint::Direct { addr } => {
                if let Ok(direct) = addr.parse::<SocketAddr>()
                    && is_usable(&direct, allow_loopback)
                {
                    address = address.with_ip_addr(direct);
                }
            }
            AddrHint::Relay { url } => {
                // Parsing brings both to the same form.
                if let Ok(relay) = url.parse::<RelayUrl>()
                    && own_relays.contains(&relay)
                {
                    address = address.with_relay_url(relay);
                }
            }
        }
    }
    if address.is_empty() {
        None
    } else {
        Some(address)
    }
}

fn is_usable(address: &SocketAddr, allow_loopback: bool) -> bool {
    let ip = address.ip();
    address.port() != 0 && !ip.is_unspecified() && (allow_loopback || !ip.is_loopback())
}

/// Which of two connections with the same node stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// The one there was.
    Existing,
    /// The one that was just made.
    New,
}

/// Decides between a connection and a second one with the same node.
///
/// If the two nodes dialled each other at the same time, both keep the
/// connection that was dialled by the node with the lower identifier, compared
/// byte by byte; both come to the same answer without asking. Otherwise the
/// other node has lost the first connection and this one has not noticed yet,
/// so the new one stays. That is so if the same side dialled both, or if the
/// first is older than [`COLLISION_WINDOW`].
pub fn keep(
    own: &NodeId,
    peer: &NodeId,
    existing_is_ours: bool,
    existing_age: Duration,
    new_is_ours: bool,
) -> Keep {
    if existing_is_ours == new_is_ours || existing_age > COLLISION_WINDOW {
        return Keep::New;
    }
    let ours_stays = own < peer;
    if new_is_ours == ours_stays {
        Keep::New
    } else {
        Keep::Existing
    }
}

#[cfg(test)]
mod tests {
    use iroh::SecretKey;

    use super::*;

    fn direct(text: &str) -> AddrHint {
        AddrHint::Direct {
            addr: text.to_owned(),
        }
    }

    fn relay(text: &str) -> AddrHint {
        AddrHint::Relay {
            url: text.to_owned(),
        }
    }

    fn socket(text: &str) -> SocketAddr {
        text.parse().expect("an address")
    }

    fn peer() -> NodeId {
        node_of(&SecretKey::from_bytes(&[3; 32]).public())
    }

    #[test]
    fn hints_survive_the_way_through_the_transport() {
        let own_relay: RelayUrl = "https://relay.example".parse().expect("a relay");
        let given = vec![
            relay("https://relay.example/"),
            direct("192.0.2.7:4433"),
            direct("[2001:db8::7]:4433"),
        ];
        let address = target(&peer(), &given, &[own_relay], false).expect("a target");
        assert_eq!(node_of(&address.id), peer());
        assert_eq!(hints(&address, &[], false), given);
    }

    #[test]
    fn a_relay_only_somebody_else_named_is_not_used() {
        let given = [relay("https://relay.example/")];
        assert_eq!(target(&peer(), &given, &[], true), None);
        let other: RelayUrl = "https://other.example".parse().expect("a relay");
        assert_eq!(target(&peer(), &given, &[other], true), None);
    }

    #[test]
    fn addresses_that_lead_nowhere_are_left_out() {
        let given = [
            direct("127.0.0.1:1"),
            direct("[::1]:1"),
            direct("0.0.0.0:1"),
            direct("192.0.2.7:0"),
            direct("nonsense"),
        ];
        assert_eq!(target(&peer(), &given, &[], false), None);
        let address = target(&peer(), &given, &[], true).expect("loopback");
        assert_eq!(address.ip_addrs().count(), 2);
    }

    #[test]
    fn bound_addresses_are_told_and_loopback_only_if_allowed() {
        let id = SecretKey::from_bytes(&[3; 32]).public();
        let known = EndpointAddr::new(id).with_ip_addr(socket("192.0.2.7:9"));
        let bound = [
            socket("0.0.0.0:9"),
            socket("127.0.0.1:9"),
            socket("192.0.2.7:9"),
        ];
        assert_eq!(hints(&known, &bound, false), vec![direct("192.0.2.7:9")]);
        assert_eq!(
            hints(&known, &bound, true),
            vec![direct("127.0.0.1:9"), direct("192.0.2.7:9")]
        );
    }

    #[test]
    fn there_are_never_too_many_hints() {
        let id = SecretKey::from_bytes(&[3; 32]).public();
        let bound: Vec<SocketAddr> = (1..=40u16)
            .map(|port| SocketAddr::from(([192, 0, 2, 7], port)))
            .collect();
        assert_eq!(
            hints(&EndpointAddr::new(id), &bound, false).len(),
            MAX_HINTS
        );
    }

    #[test]
    fn both_sides_keep_the_same_one_of_two_that_crossed() {
        let low = NodeId::from_bytes([1; 32]);
        let high = NodeId::from_bytes([2; 32]);
        let now = Duration::from_secs(1);
        // The lower node: its own connection stays, whichever was first.
        assert_eq!(keep(&low, &high, true, now, false), Keep::Existing);
        assert_eq!(keep(&low, &high, false, now, true), Keep::New);
        // The higher node: that of the other one stays.
        assert_eq!(keep(&high, &low, true, now, false), Keep::New);
        assert_eq!(keep(&high, &low, false, now, true), Keep::Existing);
    }

    #[test]
    fn a_node_that_comes_back_replaces_its_old_connection() {
        let low = NodeId::from_bytes([1; 32]);
        let high = NodeId::from_bytes([2; 32]);
        let soon = Duration::from_secs(1);
        let later = COLLISION_WINDOW + soon;
        assert_eq!(keep(&low, &high, false, soon, false), Keep::New);
        assert_eq!(keep(&low, &high, true, soon, true), Keep::New);
        assert_eq!(keep(&low, &high, true, later, false), Keep::New);
        assert_eq!(keep(&high, &low, false, later, true), Keep::New);
    }
}
