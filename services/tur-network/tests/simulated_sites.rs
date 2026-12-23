// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Sites on a simulated network: publishing, fetching, copies on other nodes,
//! and what happens when somebody lies. Nothing here uses a real network, a
//! clock or randomness.
//!
//! Node A publishes, B, C and D host for it, and E reads. A lets its hosts
//! fetch from it and they let A store with them; E has never met A.

mod support;

use std::collections::BTreeSet;

use support::{Network, Tamper};
use tur_network::blobstore::{BlobStore, PinReason, Walk};
use tur_network::codes::NetworkCode;
use tur_network::content::{Assembler, CHUNK_SIZE, FileManifest, TreeManifest};
use tur_network::envelope::Envelope;
use tur_network::exchange::{
    BlobReply, BlobRequest, HostReply, HostRequest, SiteReply, SiteRequest,
};
use tur_network::hosting::AUDIT_BLOBS;
use tur_network::record::Ability;
use tur_network::site::{SiteRecord, SiteWithdrawal, publish, verify_chain};
use tur_network::trust::Role;
use tur_network::wire::{OpenReply, Protocol, decode_body, encode_body};
use tur_network::{Action, Command, ContentId, Event, NodeId, Notice, SiteId, SiteSecret};

/// Longer than the longest wait between two attempts to connect, in seconds.
const LONG_ENOUGH: u64 = 400;

/// More than enough for the site of these tests.
const ROOMY: u64 = 100 * 1024 * 1024;

type Files = Vec<(String, Vec<u8>)>;

fn secret() -> SiteSecret {
    SiteSecret::from_seed([77; 32])
}

fn site() -> SiteId {
    secret().site_id()
}

/// An empty file, one of exactly two chunks, and one of about five megabytes
/// that begins with this text. In the order of their paths.
fn files(text: &str) -> Files {
    let mut large: Vec<u8> = (0..5_000_000)
        .map(|index| ((index / CHUNK_SIZE) ^ (index % 253)) as u8)
        .collect();
    large[..text.len()].copy_from_slice(text.as_bytes());
    let two: Vec<u8> = (0..2 * CHUNK_SIZE)
        .map(|index| (index / 1024) as u8)
        .collect();
    vec![
        ("empty.txt".to_owned(), Vec::new()),
        ("large.bin".to_owned(), large),
        ("two/chunks.bin".to_owned(), two),
    ]
}

/// Publishes the next version of the site on a node.
fn publish_on(network: &mut Network, node: NodeId, text: &str) -> SiteRecord {
    publish_files(network, node, files(text))
}

fn publish_files(network: &mut Network, node: NodeId, files: Files) -> SiteRecord {
    let previous = network
        .node(node)
        .state()
        .sites
        .newest(&site())
        .map(|(_, envelope)| envelope.clone());
    let mut store = network.store(node);
    let now = network.now();
    let result = publish(
        &mut store,
        &secret(),
        previous.as_ref(),
        files,
        "A site",
        now,
    );
    let (envelope, record) = result.expect("published");
    network.command(node, Command::PublishedSite { envelope });
    record
}

/// The files of a version as a node has them, every byte verified.
fn read(network: &Network, node: NodeId, root: &ContentId) -> Files {
    let store = network.store(node);
    let blob = |id: &ContentId| store.get(id).expect("read").expect("there");
    let tree = TreeManifest::from_bytes(&blob(root)).expect("a tree");
    let mut files: Files = Vec::new();
    for entry in tree.entries {
        let manifest = FileManifest::from_bytes(&blob(&entry.file)).expect("a manifest");
        let chunks = manifest.chunks.clone();
        let mut assembler = Assembler::new(manifest).expect("an assembler");
        for (position, chunk) in chunks.iter().enumerate() {
            assembler
                .accept(position, blob(chunk))
                .expect("the right chunk");
        }
        files.push((entry.path, assembler.finish().expect("complete")));
    }
    files
}

fn blobs(network: &Network, node: NodeId) -> Vec<ContentId> {
    network.store(node).ids().expect("listed")
}

