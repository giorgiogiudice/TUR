// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Daemons that talk to each other over 127.0.0.1, without any relay or
//! discovery.

mod support;

use std::net::UdpSocket;
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use iroh::endpoint::{ConnectionError, presets};
use iroh::{Endpoint, EndpointAddr, PublicKey, SecretKey};
use tokio::time::{sleep, timeout};
use tur_network::settings::Settings;
use tur_network::wire::{Open, Protocol, encode_body, encode_frame};
use tur_network::{NetworkCode, NodeId};
use tur_networkd::ShellCode;
use tur_networkd::control::{Call, Nothing, Participation, Path, Revoke};
use tur_networkd::links::CloseCode;
use tur_networkd::transport::ALPN;

use support::{PATIENCE, TestNode, pair, taking_part, until};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn three_nodes_pair_and_two_of_them_stay_strangers() {
    let a = TestNode::started(1).await;
    let b = TestNode::started(2).await;
    let c = TestNode::started(3).await;
    pair(&a, &b).await;
    pair(&a, &c).await;

    for other in [&b, &c] {
        let here = a.peer(other).expect("known");
        let there = other.peer(&a).expect("known");
        assert!(here.short_code.is_some());
        assert_eq!(here.short_code, there.short_code);
        assert_eq!(here.label, other.config.label);
        assert_eq!(there.label, a.config.label);
        assert_eq!(other.peers().len(), 1);
        until("there is a direct connection", || {
            a.is_connected(other)
                && other
                    .status_of(&a)
                    .is_some_and(|peer| peer.path == Some(Path::Direct))
        })
        .await;
    }
    assert_eq!(a.peers().len(), 2);
    assert_ne!(
        a.peer(&b).and_then(|peer| peer.short_code),
        a.peer(&c).and_then(|peer| peer.short_code)
    );
    assert!(b.status_of(&c).is_none());
    assert!(c.status_of(&b).is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn messages_arrive_exactly_once() {
    let a = TestNode::started(1).await;
    let b = TestNode::started(2).await;
    let c = TestNode::started(3).await;
    pair(&a, &b).await;
    pair(&a, &c).await;
    let events = [a.subscribe(), b.subscribe(), c.subscribe()];

    a.send(&b, "from a to b").expect("accepted");
    b.send(&a, "from b to a").expect("accepted");
    a.send(&c, "from a to c").expect("accepted");

    let nodes = [&a, &b, &c];
    until("every message arrived", || {
        nodes.iter().all(|node| !node.mailbox().is_empty())
            && events.iter().all(|events| !events.messages().is_empty())
    })
    .await;
    until("every message is acknowledged", || {
        nodes
            .iter()
            .all(|node| node.status().peers.iter().all(|peer| peer.outbox == 0))
    })
    .await;
    // Time for a second copy, if there were one.
    sleep(Duration::from_secs(1)).await;
    let expected = ["from b to a", "from a to b", "from a to c"];
    for ((node, events), text) in nodes.iter().zip(&events).zip(expected) {
        assert_eq!(node.mailbox(), [text]);
        assert_eq!(events.messages(), [text]);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn messages_wait_for_a_node_that_is_away() {
    let a = TestNode::started(1).await;
    let mut b = TestNode::started(2).await;
    let c = TestNode::started(3).await;
    pair(&a, &b).await;
    pair(&a, &c).await;

    b.stop().await;
    until("a notices", || !a.is_connected(&b)).await;
    for text in ["one", "two", "three"] {
        a.send(&b, text).expect("accepted");
    }
    assert_eq!(a.status_of(&b).map(|peer| peer.outbox), Some(3));

    a.send(&c, "meanwhile").expect("accepted");
    c.send(&a, "all is well").expect("accepted");
    until("the others go on", || {
        c.mailbox() == ["meanwhile"] && a.mailbox() == ["all is well"]
    })
    .await;

    // The daemon gets another port. It dials a, whose address it has saved.
    b.start().await;
    until("everything arrived", || b.mailbox().len() >= 3).await;
    until("everything is acknowledged", || {
        a.status_of(&b).is_some_and(|peer| peer.outbox == 0)
    })
    .await;
    assert_eq!(b.mailbox(), ["one", "two", "three"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_revoked_node_is_out_at_once_and_stays_out() {
    let a = TestNode::started(1).await;
    let c = TestNode::started(3).await;
    pair(&a, &c).await;
    until("they are connected", || a.is_connected(&c)).await;
    let events = a.subscribe();

    let revoke = Call::Revoke(Revoke {
        node: c.id.to_string(),
    });
    assert_eq!(a.call::<Nothing>(&revoke), Ok(Nothing {}));
    assert!(!a.is_connected(&c));
    assert!(a.peer(&c).is_some_and(|peer| peer.revoked_at.is_some()));

    // The other node does not know why, and tries again.
    c.send(&a, "let me in").expect("accepted");
    until("it was refused", || {
        events.refused(&c.id, NetworkCode::PeerRevoked.as_str())
    })
    .await;
    assert!(!a.is_connected(&c));
    assert!(a.mailbox().is_empty());
    assert_eq!(c.status_of(&a).map(|peer| peer.outbox), Some(1));
    let refused = a.send(&c, "goodbye").expect_err("revoked");
    assert_eq!(refused.code, NetworkCode::PeerRevoked.as_str());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_listens_unless_both_settings_say_so() {
    // What a ticket looks like does not matter here.
    let check = |node: &TestNode, code: &str| {
        assert_eq!(node.status().listening, Vec::<String>::new());
        assert_eq!(node.status().addresses, Vec::<String>::new());
        assert_eq!(node.invite().expect_err("refused").code, code);
        assert_eq!(node.join("a ticket").expect_err("refused").code, code);
    };
    let disabled = NetworkCode::NodeDisabled.as_str();

    let mut node = TestNode::new(
        1,
        &Settings {
            enabled: false,
            ..taking_part()
        },
    );
    node.start().await;
    check(&node, disabled);
    let refused = node.send(&node, "hello").expect_err("refused");
    assert_eq!(refused.code, disabled);

    let on: Participation = node.call(&Call::Enable(Nothing {})).expect("switched on");
    assert!(on.enabled && on.listen);
    let [address] = on.listening.as_slice() else {
        panic!("not one socket: {:?}", on.listening);
    };
    assert!(address.starts_with("127.0.0.1:"), "{address}");
    assert!(UdpSocket::bind(address).is_err(), "the port is in use");
    assert!(node.invite().is_ok());

    let off: Participation = node.call(&Call::Disable(Nothing {})).expect("switched off");
    assert!(!off.enabled);
    check(&node, disabled);
    until("the port is free", || UdpSocket::bind(address).is_ok()).await;

    let mut silent = TestNode::new(
        2,
        &Settings {
            listen: false,
            ..taking_part()
        },
    );
    silent.start().await;
    check(&silent, ShellCode::NotListening.as_str());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stranger_is_turned_away() {
    let a = TestNode::started(1).await;
    let events = a.subscribe();
    let key = SecretKey::from_bytes(&[9; 32]);
    let stranger = NodeId::from_bytes(*key.public().as_bytes());
    let endpoint = Endpoint::builder(presets::Minimal)
        .secret_key(key)
        .clear_ip_transports()
        .bind_addr("127.0.0.1:0")
        .expect("an address")
        .bind()
        .await
        .expect("bound");

    let mut address = EndpointAddr::new(PublicKey::from_bytes(a.id.as_bytes()).expect("a key"));
    for listening in a.status().listening {
        address = address.with_ip_addr(listening.parse().expect("an address"));
    }
    let connected = timeout(PATIENCE, endpoint.connect(address, ALPN))
        .await
        .expect("an answer");
    // It may be closed so quickly that the attempt itself fails.
    if let Ok(connection) = connected {
        if let Ok((mut send, _recv)) = connection.open_bi().await {
            let body = encode_body(&Open::new(Protocol::Message)).expect("encodes");
            let _ = send
                .write_all(&encode_frame(&body).expect("encodes"))
                .await;
        }
        let end = timeout(PATIENCE, connection.closed())
            .await
            .expect("it is closed");
        let ConnectionError::ApplicationClosed(close) = end else {
            panic!("closed in another way: {end}");
        };
        assert_eq!(
            close.error_code.into_inner(),
            u64::from(CloseCode::NotWanted.number())
        );
    }
    until("it was refused", || {
        events.refused(&stranger, NetworkCode::PeerUnknown.as_str())
    })
    .await;
    let status = a.status();
    assert!(status.peers.is_empty());
    assert_eq!(status.mailbox, 0);
    assert!(events.messages().is_empty());
    endpoint.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn there_is_one_daemon_with_a_private_socket() {
    let mut a = TestNode::started(1).await;
    let metadata = std::fs::metadata(&a.config.control).expect("the socket exists");
    assert_eq!(metadata.permissions().mode() & 0o777, 0o600);

    // The same state with another socket: the lock is in the way.
    let mut second = a.config.clone();
    second.control = a.directory().join("other").join("control.sock");
    let failure = timeout(PATIENCE, tur_networkd::run(second, std::future::pending()))
        .await
        .expect("it does not start")
        .expect_err("refused");
    assert_eq!(failure.code, ShellCode::AlreadyRunning.as_str());

    // Another state with the same socket: somebody answers on it.
    let mut third = TestNode::new(2, &taking_part());
    third.config.control = a.config.control.clone();
    let failure = timeout(
        PATIENCE,
        tur_networkd::run(third.config.clone(), std::future::pending()),
    )
    .await
    .expect("it does not start")
    .expect_err("refused");
    assert_eq!(failure.code, ShellCode::AlreadyRunning.as_str());

    // The first one is not disturbed, and stops when asked.
    assert!(a.status().enabled);
    assert_eq!(a.call::<Nothing>(&Call::Shutdown(Nothing {})), Ok(Nothing {}));
    a.ended().await;
    assert!(!a.config.control.exists());
}
