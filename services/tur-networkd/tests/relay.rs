// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Two daemons that can reach each other only through a relay. The relay runs
//! inside the test process.

mod support;

use iroh::test_utils::run_relay_server;
use iroh::tls::CaTlsConfig;
use tur_network::settings::Settings;
use tur_networkd::control::Path;

use support::{TestNode, pair, taking_part, until};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_nodes_meet_at_the_relay_of_their_settings() {
    // The server runs until it is dropped.
    let (_map, relay, _server) = run_relay_server().await.expect("a relay");
    let settings = Settings {
        relays: vec![relay.to_string()],
        ..taking_part()
    };
    let mut nodes: Vec<TestNode> = Vec::new();
    for number in [1, 2] {
        let mut node = TestNode::new(number, &settings);
        // Neither has a direct address, so neither can tell one. Without this
        // the transport would find a direct path between two programs on one
        // computer by itself.
        node.config.testing.relay_only = true;
        // The certificate of the relay is signed by nobody.
        node.config.testing.relay_tls = Some(CaTlsConfig::insecure_skip_verify());
        node.start().await;
        nodes.push(node);
    }
    let [a, b] = nodes.as_slice() else {
        panic!("two nodes were started");
    };
    until("both are at the relay", || {
        nodes
            .iter()
            .all(|node| node.status().addresses == [relay.to_string()])
    })
    .await;
    assert!(a.status().listening.is_empty());
    pair(a, b).await;

    a.send(b, "through the relay").expect("accepted");
    b.send(a, "and back").expect("accepted");
    until("both messages arrived", || {
        b.mailbox() == ["through the relay"] && a.mailbox() == ["and back"]
    })
    .await;
    for (node, other) in [(a, b), (b, a)] {
        until("the path is known", || {
            node.status_of(other)
                .is_some_and(|peer| peer.path == Some(Path::Relayed))
        })
        .await;
    }
}