fn assert_blobs_verify(network: &Network, node: NodeId) {
    let store = network.store(node);
    for id in store.ids().expect("listed") {
        assert!(store.get(&id).expect("read").is_some(), "{id}");
    }
}

fn fetch(network: &mut Network, node: NodeId) {
    let command = Command::FetchSite {
        site: site(),
        from: None,
    };
    network.command(node, command);
}

fn fetched(record: &SiteRecord) -> Notice {
    Notice::SiteFetched {
        site: record.site,
        seq: record.seq,
        root: record.root,
    }
}

/// What a node last said about the copies: how many were asked for, and how
/// many hosts answered an audit.
fn copies(network: &Network, node: NodeId) -> Option<(u8, u8)> {
    network
        .notices(node)
        .iter()
        .rev()
        .find_map(|notice| match notice {
            Notice::HostingChanged {
                asked, answered, ..
            } => Some((*asked, *answered)),
            _ => None,
        })
}

fn is_hosted(network: &Network, host: NodeId, publisher: NodeId, root: &ContentId) -> bool {
    let reason = PinReason::Hosted {
        site: site(),
        for_peer: publisher,
    };
    let state = network.node(host).state();
    state.pins.get(&reason).is_some_and(|pin| pin.root == *root)
}

fn set_hosting(network: &mut Network, node: NodeId, enabled: bool, bytes: u64) {
    let command = Command::SetHosting {
        enabled,
        quota_bytes: bytes,
        per_peer_bytes: bytes,
    };
    network.command(node, command);
}

fn replicate(network: &mut Network, node: NodeId, copies: u8) {
    let command = Command::SetReplication {
        site: site(),
        copies,
    };
    network.command(node, command);
}

/// Adds a node that A may store with and that may fetch from A.
fn add_host(network: &mut Network, a: NodeId, number: u8) -> NodeId {
    let host = network.add(number, true);
    network.pair(a, Role::Peer, host, Role::Peer);
    network.allow(a, host, &[Ability::BlobFetch]);
    network.allow(host, a, &[Ability::BlobStore]);
    set_hosting(network, host, true, ROOMY);
    host
}

/// Adds a node that knows these nodes and may fetch from them.
fn add_reader(network: &mut Network, number: u8, sources: &[NodeId]) -> NodeId {
    let reader = network.add(number, true);
    for source in sources {
        network.pair(*source, Role::Peer, reader, Role::Peer);
        network.allow(*source, reader, &[Ability::BlobFetch]);
    }
    reader
}

/// A publishes, and B, C and D each have a copy and have answered an audit.
struct Hosted {
    network: Network,
    a: NodeId,
    hosts: [NodeId; 3],
    record: SiteRecord,
}

fn hosted() -> Hosted {
    let mut network = Network::new();
    let a = network.add(1, true);
    let hosts = [2, 3, 4].map(|number| add_host(&mut network, a, number));
    let record = publish_on(&mut network, a, "version 1");
    replicate(&mut network, a, 3);
    assert_eq!(copies(&network, a), Some((3, 0)));
    // The copies are there after the first second, and nobody has checked
    // them yet.
    network.advance(1);
    for host in hosts {
        assert!(is_hosted(&network, host, a, &record.root));
    }
    assert_eq!(copies(&network, a), Some((3, 0)));
    network.advance(1);
    assert_eq!(copies(&network, a), Some((3, 3)));
    Hosted {
        network,
        a,
        hosts,
        record,
    }
}

/// Opens a stream to a node in the name of another one.
fn open(network: &mut Network, node: NodeId, remote: NodeId, stream: u64, protocol: Protocol) {
    let event = Event::StreamOpened {
        stream,
        remote,
        protocol: protocol.as_str().to_owned(),
        by_remote: true,
        token: None,
    };
    let accepted = encode_body(&OpenReply::accepted()).expect("encoded");
    let actions = network.inject(node, event);
    assert!(actions.contains(&Action::SendFrame {
        stream,
        body: accepted,
    }));
}

