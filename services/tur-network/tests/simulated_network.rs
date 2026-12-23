// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Whole nodes talking to each other over a simulated network
//! (`support/mod.rs`). Nothing here uses a real network, a clock or
//! randomness.

mod support;

use support::Network;
use tur_network::codes::NetworkCode;
use tur_network::envelope::Envelope;
use tur_network::pairing::{PairRequest, Ticket};
use tur_network::record::{AddrHint, Revocation};
use tur_network::trust::Role;
use tur_network::wire::{OpenReply, Protocol, encode_body};
use tur_network::{Action, Command, Event, NodeId, NodeSecret, Notice};

/// Longer than the longest wait between two attempts to connect.
const LONG_ENOUGH: u64 = 400;

/// Nodes A, B and C. A has invited both, B as a node of its own; B and C have
/// never paired.
struct Three {
    network: Network,
    a: NodeId,
    b: NodeId,
    c: NodeId,
}

fn three() -> Three {
    let mut network = Network::new();
    let a = network.add(1, true);
    let b = network.add(2, true);
    let c = network.add(3, true);
    network.pair(a, Role::OwnNode, b, Role::OwnNode);
    network.pair(a, Role::Peer, c, Role::Peer);
    Three { network, a, b, c }
}

/// A stream opened by `remote`, which need not be a simulated node.
fn opened(stream: u64, remote: NodeId, protocol: Protocol) -> Event {
    Event::StreamOpened {
        stream,
        remote,
        protocol: protocol.as_str().to_owned(),
        by_remote: true,
        token: None,
    }
}

/// The bodies of the frames among some actions.
fn frames(actions: &[Action]) -> Vec<Vec<u8>> {
    actions
        .iter()
        .filter_map(|action| match action {
            Action::SendFrame { body, .. } => Some(body.clone()),
            _ => None,
        })
        .collect()
}

/// How often `code` was the reason for a refusal of `peer`.
fn refusals(notices: &[Notice], peer: NodeId, code: NetworkCode) -> usize {
    let refused = Notice::Refused { peer, code };
    let failed = Notice::PairingFailed { peer, code };
    notices
        .iter()
        .filter(|notice| **notice == refused || **notice == failed)
        .count()
}

fn numbered(count: usize) -> Vec<String> {
    (1..=count)
        .map(|number| format!("message {number}"))
        .collect()
}

#[test]
fn pairing_gives_each_side_the_right_entry_and_the_same_code() {
    let mut network = Network::new();
    let a = network.add(1, true);
    let b = network.add(2, true);
    let c = network.add(3, true);
    let with_b = network.pair(a, Role::OwnNode, b, Role::Peer);
    let with_c = network.pair(a, Role::Peer, c, Role::Peer);
    for (inviter, joiner) in [&with_b, &with_c] {
        assert_eq!(inviter, joiner);
        assert_eq!(inviter.len(), 6);
    }
    assert_ne!(with_b.0, with_c.0);

    for (node, peer, role, label) in [
        (a, b, Role::OwnNode, "node 2"),
        (a, c, Role::Peer, "node 3"),
        (b, a, Role::Peer, "node 1"),
        (c, a, Role::Peer, "node 1"),
    ] {
        let entry = network.trust(node, peer).expect("trusted");
        assert_eq!(entry.role, role);
        assert_eq!(entry.label, label);
        assert_eq!(entry.revoked_at, None);
        assert!(network.is_connected(node, peer));
        // Each has the address record of the other.
        let book = &network.node(node).state().address_book;
        assert!(book.get(&peer).is_some());
    }
    assert_eq!(network.trust(b, c), None);
    assert_eq!(network.trust(c, b), None);
}

