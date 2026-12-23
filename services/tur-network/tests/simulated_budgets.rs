// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! What a trusted node may ask of another one, on a simulated network. Nothing
//! here uses a real network, a clock or randomness.
//!
//! Node A sets the limits, which are very low here. B is a node of the same
//! person, and C is one of somebody else.

mod support;

use support::Network;
use tur_network::codes::NetworkCode;
use tur_network::exchange::SiteRequest;
use tur_network::record::Ability;
use tur_network::settings::Settings;
use tur_network::site::publish;
use tur_network::trust::Role;
use tur_network::wire::{OpenReply, Protocol, encode_body};
use tur_network::{Action, Command, Event, NodeId, Notice, SiteId, SiteSecret};

struct Three {
    network: Network,
    a: NodeId,
    b: NodeId,
    c: NodeId,
}

fn three(change: impl FnOnce(&mut Settings)) -> Three {
    let mut network = Network::new();
    let a = network.add(1, true);
    let b = network.add(2, true);
    let c = network.add(3, true);
    network.configure(a, change);
    network.pair(a, Role::OwnNode, b, Role::OwnNode);
    network.pair(a, Role::Peer, c, Role::Peer);
    Three { network, a, b, c }
}

/// How often A said that this node was refused something for this reason.
fn reports(network: &Network, a: NodeId, peer: NodeId, code: NetworkCode) -> usize {
    let refused = Notice::Refused { peer, code };
    let notices = network.notices(a).iter();
    notices.filter(|notice| **notice == refused).count()
}

/// Opens a stream to a node in the name of another one. Returns whether it was
/// accepted.
fn open(
    network: &mut Network,
    node: NodeId,
    remote: NodeId,
    stream: u64,
    protocol: Protocol,
) -> bool {
    let event = Event::StreamOpened {
        stream,
        remote,
        protocol: protocol.as_str().to_owned(),
        by_remote: true,
        token: None,
    };
    let body = encode_body(&OpenReply::accepted()).expect("encoded");
    let accepted = Action::SendFrame { stream, body };
    network.inject(node, event).contains(&accepted)
}

#[test]
fn a_node_that_sends_too_many_messages_waits_and_loses_none() {
    let Three {
        mut network,
        a,
        b,
        c,
    } = three(|settings| settings.peer_messages_per_minute = 3);
    let expected: Vec<String> = (1..=6).map(|number| format!("message {number}")).collect();
    for body in &expected {
        network.send(c, a, body);
    }
    assert_eq!(network.delivered(a), expected[..3]);
    assert_eq!(network.node(c).state().outbox.waiting(&a), 3);
    // It is said once, and not for every message.
    let code = NetworkCode::MessagesOverBudget;
    assert_eq!(reports(&network, a, c, code), 1);

    network.advance(400);
    let mut delivered = network.delivered(a);
    delivered.sort_unstable();
    assert_eq!(delivered, expected);
    assert_eq!(network.node(c).state().outbox.waiting(&a), 0);
    let reported = reports(&network, a, c, code);
    assert!((1..=7).contains(&reported), "{reported}");

    // A node of the same person has ten times as much.
    for body in &expected {
        network.send(b, a, body);
    }
    assert_eq!(network.delivered(a).len(), 12);
    assert_eq!(reports(&network, a, b, code), 0);
}

#[test]
fn a_node_has_a_few_streams_of_each_protocol() {
    let Three {
        mut network, a, c, ..
    } = three(|settings| settings.peer_streams_per_protocol = 2);
    assert!(open(&mut network, a, c, 9001, Protocol::Ping));
    assert!(open(&mut network, a, c, 9002, Protocol::Ping));
    assert!(!open(&mut network, a, c, 9003, Protocol::Ping));
    assert!(!open(&mut network, a, c, 9004, Protocol::Ping));
    let code = NetworkCode::StreamsOverBudget;
    assert_eq!(reports(&network, a, c, code), 1);
    // Another protocol is counted apart, and a stream that ends makes room.
    assert!(open(&mut network, a, c, 9005, Protocol::Site));
    network.inject(a, Event::StreamClosed { stream: 9001 });
    assert!(open(&mut network, a, c, 9006, Protocol::Ping));
}

#[test]
fn a_node_that_fetches_too_much_gets_the_rest_later() {
    // The records of the site have less than 1500 bytes, each file has 1000.
    let Three {
        mut network, a, c, ..
    } = three(|settings| settings.peer_blob_bytes_per_hour = 2600);
    network.allow(a, c, &[Ability::BlobFetch]);
    let files: Vec<(String, Vec<u8>)> = (1..=4u8)
        .map(|number| (format!("{number}.bin"), vec![number; 1000]))
        .collect();
    let secret = SiteSecret::from_seed([77; 32]);
    let mut store = network.store(a);
    let now = network.now();
    let result = publish(&mut store, &secret, None, files, "A site", now);
    let (envelope, record) = result.expect("published");
    network.command(a, Command::PublishedSite { envelope });
    let site = record.site;
    network.command(c, Command::FetchSite { site, from: None });
    let fetched = Notice::SiteFetched {
        site,
        seq: 1,
        root: record.root,
    };
    network.leap(50);
    assert!(!network.notices(c).contains(&fetched));
    let code = NetworkCode::BlobsOverBudget;
    assert_eq!(reports(&network, a, c, code), 1);
    network.leap(200);
    assert!(network.notices(c).contains(&fetched));
}

#[test]
fn a_node_that_asks_too_much_about_sites_is_cut_short() {
    let Three {
        mut network, a, c, ..
    } = three(|settings| settings.peer_site_questions_per_minute = 5);
    let site: SiteId = SiteSecret::from_seed([77; 32]).site_id();
    let body = encode_body(&SiteRequest::Latest { site }).expect("encoded");
    let ask = |network: &mut Network, stream: u64| {
        let body = body.clone();
        let actions = network.inject(a, Event::Frame { stream, body });
        actions
            .iter()
            .any(|action| matches!(action, Action::SendFrame { stream: on, .. } if *on == stream))
    };
    assert!(open(&mut network, a, c, 9001, Protocol::Site));
    for _ in 0..5 {
        assert!(ask(&mut network, 9001));
    }
    assert!(!ask(&mut network, 9001));
    // A new stream does not help, and it is not reported again.
    assert!(open(&mut network, a, c, 9002, Protocol::Site));
    assert!(!ask(&mut network, 9002));
    let code = NetworkCode::QuestionsOverBudget;
    assert_eq!(reports(&network, a, c, code), 1);
    network.advance(60);
    assert!(open(&mut network, a, c, 9003, Protocol::Site));
    assert!(ask(&mut network, 9003));
}