/// Sends a frame on such a stream and returns the frames that come back.
fn say<T: serde::Serialize>(
    network: &mut Network,
    node: NodeId,
    stream: u64,
    value: &T,
) -> Vec<Vec<u8>> {
    let body = encode_body(value).expect("encoded");
    network
        .inject(node, Event::Frame { stream, body })
        .into_iter()
        .filter_map(|action| match action {
            Action::SendFrame { stream: on, body } if on == stream => Some(body),
            _ => None,
        })
        .collect()
}

fn refused(network: &Network, node: NodeId, peer: NodeId, code: NetworkCode) -> bool {
    network
        .notices(node)
        .contains(&Notice::Refused { peer, code })
}

#[test]
fn a_site_is_published_and_fetched_by_its_identifier() {
    let mut network = Network::new();
    let a = network.add(1, true);
    let b = add_reader(&mut network, 2, &[a]);
    let record = publish_on(&mut network, a, "hello");
    fetch(&mut network, b);
    assert!(network.notices(b).contains(&fetched(&record)));
    assert_eq!(read(&network, b, &record.root), files("hello"));
    assert_blobs_verify(&network, b);
    // The reader has the site and nothing else, and it stays.
    network.advance(2);
    let store = network.store(b);
    let walk = Walk::of(&store, &record.root).expect("walked");
    assert_eq!(blobs(&network, b).len(), walk.ids.len());
    network.restart(b);
    network.advance(LONG_ENOUGH);
    assert_eq!(read(&network, b, &record.root), files("hello"));

    // A site nobody has is given up after a while.
    let unknown = SiteSecret::from_seed([78; 32]).site_id();
    let command = Command::FetchSite {
        site: unknown,
        from: Some(a),
    };
    network.command(b, command);
    network.leap(11);
    assert!(network.notices(b).contains(&Notice::SiteFetchFailed {
        site: unknown,
        code: NetworkCode::BlobUnavailable,
    }));
}

#[test]
fn a_site_outlives_the_computer_of_its_publisher() {
    let Hosted {
        mut network,
        a,
        hosts,
        record,
    } = hosted();
    let [b, c, d] = hosts;
    for host in hosts {
        network.cut(a, host);
    }
    let e = add_reader(&mut network, 5, &[b, c]);
    network.cut(a, e);
    fetch(&mut network, e);
    assert!(network.notices(e).contains(&fetched(&record)));
    assert_eq!(read(&network, e, &record.root), files("version 1"));
    assert_blobs_verify(&network, e);
    assert_eq!(network.trust(e, a), None);
    assert!(!network.is_connected(e, a) && !network.is_connected(e, d));
    // All that E needed to know to verify the site is its identifier.
    let history = network.node(e).state().sites.history(&site());
    let records = verify_chain(&history, network.now()).expect("verified");
    assert_eq!(records, vec![record.clone()]);

    // A copy that nobody could check for a day does not count any more.
    network.leap(23 * 60);
    assert_eq!(copies(&network, a), Some((3, 3)));
    network.leap(2 * 60);
    assert_eq!(copies(&network, a), Some((3, 0)));
    // They are back and prove it again.
    for host in hosts {
        network.restore(a, host);
    }
    network.advance(LONG_ENOUGH);
    assert_eq!(copies(&network, a), Some((3, 3)));
    let report = network.node(a).replication(&site(), network.now());
    let report = report.expect("there is a goal");
    assert_eq!((report.asked, report.answered), (3, 3));
    assert!(report.own_copy);
}