#[test]
fn nodes_that_never_paired_open_nothing_to_each_other() {
    let Three {
        mut network, b, c, ..
    } = three();
    network.advance(60);
    assert!(!network.is_connected(b, c));

    // Somebody makes the connection all the same.
    network.dial(b, c);
    assert!(!network.is_connected(b, c));
    assert!(refusals(network.notices(c), b, NetworkCode::PeerUnknown) > 0);

    let refused = encode_body(&OpenReply::refused()).expect("encoded");
    for (index, &protocol) in Protocol::all().iter().enumerate() {
        let stream = 1_000_000 + index as u64;
        let actions = network.inject(c, opened(stream, b, protocol));
        assert_eq!(frames(&actions), vec![refused.clone()], "{protocol}");
        assert!(actions.contains(&Action::CloseStream { stream }));
    }
    assert_eq!(network.node(c).stream_count(&b), 0);

    network.send(b, c, "hello");
    let last = network.notices(b).last();
    let expected = Notice::CommandRefused {
        code: NetworkCode::PeerUnknown,
    };
    assert_eq!(last, Some(&expected));
    network.advance(60);
    assert!(network.delivered(c).is_empty());
}

#[test]
fn messages_arrive_exactly_once_in_both_directions() {
    let Three {
        mut network, a, b, ..
    } = three();
    for number in 1..=5 {
        network.send(a, b, &format!("message {number}"));
        network.send(b, a, &format!("message {number}"));
    }
    network.advance(120);
    assert_eq!(network.delivered(a), numbered(5));
    assert_eq!(network.delivered(b), numbered(5));
    for (node, peer) in [(a, b), (b, a)] {
        assert_eq!(network.node(node).state().outbox.waiting(&peer), 0);
        let acknowledged = network
            .notices(node)
            .iter()
            .filter(|notice| matches!(notice, Notice::MessageAcknowledged { .. }))
            .count();
        assert_eq!(acknowledged, 5);
    }
}

#[test]
fn messages_wait_for_a_node_that_is_cut_off() {
    let Three {
        mut network,
        a,
        b,
        c,
    } = three();
    network.cut(a, b);
    let start = network.log().len();
    for number in 1..=3 {
        network.send(a, b, &format!("message {number}"));
    }
    for minute in 1..=10 {
        network.send(a, c, &format!("message {minute}"));
        // The others notice nothing: it is there at once.
        assert_eq!(network.delivered(c), numbered(minute));
        assert!(network.is_connected(a, c));
        network.advance(60);
    }
    assert!(network.delivered(b).is_empty());
    assert_eq!(network.node(a).state().outbox.waiting(&b), 3);

    // It kept trying, and less and less often.
    let attempts = network
        .actions_since(start, a)
        .iter()
        .filter(|action| matches!(action, Action::Connect { peer, .. } if *peer == b))
        .count();
    assert!((5..=100).contains(&attempts), "{attempts} attempts");

    network.restore(a, b);
    network.advance(LONG_ENOUGH);
    assert!(network.is_connected(a, b));
    assert_eq!(network.delivered(b), numbered(3));
    assert_eq!(network.node(a).state().outbox.waiting(&b), 0);
    network.advance(LONG_ENOUGH);
    assert_eq!(network.delivered(b), numbered(3));
    assert_eq!(network.delivered(c), numbered(10));
}

#[test]
fn a_restart_loses_nothing_that_waits() {
    let Three {
        mut network, a, b, ..
    } = three();
    network.cut(a, b);
    network.send(a, b, "message 1");
    network.send(a, b, "message 2");
    network.restart(a);
    assert_eq!(network.node(a).state().outbox.waiting(&b), 2);
    assert!(network.trust(a, b).is_some());
    network.send(a, b, "message 3");
    network.restore(a, b);
    network.advance(LONG_ENOUGH);
    assert_eq!(network.delivered(b), numbered(3));
}

