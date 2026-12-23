// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Sites that travel between whole daemons over 127.0.0.1 and are read like a
//! browser would. Also the pairing that waits for a person, and revocations
//! that travel between the computers of one person.
//!
//! Time passes as it does for people: the daemons tick once a second. A host
//! is offered a site at the first tick after it was asked for, and audited at
//! the first tick after it has stored it, so nothing here waits for one of
//! the long intervals of the core.

mod support;

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use tokio::time::{sleep, timeout};
use tur_network::record::Ability;
use tur_network::trust::Role;
use tur_network::{NetworkCode, SiteId, SiteSecret};
use tur_networkd::ShellCode;
use tur_networkd::control::{
    Call, Nothing, Reason, Revoke, SiteExport, SiteImport, SiteName, SiteUnpin, Sites, Work,
};

use support::{PATIENCE, Scratch, TestNode, ask, pair, pair_as, pattern, taking_part, until};

/// The files of the first site: a page, a style sheet, something with several
/// chunks and a directory.
fn small_site(text: &str) -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("index.html", format!("<h1>{text}</h1>").into_bytes()),
        ("css/style.css", b"h1 { color: green }".to_vec()),
        ("picture.png", pattern(1, 700 * 1024)),
        ("notes/index.html", b"<p>notes".to_vec()),
    ]
}

fn write_files(directory: &Path, files: &[(&str, Vec<u8>)]) {
    for (path, bytes) in files {
        let path = directory.join(path);
        fs::create_dir_all(path.parent().expect("a directory")).expect("created");
        fs::write(path, bytes).expect("written");
    }
}