#[test]
fn a_new_version_takes_the_place_of_the_old_one() {
    let Hosted {
        mut network,
        a,
        hosts,
        record: first,
    } = hosted();
    let [b, c, _] = hosts;
    let e = add_reader(&mut network, 5, &[b]);
    let f = add_reader(&mut network, 6, &[c]);
    fetch(&mut network, e);
    fetch(&mut network, f);
    // F is not there when the new version comes out.
    network.cut(c, f);
    let old = blobs(&network, b);
    let second = publish_on(&mut network, a, "version 2");
    assert_eq!((second.seq, first.seq), (2, 1));
    network.advance(3);
    let updated = Notice::SiteUpdated {
        site: site(),
        seq: 2,
        root: second.root,
    };
    assert!(network.notices(e).contains(&updated));
    assert!(!network.notices(f).contains(&updated));
    network.restore(c, f);
    network.advance(LONG_ENOUGH);
    assert!(network.notices(f).contains(&updated));

    for node in [b, c, e, f] {
        assert_eq!(read(&network, node, &second.root), files("version 2"));
        let store = network.store(node);
        // What only the old version needed is gone, and nothing else.
        assert!(!store.has(&first.root));
        let walk = Walk::of(&store, &second.root).expect("walked");
        assert_eq!(blobs(&network, node).len(), walk.ids.len());
        let history = network.node(node).state().sites.history(&site());
        let records = verify_chain(&history, network.now()).expect("verified");
        assert_eq!(records, vec![first.clone(), second.clone()]);
        assert_eq!(records[1].previous, Some(history[0].id()));
    }
    // The two versions have most of their content in common.
    let kept = old.iter().filter(|id| network.store(b).has(id)).count();
    assert!(kept > 15, "{kept}");
    // The old checks do not count for the new version, and new ones were made.
    assert!(is_hosted(&network, b, a, &second.root));
    assert_eq!(copies(&network, a), Some((3, 3)));
}

#[test]
fn a_host_that_lies_is_found_out_and_replaced() {
    let Hosted {
        mut network,
        a,
        hosts,
        record,
    } = hosted();
    let [b, _, d] = hosts;
    let e = add_reader(&mut network, 5, &[b, d]);
    network.tamper(d, Some(Tamper::WrongAnswers));
    fetch(&mut network, e);
    assert!(network.notices(e).contains(&fetched(&record)));
    assert_eq!(read(&network, e, &record.root), files("version 1"));
    assert_blobs_verify(&network, e);
    assert!(network.node(e).wrong_blobs(&d) > 0);
    assert_eq!(network.node(e).wrong_blobs(&b), 0);
    assert!(refused(&network, e, d, NetworkCode::BlobWrong));

    // The first check after an hour fails, and the copy does not count from
    // then on. After the third one the host is given up.
    let root_at_d = |network: &Network| {
        let status = network.node(a).state().replication.get(&site());
        status.and_then(|status| status.host(&d)?.root)
    };
    network.leap(61);
    assert_eq!(copies(&network, a), Some((3, 2)));
    assert!(refused(&network, a, d, NetworkCode::AuditFailed));
    assert_eq!(root_at_d(&network), Some(record.root));
    network.leap(120);
    assert_eq!(root_at_d(&network), None);
    assert_eq!(copies(&network, a), Some((3, 2)));

    // As soon as there is another host, it is asked.
    let f = add_host(&mut network, a, 6);
    network.advance(3);
    assert!(is_hosted(&network, f, a, &record.root));
    assert_eq!(copies(&network, a), Some((3, 3)));
}

#[test]
fn a_host_repairs_what_its_disk_has_lost() {
    let Hosted {
        mut network,
        a,
        hosts,
        record,
    } = hosted();
    let b = hosts[0];
    let store = network.store(b);
    for id in blobs(&network, b) {
        store.lock().damage(&id);
    }
    network.leap(61);
    assert!(refused(&network, a, b, NetworkCode::AuditFailed));
    network.leap(15);
    assert_eq!(copies(&network, a), Some((3, 3)));
    assert!(store.get(&record.root).expect("read").is_some());
}

/// The blobs a node has asked its hosts to prove since the log had this length.
fn challenges(network: &Network, publisher: NodeId, start: usize) -> Vec<ContentId> {
    network
        .actions_since(start, publisher)
        .into_iter()
        .filter_map(|action| match action {
            Action::SendFrame { body, .. } => decode_body::<HostRequest>(&body).ok(),
            _ => None,
        })
        .filter_map(|request| match request {
            HostRequest::Challenge { id, .. } => Some(id),
            HostRequest::Offer { .. } => None,
        })
        .collect()
}