#[test]
fn a_restart_repeats_nothing_whose_acknowledgement_was_lost() {
    let Three {
        mut network, a, b, ..
    } = three();
    // The first message opens the stream.
    network.send(a, b, "message 1");
    network.silence(b, a);
    network.send(a, b, "message 2");
    network.advance(30);
    // It arrived, more than once, and was delivered once.
    assert_eq!(network.delivered(b), numbered(2));
    assert_eq!(network.node(a).state().outbox.waiting(&b), 1);

    network.cut(a, b);
    network.hear(b, a);
    network.restart(b);
    network.restart(a);
    network.restore(a, b);
    network.advance(LONG_ENOUGH);
    assert_eq!(network.node(a).state().outbox.waiting(&b), 0);
    assert_eq!(network.delivered(b), numbered(2));
}

#[test]
fn a_revoked_node_is_out_at_once_and_is_not_told_why() {
    let Three {
        mut network, a, c, ..
    } = three();
    network.send(a, c, "message 1");
    network.send(c, a, "message 1");
    let streams = network.node(a).stream_count(&c);
    assert!(streams >= 2, "{streams} streams");

    let start = network.log().len();
    let told = network.notices(c).len();
    network.command(a, Command::RevokePeer { peer: c });
    let actions = network.actions_since(start, a);
    // Every stream with C is closed before anything else. After that, A opens
    // one to B, to tell it.
    let revoked = Action::Notify(Notice::Revoked { peer: c });
    let closed = actions
        .iter()
        .take_while(|action| **action != revoked)
        .filter(|action| matches!(action, Action::CloseStream { .. }))
        .count();
    assert_eq!(closed, streams);
    assert!(actions.contains(&Action::CloseConnection { peer: c }));
    assert!(actions.contains(&revoked));
    assert_eq!(network.node(a).stream_count(&c), 0);
    assert!(!network.is_connected(a, c));

    // C keeps trying. Nothing gets through, and A does not call.
    network.send(c, a, "message 2");
    let start = network.log().len();
    network.advance(600);
    assert_eq!(network.delivered(a), numbered(1));
    assert!(refusals(network.notices(a), c, NetworkCode::PeerRevoked) > 0);
    for action in network.actions_since(start, a) {
        if let Action::Connect { peer, .. } | Action::OpenStream { peer, .. } = action {
            assert_ne!(peer, c);
        }
    }
    // C has been told nothing at all.
    assert_eq!(network.notices(c).len(), told);

    // What A answers is the same for C and for a node it has never seen.
    let stranger = NodeSecret::from_seed([99; 32]).node_id();
    let refused = encode_body(&OpenReply::refused()).expect("encoded");
    for (index, &protocol) in Protocol::all().iter().enumerate() {
        let stream = 1_000_000 + index as u64;
        let to_c = network.inject(a, opened(stream, c, protocol));
        let to_stranger = network.inject(a, opened(stream, stranger, protocol));
        assert_eq!(frames(&to_c), vec![refused.clone()]);
        assert_eq!(frames(&to_c), frames(&to_stranger));
    }
    // Not even an open invitation lets it in.
    network.invite(a, Role::Peer);
    let actions = network.inject(a, opened(2_000_000, c, Protocol::Pair));
    assert_eq!(frames(&actions), vec![refused]);
}

#[test]
fn the_person_can_trust_a_revoked_node_again() {
    let Three {
        mut network, a, c, ..
    } = three();
    network.command(a, Command::RevokePeer { peer: c });
    // C invites, and the person at A uses the ticket.
    network.pair(c, Role::Peer, a, Role::Peer);
    let entry = network.trust(a, c).expect("in the list");
    assert_eq!(entry.revoked_at, None);
    network.send(c, a, "message 1");
    network.advance(60);
    assert_eq!(network.delivered(a), numbered(1));
}