/// Reads every file of a site through the gateway of a node.
async fn read_all(node: &TestNode, site: SiteId, files: &[(&str, Vec<u8>)]) {
    for (path, bytes) in files {
        let page = node.browse(site, &format!("/{path}")).await;
        assert_eq!(page.status, 200, "{path}");
        assert!(page.body == *bytes, "{path} is another file");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_site_is_published_fetched_and_read_through_the_gateway() {
    let a = TestNode::started(1).await;
    let b = TestNode::with_gateway(2).await;
    pair(&a, &b).await;
    a.allow(&b, &[Ability::BlobFetch], None);

    let source = Scratch::new();
    let files = small_site("one");
    write_files(source.path(), &files);
    let site = a.create_site("garden");
    assert_eq!(a.publish("garden", source.path()).await, 1);
    // Nobody has it before they fetch it.
    assert_eq!(b.browse(site, "/").await.status, 404);

    let events = b.subscribe();
    assert_eq!(b.fetch(site, None).await, 1);
    let status = b.site(site).expect("known");
    assert!(status.complete && !status.site.own);
    assert_eq!(status.site.title, "The garden");
    assert_eq!(status.pins.len(), 1);
    assert_eq!(status.pins[0].reason, Reason::Fetched);
    read_all(&b, site, &files).await;

    let page = b.browse(site, "/").await;
    assert_eq!(page.body, files[0].1);
    for (name, value) in [
        ("Content-Type", "text/html"),
        ("X-Content-Type-Options", "nosniff"),
        ("Referrer-Policy", "no-referrer"),
        ("Cross-Origin-Resource-Policy", "same-origin"),
        ("Cache-Control", "no-cache"),
        (
            "Content-Security-Policy",
            "default-src 'self'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'",
        ),
    ] {
        assert_eq!(page.header(name), Some(value));
    }
    assert!(
        page.header("ETag")
            .is_some_and(|tag| tag.starts_with("\"b"))
    );
    let style = b.browse(site, "/css/style.css").await;
    assert_eq!(style.header("Content-Type"), Some("text/css"));
    let notes = b.browse(site, "/notes/").await;
    assert_eq!(notes.body, b"<p>notes");
    let port = b.port();
    let host = format!("{site}.localhost:{port}");
    let head = ask(port, "HEAD", &host, "/picture.png").await;
    assert_eq!(head.status, 200);
    assert_eq!(head.header("Content-Length"), Some("716800"));
    assert!(head.body.is_empty());

    // A later version comes by itself.
    let mut files = small_site("two");
    files.push(("new.txt", b"new".to_vec()));
    write_files(source.path(), &files);
    assert_eq!(a.publish("garden", source.path()).await, 2);
    until("the new version arrived", || b.version_of(site) == Some(2)).await;
    read_all(&b, site, &files).await;
    until("it was told", || !events.named("site_updated").is_empty()).await;
    for node in [&a, &b] {
        assert_eq!(node.status().slow_streams, 0);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_gateway_answers_for_nothing_but_its_sites() {
    let mut a = TestNode::with_gateway(1).await;
    let source = Scratch::new();
    write_files(source.path(), &[("index.html", b"content one".to_vec())]);
    let one = a.create_site("one");
    a.publish("one", source.path()).await;
    write_files(source.path(), &[("only-two.html", b"content two".to_vec())]);
    let two = a.create_site("two");
    a.publish("two", source.path()).await;
    // Created and not published: there is nothing to show.
    let three = a.create_site("three");

    // The names are there after a restart, and the sites are as well.
    a.stop().await;
    a.start().await;
    let known: Sites = a.call(&Call::SiteList(Nothing {})).expect("the sites");
    for (site, name) in [(one, "one"), (two, "two"), (three, "three")] {
        let found = known.sites.iter().find(|known| known.site == site);
        let found = found.expect("known");
        assert_eq!(found.names, [name]);
        assert!(found.own);
    }

    let port = a.port();
    let host = |site: SiteId| format!("{site}.localhost:{port}");
    assert_eq!(a.browse(one, "/").await.body, b"content one");
    assert_eq!(a.browse(two, "/only-two.html").await.body, b"content two");
    let unknown = SiteSecret::from_seed([77; 32]).site_id();
    for (method, host, target, status) in [
        ("GET", format!("example.com:{port}"), "/", 421),
        ("GET", format!("127.0.0.1:{port}"), "/", 421),
        ("GET", format!("localhost:{port}"), "/", 421),
        ("GET", format!("{one}.localhost:1"), "/", 421),
        ("GET", format!("{one}.example.com:{port}"), "/", 421),
        ("GET", host(one), "/only-two.html", 404),
        ("GET", host(unknown), "/", 404),
        ("GET", host(three), "/", 404),
        ("GET", host(one), "/../index.html", 400),
        ("GET", host(one), "/%2e%2e/index.html", 400),
        ("GET", host(one), "http://example.com/", 400),
        ("POST", host(one), "/", 405),
    ] {
        let page = ask(port, method, &host, target).await;
        assert_eq!(page.status, status, "{method} {host} {target}");
        let body = String::from_utf8_lossy(&page.body).into_owned();
        assert!(!body.contains("content"), "{body}");
        assert_eq!(page.header("X-Content-Type-Options"), Some("nosniff"));
    }

    let withdraw = Call::SiteWithdraw(SiteName {
        site: "two".to_owned(),
    });
    assert_eq!(a.call::<Nothing>(&withdraw), Ok(Nothing {}));
    assert_eq!(a.browse(two, "/only-two.html").await.status, 404);
    assert_eq!(a.browse(one, "/").await.status, 200);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_gateway_does_not_start_where_others_could_reach_it() {
    let mut node = TestNode::new(1, &taking_part());
    node.config.gateway = "0.0.0.0:0".parse().ok();
    let failure = timeout(
        PATIENCE,
        tur_networkd::run(node.config.clone(), std::future::pending()),
    )
    .await
    .expect("it does not start")
    .expect_err("refused");
    assert_eq!(failure.code, ShellCode::GatewayNotLoopback.as_str());
    assert!(!node.config.control.exists());
}

/// Makes `host` keep sites for `publisher`, in a failure domain that the
/// publisher has noted.
fn keep_for(publisher: &TestNode, host: &TestNode, domain: &str) {
    publisher.allow(host, &[Ability::BlobFetch], Some(domain));
    host.allow(publisher, &[Ability::BlobStore], None);
    assert!(host.host().enabled);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_site_outlives_the_computer_that_published_it() {
    let mut a = TestNode::started(1).await;
    let mut b = TestNode::with_gateway(2).await;
    let c = TestNode::started(3).await;
    let d = TestNode::started(4).await;
    let e = TestNode::with_gateway(5).await;
    for (host, domain) in [(&b, "home"), (&c, "office"), (&d, "garage")] {
        pair(&a, host).await;
        keep_for(&a, host, domain);
    }
    pair(&b, &e).await;
    b.allow(&e, &[Ability::BlobFetch], None);

    let source = Scratch::new();
    let files = small_site("lasting");
    write_files(source.path(), &files);
    let site = a.create_site("lasting");
    a.publish("lasting", source.path()).await;
    let asked = a.replicate(site, 3);
    assert_eq!((asked.asked, asked.answered), (3, 0));
    until("three hosts answered an audit", || a.answered(site) == 3).await;
    let kept = b.site(site).expect("known");
    assert!(kept.complete);
    assert_eq!(kept.pins[0].reason, Reason::Hosted);
    assert_eq!(kept.pins[0].for_node, Some(a.id));
    // It is kept for others, so it is not shown to the browser there.
    assert_eq!(b.browse(site, "/").await.status, 404);

    a.stop().await;
    until("the publisher is gone", || !b.is_connected(&a)).await;
    assert_eq!(e.fetch(site, None).await, 1);
    read_all(&e, site, &files).await;

    b.stop().await;
    until("the host is gone", || !e.is_connected(&b)).await;
    read_all(&e, site, &files).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn hosts_in_one_place_count_once() {
    let a = TestNode::started(1).await;
    let b = TestNode::started(2).await;
    let c = TestNode::started(3).await;
    for host in [&b, &c] {
        pair(&a, host).await;
        keep_for(&a, host, "home");
    }
    let source = Scratch::new();
    write_files(source.path(), &[("index.html", b"twice".to_vec())]);
    let site = a.create_site("twice");
    a.publish("twice", source.path()).await;
    a.replicate(site, 2);
    until("both keep it", || {
        [&b, &c]
            .iter()
            .all(|host| host.site(site).is_ok_and(|status| status.complete))
    })
    .await;
    until("somebody answered", || a.answered(site) >= 1).await;
    // Time for the audit of the other one.
    sleep(Duration::from_secs(4)).await;
    assert_eq!(a.answered(site), 1);
    // Both had answered: only the note about the place was in the way.
    a.allow(&c, &[Ability::BlobFetch], Some("office"));
    assert_eq!(a.answered(site), 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_person_decides_who_is_trusted() {
    let a = TestNode::started(1).await;
    let b = TestNode::started(2).await;
    let c = TestNode::started(3).await;
    let events = [a.subscribe(), b.subscribe(), c.subscribe()];

    let ticket = a.invite().expect("a ticket");
    b.join(&ticket).expect("asked");
    until("b waits", || {
        a.pairing(&b).is_some() && b.pairing(&a).is_some()
    })
    .await;
    // The ticket is used, so nobody else gets in with it. While no other
    // invitation is open, a stranger does not even keep a connection, and is
    // not told why.
    c.join(&ticket).expect("asked");
    until("c was turned away", || {
        events[0].refused(&c.id, NetworkCode::PeerUnknown.as_str())
    })
    .await;
    // With another one open it can ask, and is told that its own is of no use.
    a.invite().expect("another ticket");
    until("c was told", || events[2].pairing_failed(&a.id).is_some()).await;
    assert!(a.pairing(&c).is_none() && a.peer(&c).is_none() && c.peer(&a).is_none());
    // Only the one who invited can decide.
    let wrong = b.confirm(&a).expect_err("not here");
    assert_eq!(wrong.code, NetworkCode::PairingUnknown.as_str());
    assert!(a.pairing(&b).is_some());

    assert_eq!(a.reject(&b), Ok(Nothing {}));
    until("b was told", || events[1].pairing_failed(&a.id).is_some()).await;
    let code = NetworkCode::PairingRejected.as_str().to_owned();
    until("a was told", || {
        events[0].pairing_failed(&b.id) == Some(code.clone())
    })
    .await;
    assert!(a.pairing(&b).is_none() && b.pairing(&a).is_none());
    assert!(a.peers().is_empty() && b.peers().is_empty());
    // And the ticket is spent.
    b.join(&ticket).expect("asked");
    until("b was turned away", || {
        events[1].named("pairing_failed").len() >= 2
    })
    .await;
    assert!(a.pairing(&b).is_none() && a.peers().is_empty() && b.peers().is_empty());

    // With a new ticket and a person who agrees it works.
    pair(&a, &b).await;
    assert!(events[0].named("pairing_waiting").len() >= 2);

    // For computers nobody sits at, a ticket can be enough.
    let ticket = a.invite_as(Role::Peer, false).expect("a ticket");
    c.join(&ticket).expect("asked");
    until("c is trusted", || {
        a.peer(&c).is_some() && c.peer(&a).is_some()
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_revocation_reaches_the_persons_other_computer() {
    let a = TestNode::started(1).await;
    let b = TestNode::started(2).await;
    let c = TestNode::started(3).await;
    pair_as(Role::OwnNode, &a, &b).await;
    pair(&a, &c).await;
    pair(&b, &c).await;
    let events = [a.subscribe(), b.subscribe()];

    let revoke = Call::Revoke(Revoke {
        node: c.id.to_string(),
    });
    assert_eq!(a.call::<Nothing>(&revoke), Ok(Nothing {}));
    until("the other computer has done the same", || {
        b.peer(&c).is_some_and(|peer| peer.revoked_at.is_some())
    })
    .await;
    assert_eq!(b.peer(&c).and_then(|peer| peer.revoked_by), Some(a.id));
    assert_eq!(a.peer(&c).and_then(|peer| peer.revoked_by), None);
    until("both people were told", || {
        !events[0].named("revocation_delivered").is_empty()
            && !events[1].named("revoked_by_own_node").is_empty()
    })
    .await;
    let delivered = &events[0].named("revocation_delivered")[0];
    assert_eq!(delivered["applied"], true);
    let told = &events[1].named("revoked_by_own_node")[0];
    assert_eq!(told["node"], c.id.to_string());
    assert_eq!(told["by"], a.id.to_string());
    assert_eq!(told["own_node"], false);
    until("the connection is closed", || !b.is_connected(&c)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_large_site_arrives_and_nobody_is_kept_waiting() {
    const LARGE: usize = 19 * 1024 * 1024;
    let a = TestNode::started(1).await;
    let b = TestNode::with_gateway(2).await;
    pair(&a, &b).await;
    a.allow(&b, &[Ability::BlobFetch], None);

    let source = Scratch::new();
    let mut files = vec![("large.bin", pattern(7, LARGE))];
    for name in ["a.bin", "b.bin", "c.bin", "d.bin"] {
        files.push((name, pattern(u64::from(name.as_bytes()[0]), 256 * 1024 + 1)));
    }
    write_files(source.path(), &files);
    let site = a.create_site("large");

    // Whatever is going on, a question is answered soon.
    let quick = |node: &TestNode| {
        let start = Instant::now();
        node.status();
        assert!(start.elapsed() < Duration::from_secs(1));
    };
    let publish = a.begin_publish("large", source.path());
    assert_eq!(publish.kind, Work::Publish);
    quick(&a);
    assert_eq!(a.done(&publish).await, 1);
    let total = files
        .iter()
        .map(|(_, bytes)| bytes.len() as u64)
        .sum::<u64>();
    let publish = a.operation(publish.id);
    assert_eq!((publish.files, publish.bytes), (5, total));
    assert_eq!(publish.total_bytes, Some(total));

    let fetch = b.begin_fetch(site, Some(&a));
    quick(&a);
    quick(&b);
    // Messages go on meanwhile.
    a.send(&b, "meanwhile").expect("accepted");
    assert_eq!(b.done(&fetch).await, 1);
    until("the message arrived", || b.mailbox() == ["meanwhile"]).await;
    assert!(b.operation(fetch.id).bytes >= total);
    read_all(&b, site, &files).await;
    for node in [&a, &b] {
        // No stream was given up because of the amount.
        assert_eq!(node.status().slow_streams, 0);
    }

    // The copy of an open site can be fetched again, so nobody is asked.
    let unpin = Call::SiteUnpin(SiteUnpin {
        site: site.to_string(),
        confirm: false,
    });
    b.call::<Nothing>(&unpin).expect("given up");
    assert!(b.site(site).expect("known").pins.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_site_travels_on_a_disk() {
    let a = TestNode::started(1).await;
    let b = TestNode::with_gateway(2).await;
    let c = TestNode::started(3).await;
    pair(&b, &c).await;
    let source = Scratch::new();
    let files = small_site("carried");
    write_files(source.path(), &files);
    let site = a.create_site("carried");
    a.publish("carried", source.path()).await;

    let disk = Scratch::new();
    let directory = disk.path().join("package");
    let directory = directory.to_str().expect("UTF-8").to_owned();
    let export = Call::SiteExport(SiteExport {
        site: "carried".to_owned(),
        directory: directory.clone(),
    });
    let export = a.call(&export).expect("begun");
    assert_eq!(a.done(&export).await, 1);

    let import = b.call(&Call::SiteImport(SiteImport {
        directory,
        replace_readable: false,
    }));
    let import = import.expect("begun");
    assert_eq!(b.done(&import).await, 1);
    assert_eq!(b.operation(import.id).site, Some(site));
    read_all(&b, site, &files).await;
    // The node went on as after a restart, and is found again.
    until("b and c are connected", || {
        b.is_connected(&c) && c.is_connected(&b)
    })
    .await;
    c.send(&b, "still there").expect("accepted");
    until("the message arrived", || b.mailbox() == ["still there"]).await;
}