#[test]
fn the_first_audit_asks_for_the_manifest_and_every_answer_is_needed() {
    let mut network = Network::new();
    let a = network.add(1, true);
    let b = add_host(&mut network, a, 2);
    let record = publish_on(&mut network, a, "x");
    replicate(&mut network, a, 1);
    network.advance(1);
    assert!(is_hosted(&network, b, a, &record.root));
    // B loses the manifest, and nothing else, before anybody has asked.
    let start = network.log().len();
    network.store(b).lock().damage(&record.root);
    network.advance(1);
    let asked = challenges(&network, a, start);
    assert_eq!(asked.len(), AUDIT_BLOBS);
    assert!(asked.contains(&record.root));
    let different: BTreeSet<ContentId> = asked.into_iter().collect();
    assert_eq!(different.len(), AUDIT_BLOBS);
    assert!(refused(&network, a, b, NetworkCode::AuditFailed));
    assert_eq!(copies(&network, a), Some((1, 0)));

    // It says so, so it may repair its copy, and is audited again.
    network.leap(12);
    assert_eq!(copies(&network, a), Some((1, 1)));

    // Half of the chunks are lost. One right answer is not enough.
    let store = network.store(b);
    let mut chunks = blobs(&network, b);
    chunks.retain(|id| store.size_of(id) > Some(100_000));
    for id in chunks.iter().take(chunks.len() / 2) {
        store.lock().damage(id);
    }
    let start = network.log().len();
    network.leap(61);
    let failed = Action::Notify(Notice::Refused {
        peer: b,
        code: NetworkCode::AuditFailed,
    });
    assert!(network.actions_since(start, a).contains(&failed));
}

#[test]
fn two_copies_in_one_place_count_as_one() {
    let mut network = Network::new();
    let a = network.add(1, true);
    let hosts = [2, 3].map(|number| add_host(&mut network, a, number));
    for peer in hosts {
        let command = Command::SetPeer {
            peer,
            abilities: vec![Ability::Connect, Ability::BlobFetch],
            domain: Some("home".to_owned()),
        };
        network.command(a, command);
    }
    let record = publish_on(&mut network, a, "x");
    replicate(&mut network, a, 2);
    network.advance(5);
    for host in hosts {
        assert!(is_hosted(&network, host, a, &record.root));
    }
    assert_eq!(copies(&network, a), Some((2, 1)));
    // A copy in another place makes two.
    add_host(&mut network, a, 4);
    network.advance(5);
    assert_eq!(copies(&network, a), Some((2, 2)));
}

#[test]
fn a_host_never_stores_more_than_it_allows() {
    let mut network = Network::new();
    let a = network.add(1, true);
    let b = add_host(&mut network, a, 2);
    set_hosting(&mut network, b, true, 1_000_000);
    publish_on(&mut network, a, "x");
    replicate(&mut network, a, 1);
    network.advance(3);
    assert!(refused(&network, b, a, NetworkCode::QuotaExceeded));
    assert!(refused(&network, a, b, NetworkCode::HostRefused));
    assert_eq!(blobs(&network, b), Vec::new());
    assert_eq!(network.node(b).state().pins.iter().count(), 0);

    // The offer sounds small, and the site turns out to be large.
    let c = add_host(&mut network, a, 3);
    network.tamper(a, Some(Tamper::SmallOffers));
    network.advance(1);
    assert!(refused(&network, c, a, NetworkCode::QuotaExceeded));
    network.advance(1);
    assert_eq!(blobs(&network, c), Vec::new());
    assert_eq!(network.node(c).state().pins.iter().count(), 0);
    assert_eq!(copies(&network, a), Some((1, 0)));
}