#[test]
fn a_node_that_is_switched_off_does_nothing() {
    let Three {
        mut network, a, b, ..
    } = three();
    let idle = network.add(4, false);
    let before = network.node(idle).state().clone();
    let start = network.log().len();
    network.advance(60);
    assert_eq!(network.actions_since(start, idle), Vec::new());
    network.command(
        idle,
        Command::SendMessage {
            id: "0".repeat(32),
            to: a,
            body: "hello".to_owned(),
        },
    );
    let refusal = Notice::CommandRefused {
        code: NetworkCode::NodeDisabled,
    };
    assert_eq!(network.notices(idle), [refusal]);
    assert_eq!(network.node(idle).state(), &before);

    // The same for one that is switched off later.
    network.command(b, Command::SetEnabled(false));
    assert!(!network.is_connected(a, b));
    let start = network.log().len();
    network.send(a, b, "message 1");
    network.advance(LONG_ENOUGH);
    // It closes what the other node opens, and that is all.
    for action in network.actions_since(start, b) {
        let closes = matches!(
            action,
            Action::CloseConnection { .. } | Action::CloseStream { .. }
        );
        assert!(closes, "{action:?}");
    }
    assert!(network.delivered(b).is_empty());

    network.command(b, Command::SetEnabled(true));
    network.advance(LONG_ENOUGH);
    assert_eq!(network.delivered(b), numbered(1));
}

#[test]
fn a_stranger_who_guesses_is_stopped_and_disturbs_nobody() {
    let Three {
        mut network, a, b, ..
    } = three();
    let late = network.add(5, true);
    let ticket = network.invite(a, Role::Peer);
    let stranger = NodeSecret::from_seed([99; 32]).node_id();
    let request = PairRequest {
        v: 1,
        proof: "00".repeat(32),
        label: "stranger".to_owned(),
    };
    let body = encode_body(&request).expect("encoded");
    for number in 1..=10 {
        let stream = 1_000_000 + number;
        network.inject(a, opened(stream, stranger, Protocol::Pair));
        network.inject(
            a,
            Event::Frame {
                stream,
                body: body.clone(),
            },
        );
        network.send(a, b, &format!("message {number}"));
        network.send(b, a, &format!("message {number}"));
    }
    // Three guesses, then the invitation is void; after two more attempts the
    // stranger is not listened to at all.
    for (code, expected) in [
        (NetworkCode::ProofInvalid, 3),
        (NetworkCode::InvitationNone, 2),
        (NetworkCode::RateLimited, 5),
    ] {
        let count = refusals(network.notices(a), stranger, code);
        assert_eq!(count, expected, "{code}");
    }
    assert_eq!(network.trust(a, stranger), None);
    assert_eq!(network.delivered(a), numbered(10));
    assert_eq!(network.delivered(b), numbered(10));

    // The invitation is void for the one it was meant for as well.
    let role = Role::Peer;
    network.command(late, Command::Join { ticket, role });
    network.advance(700);
    assert_eq!(network.trust(a, late), None);
    assert_eq!(network.trust(late, a), None);
    let expired = refusals(network.notices(late), a, NetworkCode::InvitationExpired);
    assert_eq!(expired, 1);
}

/// Nodes A and B of one person, which are paired with each other, and X. Both
/// trust X in this role.
fn two_who_trust(role: Role) -> (Network, NodeId, NodeId, NodeId) {
    let mut network = Network::new();
    let a = network.add(1, true);
    let b = network.add(2, true);
    let x = network.add(3, true);
    network.pair(a, Role::OwnNode, b, Role::OwnNode);
    network.pair(a, role, x, role);
    network.pair(b, role, x, role);
    (network, a, b, x)
}

fn is_revoked(network: &Network, id: NodeId, peer: NodeId) -> bool {
    let entry = network.trust(id, peer).expect("in the list");
    entry.revoked_at.is_some()
}

/// A revocation, signed by the node whose key is made of this number.
fn signed_revocation(issuer: u8, subject: NodeId, at: u64) -> Envelope {
    let secret = NodeSecret::from_seed([issuer; 32]);
    let revocation = Revocation {
        issuer: secret.node_id(),
        subject,
        at,
    };
    Envelope::seal(&secret, Revocation::KIND, &revocation).expect("signed")
}