#[test]
fn an_update_is_taken_if_what_is_new_fits_next_to_the_old_version() {
    let mut network = Network::new();
    let a = network.add(1, true);
    let b = add_host(&mut network, a, 2);
    publish_on(&mut network, a, "version 1");
    replicate(&mut network, a, 1);
    network.advance(5);
    assert_eq!(copies(&network, a), Some((1, 1)));
    // The site takes 60 % of what B allows.
    let store = network.store(b);
    let quota = store.total_bytes().expect("counted") * 10 / 6;
    set_hosting(&mut network, b, true, quota);

    // One chunk is new.
    let second = publish_on(&mut network, a, "version 2");
    network.advance(5);
    assert!(is_hosted(&network, b, a, &second.root));
    assert_eq!(copies(&network, a), Some((1, 1)));
    assert!(store.most_bytes() <= quota);

    // Most chunks are new. B keeps what it has, all of it.
    let mut changed = files("version 3");
    for byte in &mut changed[1].1[3 * CHUNK_SIZE..] {
        *byte ^= 0x55;
    }
    let third = publish_files(&mut network, a, changed.clone());
    network.advance(5);
    assert!(refused(&network, b, a, NetworkCode::UpdateNeedsRoom));
    assert!(is_hosted(&network, b, a, &second.root));
    assert_eq!(read(&network, b, &second.root), files("version 2"));
    assert_eq!(copies(&network, a), Some((1, 0)));
    assert!(store.most_bytes() <= quota);

    // With more room it takes the new version.
    set_hosting(&mut network, b, true, ROOMY);
    network.leap(62);
    assert!(is_hosted(&network, b, a, &third.root));
    assert_eq!(read(&network, b, &third.root), changed);
    assert_eq!(copies(&network, a), Some((1, 1)));
}

#[test]
fn nothing_is_hosted_without_permission() {
    let mut network = Network::new();
    let a = network.add(1, true);
    let b = add_host(&mut network, a, 2);
    set_hosting(&mut network, b, false, ROOMY);
    let c = add_host(&mut network, a, 3);
    network.allow(c, a, &[]);
    publish_on(&mut network, a, "x");
    replicate(&mut network, a, 2);
    network.leap(5);
    assert!(refused(&network, b, a, NetworkCode::HostingOff));
    assert!(refused(&network, c, a, NetworkCode::AbilityMissing));
    for host in [b, c] {
        assert_eq!(blobs(&network, host), Vec::new());
    }
    assert_eq!(copies(&network, a), Some((2, 0)));

    // Both agree now, and later one of them thinks better of it.
    set_hosting(&mut network, b, true, ROOMY);
    network.allow(c, a, &[Ability::BlobStore]);
    network.leap(62);
    assert_eq!(copies(&network, a), Some((2, 2)));
    set_hosting(&mut network, b, false, ROOMY);
    network.command(c, Command::RevokePeer { peer: a });
    network.leap(1);
    for host in [b, c] {
        assert_eq!(blobs(&network, host), Vec::new());
        assert_eq!(network.node(host).state().pins.iter().count(), 0);
    }
}

#[test]
fn a_publisher_that_contradicts_itself_is_reported() {
    let Hosted {
        mut network,
        a,
        hosts,
        record,
    } = hosted();
    let b = hosts[0];
    // The same key signs another version 1.
    let mut elsewhere = tur_network::blobstore::MemoryStore::new();
    let other = publish(
        &mut elsewhere,
        &secret(),
        None,
        files("another"),
        "A site",
        network.now(),
    );
    let (envelope, other) = other.expect("published");
    assert_eq!(other.seq, record.seq);
    open(&mut network, b, a, 9001, Protocol::Site);
    let announce = SiteRequest::Announce { record: envelope };
    assert_eq!(say(&mut network, b, 9001, &announce), Vec::<Vec<u8>>::new());
    let notice = Notice::Equivocation {
        site: site(),
        seq: 1,
    };
    assert!(network.notices(b).contains(&notice));
    network.advance(3);
    let sites = &network.node(b).state().sites;
    let newest = sites.newest(&site()).map(|(record, _)| record.root);
    assert_eq!(newest, Some(record.root));
    assert!(is_hosted(&network, b, a, &record.root));
}

#[test]
fn a_withdrawn_site_is_served_by_nobody_and_stays_with_its_readers() {
    let Hosted {
        mut network,
        a,
        hosts,
        record,
    } = hosted();
    let [b, c, d] = hosts;
    let e = add_reader(&mut network, 5, &[b]);
    fetch(&mut network, e);
    let old: Envelope = network.node(a).state().sites.history(&site())[0].clone();
    // D is away, and hears of it when it is back.
    network.cut(a, d);
    let envelope = SiteWithdrawal::sign(&secret(), 1, network.now()).expect("signed");
    network.command(a, Command::WithdrawSite { envelope });
    network.advance(2);
    let withdrawn = |kept: bool| Notice::SiteWithdrawn {
        site: site(),
        seq_after: 1,
        kept,
    };
    for node in [a, b, c] {
        assert!(network.notices(node).contains(&withdrawn(false)));
        assert_eq!(network.node(node).state().pins.iter().count(), 0);
        assert_eq!(blobs(&network, node), Vec::new());
    }
    // E's person fetched it for themselves, and it is theirs.
    assert!(network.notices(e).contains(&withdrawn(true)));
    assert_eq!(read(&network, e, &record.root), files("version 1"));
    assert!(is_hosted(&network, d, a, &record.root));
    network.restore(a, d);
    network.advance(LONG_ENOUGH);
    assert!(network.notices(d).contains(&withdrawn(false)));
    assert_eq!(blobs(&network, d), Vec::new());

    // Nobody gets it from B any more, and nobody can bring it back.
    network.restart(b);
    network.advance(LONG_ENOUGH);
    open(&mut network, b, a, 9001, Protocol::Host);
    let offer = HostRequest::Offer {
        record: old,
        bytes: 1000,
    };
    let answers = say(&mut network, b, 9001, &offer);
    let answer: HostReply = decode_body(&answers[0]).expect("an answer");
    assert!(matches!(answer, HostReply::Refuse { .. }));
    assert!(refused(&network, b, a, NetworkCode::SiteWithdrawn));
    open(&mut network, b, e, 9002, Protocol::Site);
    let latest = SiteRequest::Latest { site: site() };
    let answers = say(&mut network, b, 9002, &latest);
    assert_eq!(
        decode_body::<SiteReply>(&answers[0]),
        Ok(SiteReply::Unknown {})
    );
}

#[test]
fn a_reader_keeps_a_withdrawn_copy_and_gives_it_to_nobody() {
    let mut network = Network::new();
    let a = network.add(1, true);
    let e = add_reader(&mut network, 5, &[a]);
    let f = add_reader(&mut network, 6, &[e]);
    let record = publish_on(&mut network, a, "version 1");
    fetch(&mut network, e);
    let id = record.root;
    open(&mut network, e, f, 9001, Protocol::Blob);
    let answers = say(&mut network, e, 9001, &BlobRequest::Want { id });
    assert_eq!(answers.len(), 2);

    let envelope = SiteWithdrawal::sign(&secret(), 1, network.now()).expect("signed");
    network.command(a, Command::WithdrawSite { envelope });
    network.advance(2);
    let missing = |answers: &[Vec<u8>]| {
        answers.len() == 1
            && decode_body::<BlobReply>(&answers[0]) == Ok(BlobReply::Missing { id })
    };
    let answers = say(&mut network, e, 9001, &BlobRequest::Want { id });
    assert!(missing(&answers));
    fetch(&mut network, f);
    network.leap(11);
    assert!(!network.notices(f).contains(&fetched(&record)));

    // The same after a restart, and a later version does not take its place.
    network.restart(e);
    network.advance(LONG_ENOUGH);
    let second = publish_on(&mut network, a, "version 2");
    assert_eq!(second.seq, 2);
    network.leap(62);
    open(&mut network, e, f, 9002, Protocol::Blob);
    let answers = say(&mut network, e, 9002, &BlobRequest::Want { id });
    assert!(missing(&answers));
    assert_eq!(read(&network, e, &record.root), files("version 1"));

    // The person can ask for the later version, or give the copy up.
    fetch(&mut network, e);
    network.advance(2);
    assert_eq!(read(&network, e, &second.root), files("version 2"));
    network.command(e, Command::UnpinSite { site: site() });
    let unpinned = Notice::SiteUnpinned { site: site() };
    assert_eq!(network.notices(e).last(), Some(&unpinned));
    network.advance(1);
    assert_eq!(blobs(&network, e), Vec::new());
    network.command(e, Command::UnpinSite { site: site() });
    let nothing = Notice::CommandRefused {
        code: NetworkCode::SiteUnknown,
    };
    assert_eq!(network.notices(e).last(), Some(&nothing));
}