/// Gives a node a revocation on a stream that `from` opened.
fn present(network: &mut Network, id: NodeId, from: NodeId, envelope: &Envelope) -> Vec<Action> {
    let stream = 3_000_000;
    network.inject(id, opened(stream, from, Protocol::Revoke));
    let body = encode_body(envelope).expect("encoded");
    let actions = network.inject(id, Event::Frame { stream, body });
    network.inject(id, Event::StreamClosed { stream });
    actions
}

#[test]
fn a_revocation_reaches_a_connected_node_of_the_same_person_at_once() {
    let (mut network, a, b, x) = two_who_trust(Role::Peer);
    assert!(network.is_connected(b, x));
    network.command(a, Command::RevokePeer { peer: x });
    assert!(is_revoked(&network, a, x));
    assert!(is_revoked(&network, b, x));
    assert!(!network.is_connected(b, x));
    let told = Notice::RevokedByOwnNode {
        peer: x,
        by: a,
        own_node: false,
    };
    assert!(network.notices(b).contains(&told));
    let delivered = Notice::RevocationDelivered {
        peer: b,
        subject: x,
        applied: true,
    };
    assert!(network.notices(a).contains(&delivered));
    // It is told once.
    let start = network.log().len();
    network.advance(60);
    for action in network.actions_since(start, a) {
        if let Action::OpenStream { protocol, .. } = action {
            assert_ne!(protocol, Protocol::Revoke.as_str());
        }
    }
    network.send(x, b, "message 1");
    network.advance(60);
    assert!(network.delivered(b).is_empty());
}

#[test]
fn a_revocation_waits_for_a_node_that_is_away_and_survives_a_restart() {
    let (mut network, a, b, x) = two_who_trust(Role::Peer);
    network.cut(a, b);
    network.command(a, Command::RevokePeer { peer: x });
    network.advance(60);
    assert!(is_revoked(&network, a, x));
    assert!(!is_revoked(&network, b, x));
    network.restart(a);
    network.restore(a, b);
    network.advance(LONG_ENOUGH);
    assert!(is_revoked(&network, b, x));
    let waiting = network.node(a).state().revocations.next_for(&b).is_some();
    assert!(!waiting);
}

#[test]
fn an_old_revocation_does_not_undo_a_new_pairing() {
    let (mut network, a, b, x) = two_who_trust(Role::Peer);
    let at = network.now();
    network.command(a, Command::RevokePeer { peer: x });
    assert!(is_revoked(&network, b, x));
    // X invites, and the person at B uses the ticket.
    network.pair(x, Role::Peer, b, Role::Peer);
    assert!(!is_revoked(&network, b, x));

    let old = Notice::Refused {
        peer: a,
        code: NetworkCode::RevocationOld,
    };
    let same = signed_revocation(1, x, at);
    let actions = present(&mut network, b, a, &same);
    assert!(actions.contains(&Action::Notify(old.clone())));
    assert!(!is_revoked(&network, b, x));
    // Also after a restart.
    network.restart(b);
    network.advance(LONG_ENOUGH);
    let actions = present(&mut network, b, a, &same);
    assert!(actions.contains(&Action::Notify(old)));
    assert!(!is_revoked(&network, b, x));

    // A new one counts.
    network.command(a, Command::RevokePeer { peer: x });
    assert!(is_revoked(&network, b, x));
}

#[test]
fn a_revocation_from_long_before_the_pairing_is_refused_when_it_comes_first() {
    let (mut network, a, b, x) = two_who_trust(Role::Peer);
    let at = network.now() - 3600;
    present(&mut network, b, a, &signed_revocation(1, x, at));
    assert!(!is_revoked(&network, b, x));
    let refused = refusals(network.notices(b), a, NetworkCode::RevocationOld);
    assert_eq!(refused, 1);
}

#[test]
fn a_revocation_by_another_person_changes_nothing_and_is_reported() {
    let Three {
        mut network,
        a,
        b,
        c,
    } = three();
    let at = network.now();
    present(&mut network, a, c, &signed_revocation(3, b, at));
    assert!(!is_revoked(&network, a, b));
    let code = NetworkCode::RevocationRefused;
    assert_eq!(refusals(network.notices(a), c, code), 1);
    // Nor does a node of the same person pass on what another one signed.
    present(&mut network, a, b, &signed_revocation(3, c, at));
    assert!(!is_revoked(&network, a, c));
    let code = NetworkCode::RecordSigner;
    assert_eq!(refusals(network.notices(a), b, code), 1);
}

#[test]
fn a_stolen_node_that_revokes_first_is_believed_and_the_person_is_told() {
    let (mut network, a, b, stolen) = two_who_trust(Role::OwnNode);
    // The thief is faster and revokes A. B cannot know better.
    network.command(stolen, Command::RevokePeer { peer: a });
    assert!(is_revoked(&network, b, a));
    let told = Notice::RevokedByOwnNode {
        peer: a,
        by: stolen,
        own_node: true,
    };
    assert!(network.notices(b).contains(&told));

    // The person revokes the stolen node at A, and B does not hear of it.
    network.command(a, Command::RevokePeer { peer: stolen });
    network.advance(LONG_ENOUGH);
    assert!(is_revoked(&network, a, stolen));
    assert!(!is_revoked(&network, b, stolen));

    // So they do it at B as well, and pair A and B again.
    network.command(b, Command::RevokePeer { peer: stolen });
    network.pair(a, Role::OwnNode, b, Role::OwnNode);
    network.advance(60);
    assert!(is_revoked(&network, b, stolen));
    assert!(!is_revoked(&network, b, a));
    assert!(!is_revoked(&network, a, b));
    network.send(a, b, "message 1");
    network.advance(60);
    assert_eq!(network.delivered(b), numbered(1));
}

/// Nodes A and B. A has invited B as a node of its own and has to confirm it;
/// B has used the ticket, which is returned as well.
fn waiting_pair() -> (Network, NodeId, NodeId, Ticket) {
    let mut network = Network::new();
    let a = network.add(1, true);
    let b = network.add(2, true);
    let ticket = network.invite_with(a, Role::OwnNode, true);
    let join = Command::Join {
        ticket: ticket.clone(),
        role: Role::OwnNode,
    };
    network.command(b, join);
    (network, a, b, ticket)
}

/// How often a node said that a pairing with this peer failed, for any
/// reason.
fn failures(network: &Network, id: NodeId, other: NodeId) -> usize {
    network
        .notices(id)
        .iter()
        .filter(|notice| matches!(notice, Notice::PairingFailed { peer, .. } if *peer == other))
        .count()
}

fn nobody_is_trusted(network: &Network, one: NodeId, other: NodeId) {
    assert_eq!(network.trust(one, other), None);
    assert_eq!(network.trust(other, one), None);
}