#[test]
fn a_node_gives_out_only_what_its_pins_reach() {
    let mut network = Network::new();
    let a = network.add(1, true);
    let b = add_reader(&mut network, 2, &[a]);
    let c = network.add(3, true);
    network.pair(a, Role::Peer, c, Role::Peer);
    let stranger = network.add(4, true);
    let record = publish_on(&mut network, a, "x");
    let private = network
        .store(a)
        .put(b"not part of any site")
        .expect("stored");

    open(&mut network, a, b, 9001, Protocol::Blob);
    let answers = say(&mut network, a, 9001, &BlobRequest::Want { id: private });
    let missing = BlobReply::Missing { id: private };
    assert_eq!(answers.len(), 1);
    assert_eq!(decode_body::<BlobReply>(&answers[0]), Ok(missing));
    let id = record.root;
    let answers = say(&mut network, a, 9001, &BlobRequest::Want { id });
    assert_eq!(answers.len(), 2);
    let len = answers[1].len() as u64;
    let have = BlobReply::Have { id, len };
    assert_eq!(decode_body::<BlobReply>(&answers[0]), Ok(have));
    assert_eq!(ContentId::of(&answers[1]), id);

    // C is trusted and may not fetch. It does not even learn what is here.
    let blob = |stream: u64, remote: NodeId| Event::StreamOpened {
        stream,
        remote,
        protocol: Protocol::Blob.as_str().to_owned(),
        by_remote: true,
        token: None,
    };
    network.inject(a, blob(9002, c));
    assert!(refused(&network, a, c, NetworkCode::AbilityMissing));
    open(&mut network, a, c, 9003, Protocol::Site);
    let latest = SiteRequest::Latest { site: site() };
    let answers = say(&mut network, a, 9003, &latest);
    assert_eq!(
        decode_body::<SiteReply>(&answers[0]),
        Ok(SiteReply::Unknown {})
    );
    let providers = SiteRequest::Providers { site: site() };
    let answers = say(&mut network, a, 9003, &providers);
    assert_eq!(
        decode_body::<SiteReply>(&answers[0]),
        Ok(SiteReply::Providers { nodes: Vec::new() })
    );

    // A stranger gets nothing at all.
    network.inject(a, blob(9004, stranger));
    assert!(refused(&network, a, stranger, NetworkCode::PeerUnknown));
    let answers = say(&mut network, a, 9004, &BlobRequest::Want { id });
    assert_eq!(answers, Vec::<Vec<u8>>::new());
}

#[test]
fn only_a_node_of_the_same_person_is_told_of_the_hosts() {
    let Hosted {
        mut network,
        a,
        hosts,
        ..
    } = hosted();
    let own = network.add(7, true);
    network.pair(a, Role::OwnNode, own, Role::OwnNode);
    network.allow(a, own, &[Ability::BlobFetch]);
    let providers = SiteRequest::Providers { site: site() };
    let mut everybody: Vec<NodeId> = hosts.to_vec();
    everybody.push(a);
    everybody.sort_unstable();
    for (number, asker, expected) in [(9001, own, everybody), (9002, hosts[0], vec![a])] {
        open(&mut network, a, asker, number, Protocol::Site);
        let answers = say(&mut network, a, number, &providers);
        let answer: SiteReply = decode_body(&answers[0]).expect("an answer");
        let SiteReply::Providers { mut nodes } = answer else {
            panic!("not an answer about providers: {answer:?}");
        };
        nodes.sort_unstable();
        assert_eq!(nodes, expected);
    }
}