#[test]
fn a_confirmed_pairing_makes_both_trust_with_the_same_code() {
    let (mut network, a, b, _) = waiting_pair();
    let on_a = network.waiting(a, b);
    let on_b = network.waiting(b, a);
    assert_eq!(on_a.len(), 1);
    assert_eq!(on_b.len(), 1);
    assert_eq!((on_a[0].0.as_str(), on_a[0].1), ("node 2", Role::OwnNode));
    assert_eq!((on_b[0].0.as_str(), on_b[0].1), ("node 1", Role::OwnNode));
    assert_eq!(on_a[0].2, on_b[0].2);

    // Until A's person has said yes, B is nobody.
    network.advance(60);
    nobody_is_trusted(&network, a, b);
    assert!(network.is_connected(a, b));
    let refused = encode_body(&OpenReply::refused()).expect("encoded");
    for (index, &protocol) in Protocol::all().iter().enumerate() {
        if protocol != Protocol::Pair {
            let stream = 1_000_000 + index as u64;
            let actions = network.inject(a, opened(stream, b, protocol));
            assert_eq!(frames(&actions), vec![refused.clone()], "{protocol}");
        }
    }

    network.command(a, Command::ConfirmPairing { peer: b });
    for (node, peer) in [(a, b), (b, a)] {
        let entry = network.trust(node, peer).expect("trusted");
        assert_eq!(entry.role, Role::OwnNode);
        let short_code = on_a[0].2.clone();
        let paired = network.notices(node).iter().any(|notice| {
            matches!(notice, Notice::Paired { short_code: code, .. } if *code == short_code)
        });
        assert!(paired);
        assert_eq!(network.waiting(node, peer).len(), 1);
    }
    network.send(a, b, "message 1");
    assert_eq!(network.delivered(b), numbered(1));
    // There is nothing left to confirm.
    network.command(a, Command::ConfirmPairing { peer: b });
    let expected = Notice::CommandRefused {
        code: NetworkCode::PairingUnknown,
    };
    assert_eq!(network.notices(a).last(), Some(&expected));
}

#[test]
fn a_rejected_pairing_trusts_nobody_and_spends_the_ticket() {
    let (mut network, a, b, ticket) = waiting_pair();
    network.command(a, Command::RejectPairing { peer: b });
    nobody_is_trusted(&network, a, b);
    assert!(!network.is_connected(a, b));
    let rejected = refusals(network.notices(a), b, NetworkCode::PairingRejected);
    assert_eq!(rejected, 1);
    // B learns that it was refused, and not why.
    let refused = refusals(network.notices(b), a, NetworkCode::PairRefused);
    assert_eq!(refused, 1);

    // The same ticket is of no use again, to nobody.
    let c = network.add(3, true);
    for node in [b, c] {
        let join = Command::Join {
            ticket: ticket.clone(),
            role: Role::OwnNode,
        };
        network.command(node, join);
    }
    network.advance(700);
    nobody_is_trusted(&network, a, b);
    nobody_is_trusted(&network, a, c);
    assert_eq!(network.waiting(a, b).len(), 1);
    assert!(network.waiting(a, c).is_empty());
}

#[test]
fn a_thief_who_joins_first_can_be_rejected_and_the_rightful_joiner_needs_a_new_ticket() {
    let mut network = Network::new();
    let a = network.add(1, true);
    let b = network.add(2, true);
    let thief = network.add(66, true);
    let role = Role::OwnNode;
    let ticket = network.invite_with(a, role, true);
    // Both have the ticket, and the thief is faster.
    for node in [thief, b] {
        let ticket = ticket.clone();
        network.command(node, Command::Join { ticket, role });
    }

    // A's person expects the digits that B shows. B shows none, and the name
    // is not B's.
    let on_a = network.waiting(a, thief);
    assert_eq!(on_a.len(), 1);
    assert_eq!(on_a[0].0, "node 66");
    assert!(network.waiting(a, b).is_empty());
    assert!(network.waiting(b, a).is_empty());

    network.command(a, Command::RejectPairing { peer: thief });
    network.advance(700);
    nobody_is_trusted(&network, a, thief);
    // The ticket is spent, so B did not get in with it either.
    nobody_is_trusted(&network, a, b);
    assert_eq!(failures(&network, b, a), 1);

    let ticket = network.invite_with(a, role, true);
    network.command(b, Command::Join { ticket, role });
    let digits = |shown: Vec<(String, Role, String)>| shown.last().map(|one| one.2.clone());
    let on_a = digits(network.waiting(a, b));
    assert!(on_a.is_some());
    assert_eq!(on_a, digits(network.waiting(b, a)));
    network.command(a, Command::ConfirmPairing { peer: b });
    assert!(network.trust(a, b).is_some());
    assert!(network.trust(b, a).is_some());
    assert_eq!(network.trust(a, thief), None);
}

#[test]
fn a_pairing_nobody_confirms_ends_after_ten_minutes() {
    let (mut network, a, b, _) = waiting_pair();
    network.advance(599);
    assert_eq!(failures(&network, a, b), 0);
    assert_eq!(failures(&network, b, a), 0);
    network.advance(2);
    for (node, peer) in [(a, b), (b, a)] {
        let code = NetworkCode::PairingUnconfirmed;
        assert_eq!(refusals(network.notices(node), peer, code), 1);
        assert_eq!(failures(&network, node, peer), 1);
    }
    network.command(a, Command::ConfirmPairing { peer: b });
    nobody_is_trusted(&network, a, b);
    assert!(!network.is_connected(a, b));
}

#[test]
fn a_restart_of_the_inviter_ends_a_pairing_that_waits() {
    let (mut network, a, b, _) = waiting_pair();
    network.restart(a);
    network.command(a, Command::ConfirmPairing { peer: b });
    let expected = Notice::CommandRefused {
        code: NetworkCode::PairingUnknown,
    };
    assert_eq!(network.notices(a).last(), Some(&expected));
    network.advance(700);
    nobody_is_trusted(&network, a, b);
    // B asked again and again and was not heard.
    assert_eq!(network.waiting(a, b).len(), 1);
    assert_eq!(failures(&network, b, a), 1);
}

#[test]
fn a_joiner_that_loses_its_connection_goes_on_waiting() {
    let (mut network, a, b, _) = waiting_pair();
    network.cut(a, b);
    network.advance(5);
    // Confirmed while B is away: trusted only once it is back.
    network.command(a, Command::ConfirmPairing { peer: b });
    nobody_is_trusted(&network, a, b);
    network.restore(a, b);
    network.advance(120);
    assert!(network.trust(a, b).is_some());
    assert!(network.trust(b, a).is_some());
    // Nobody was asked twice.
    assert_eq!(network.waiting(a, b).len(), 1);
    assert_eq!(network.waiting(b, a).len(), 1);
}

#[test]
fn an_invitation_without_confirmation_pairs_at_once() {
    let mut network = Network::new();
    let a = network.add(1, true);
    let b = network.add(2, true);
    let codes = network.pair(a, Role::Peer, b, Role::Peer);
    assert_eq!(codes.0, codes.1);
    assert!(network.waiting(a, b).is_empty());
    assert!(network.waiting(b, a).is_empty());
    assert!(network.trust(a, b).is_some());
    assert!(network.trust(b, a).is_some());
}

#[test]
fn my_nodes_tell_each_other_where_my_peers_are() {
    let Three {
        mut network,
        a,
        b,
        c,
    } = three();
    let hint = |addr: &str| AddrHint::Direct {
        addr: addr.to_owned(),
    };
    let known = |network: &Network, node: NodeId, peer: NodeId| -> Vec<AddrHint> {
        let book = &network.node(node).state().address_book;
        book.get(&peer)
            .map(|record| record.hints.clone())
            .unwrap_or_default()
    };
    // B does not trust C, so it does not keep what A says about C.
    assert_eq!(known(&network, b, c), Vec::new());

    network.pair(b, Role::Peer, c, Role::Peer);
    assert_eq!(known(&network, b, c), vec![hint("10.0.0.3:4433")]);
    // C moves while B cannot reach it. B hears of it from A.
    network.cut(b, c);
    network.advance(10);
    network.set_address(c, "10.0.0.33:4433");
    network.advance(10);
    assert_eq!(known(&network, a, c), vec![hint("10.0.0.33:4433")]);
    assert_eq!(known(&network, b, c), vec![hint("10.0.0.33:4433")]);

    // C is no node of the same person, so it hears nothing about B from A.
    network.set_address(b, "10.0.0.22:4433");
    network.advance(10);
    assert_eq!(known(&network, a, b), vec![hint("10.0.0.22:4433")]);
    assert_eq!(known(&network, c, b), vec![hint("10.0.0.2:4433")]);
}
