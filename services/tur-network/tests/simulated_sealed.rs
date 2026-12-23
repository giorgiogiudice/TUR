// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Sealed sites on a simulated network: who can read them, who can only keep
//! them, and what each node gets to see. Nothing here uses a real network, a
//! clock or randomness.
//!
//! `docs/architecture/tur-network-private-data.md` names these scenarios.

mod support;

use std::collections::BTreeSet;

use ring::{digest, hmac};
use support::{Network, Tamper};
use tur_network::blobstore::{BlobStore, PinReason, Walk};
use tur_network::codes::NetworkCode;
use tur_network::encoding::{hex_decode, hex_encode};
use tur_network::envelope::Envelope;
use tur_network::exchange::{KeyReply, KeyRequest};
use tur_network::record::Ability;
use tur_network::seal::{HEAD_SIZE, ReadKey};
use tur_network::sealed::{Listing, SealedBuilder, SealedRoot, SealedVersion, sign_sealed_version};
use tur_network::sealkeys::PrintedKey;
use tur_network::settings::HostingSealed;
use tur_network::site::{SiteRecord, SiteWithdrawal};
use tur_network::trust::Role;
use tur_network::wire::{OpenReply, Protocol, decode_body, encode_body};
use tur_network::{
    Action, Command, ContentId, Event, NodeId, Notice, SealedCommand, SiteId, SiteSecret, StateFile,
};

/// Longer than the longest wait between two attempts to connect, in seconds.
const LONG_ENOUGH: u64 = 400;

/// More than enough for the site of these tests.
const ROOMY: u64 = 100 * 1024 * 1024;

const SEED: [u8; 32] = [77; 32];

type Files = [(&'static str, &'static [u8])];

/// The first version of the site.
const FIRST: &Files = &[
    ("letters/one.txt", b"the first private letter"),
    ("letters/two.txt", b"the second private letter"),
];

/// The second one: one of the files has changed.
const SECOND: &Files = &[
    ("letters/one.txt", b"the first private letter"),
    ("letters/two.txt", b"the second letter, written anew"),
];

/// One with more chunks than a node is asked for at once.
const MANY: &Files = &[
    ("0", b"zero"),
    ("1", b"one"),
    ("2", b"two"),
    ("3", b"three"),
    ("4", b"four"),
    ("5", b"five"),
    ("6", b"six"),
    ("7", b"seven"),
    ("8", b"eight"),
    ("9", b"nine"),
];

const TITLE: &str = "private letters";

/// The title and the files of a version.
type Content = (String, Vec<(String, Vec<u8>)>);

fn secret() -> SiteSecret {
    SiteSecret::of_sealed_site(SEED)
}

fn site() -> SiteId {
    secret().site_id()
}

fn sealed(network: &mut Network, node: NodeId, command: SealedCommand) {
    network.command(node, Command::Sealed(command));
}

/// A network with one node, which has made a sealed site.
fn publisher() -> (Network, NodeId) {
    let mut network = Network::new();
    let a = network.add(1, true);
    let random = network.seal_random();
    let create = SealedCommand::Create {
        site: site(),
        random,
    };
    sealed(&mut network, a, create);
    (network, a)
}

fn prepare(network: &mut Network, node: NodeId) {
    let random = network.seal_random();
    let prepare = SealedCommand::Prepare {
        site: site(),
        random,
    };
    sealed(network, node, prepare);
}

/// Seals and signs the next version as the program around a node has to do it.
fn sign(network: &mut Network, node: NodeId, files: &Files) -> (Envelope, SiteRecord) {
    prepare(network, node);
    let mut store = network.store(node);
    let state = network.node(node).state();
    let entry = state.sealed_sites.get(&site()).expect("a sealed site");
    let mut builder = SealedBuilder::new(&secret(), entry.generation());
    for (path, bytes) in files {
        builder.add_bytes(&mut store, path, bytes).expect("added");
    }
    let content = builder.finish(&mut store).expect("finished");
    prepare(network, node);
    let state = network.node(node).state();
    let previous = state.sites.newest(&site()).map(|(_, envelope)| envelope);
    let signed = sign_sealed_version(
        &mut store,
        &secret(),
        &state.sealed_sites,
        &state.sealed_keys,
        previous,
        &content,
        TITLE,
        network.now(),
    );
    signed.expect("signed")
}

fn publish(network: &mut Network, node: NodeId, files: &Files) -> SiteRecord {
    let (envelope, record) = sign(network, node, files);
    network.command(node, Command::PublishedSite { envelope });
    record
}

/// Publishes a version as a faulty publisher would: its record commits to the
/// right key, and its head was made with another one.
fn publish_broken(network: &mut Network, node: NodeId, files: &Files) -> SiteRecord {
    let (_, mut record) = sign(network, node, files);
    let mut store = network.store(node);
    let listing = Listing::read(&store, &record.root).expect("listed");
    let root = SealedRoot {
        head: store.put(&vec![7; HEAD_SIZE]).expect("stored"),
        lists: listing.lists,
    };
    let root = root.to_bytes().expect("written");
    record.root = store.put(&root).expect("stored");
    let envelope = Envelope::seal_site(&secret(), SiteRecord::KIND, &record).expect("signed");
    network.command(node, Command::PublishedSite { envelope });
    record
}

fn epoch(record: &SiteRecord) -> u64 {
    record.sealed.as_ref().expect("a sealed record").epoch
}

/// What a node can read of the site with what it has.
fn read(network: &Network, node: NodeId) -> Result<Content, NetworkCode> {
    let store = network.store(node);
    let opened = network.node(node).sealed_version(&site());
    let (_, version) = opened.map_err(|error| error.code)?;
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for file in version.files() {
        let mut bytes: Vec<u8> = Vec::new();
        version
            .read_file(&store, file, &mut bytes)
            .map_err(|error| error.code)?;
        files.push((file.path().to_owned(), bytes));
    }
    Ok((version.title().to_owned(), files))
}

fn whole(files: &Files) -> Result<Content, NetworkCode> {
    let files = files
        .iter()
        .map(|(path, bytes)| ((*path).to_owned(), bytes.to_vec()))
        .collect();
    Ok((TITLE.to_owned(), files))
}

fn configure(network: &mut Network, node: NodeId, keys: bool, hosting: HostingSealed) {
    let command = SealedCommand::Configure {
        sealed_keys: keys,
        hosting_sealed: hosting,
    };
    sealed(network, node, command);
}

/// Adds a node that may fetch from A and asks for keys.
fn add_reader(network: &mut Network, a: NodeId, number: u8, role: Role) -> NodeId {
    let reader = network.add(number, true);
    network.pair(a, role, reader, role);
    network.allow(a, reader, &[Ability::BlobFetch]);
    configure(network, reader, true, HostingSealed::OwnNodes);
    reader
}

fn share(network: &mut Network, a: NodeId, reader: NodeId) {
    let share = SealedCommand::Share {
        site: site(),
        with: reader,
    };
    sealed(network, a, share);
}

fn unshare(network: &mut Network, a: NodeId, reader: NodeId) {
    let unshare = SealedCommand::Unshare {
        site: site(),
        node: reader,
    };
    sealed(network, a, unshare);
}

fn fetch(network: &mut Network, node: NodeId) {
    let command = Command::FetchSite {
        site: site(),
        from: None,
    };
    network.command(node, command);
    network.advance(3);
}

/// Adds a node that A may store sealed sites with.
fn add_host(network: &mut Network, a: NodeId, number: u8) -> NodeId {
    let host = network.add(number, true);
    network.pair(a, Role::Peer, host, Role::Peer);
    network.allow(a, host, &[Ability::BlobFetch]);
    network.allow(host, a, &[Ability::BlobStore]);
    configure(network, host, false, HostingSealed::EveryoneAllowed);
    let command = Command::SetHosting {
        enabled: true,
        quota_bytes: ROOMY,
        per_peer_bytes: ROOMY,
    };
    network.command(host, command);
    host
}

fn replicate(network: &mut Network, node: NodeId, copies: u8) {
    let command = Command::SetReplication {
        site: site(),
        copies,
    };
    network.command(node, command);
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

fn is_hosted(network: &Network, host: NodeId, a: NodeId, root: &ContentId) -> bool {
    let reason = PinReason::Hosted {
        site: site(),
        for_peer: a,
    };
    let pin = network.node(host).state().pins.get(&reason);
    pin.is_some_and(|pin| pin.root == *root && pin.sealed)
}

fn blobs(network: &Network, node: NodeId) -> BTreeSet<ContentId> {
    let ids = network.store(node).ids().expect("listed");
    ids.into_iter().collect()
}

/// Everything that belongs to a version, as the publisher has it.
fn parts(network: &Network, node: NodeId, record: &SiteRecord) -> BTreeSet<ContentId> {
    let store = network.store(node);
    let walk = Walk::of_version(&store, record).expect("walked");
    assert_eq!(walk.first_missing(&store), None);
    walk.ids
}

fn refused(network: &Network, node: NodeId, peer: NodeId, code: NetworkCode) -> bool {
    network
        .notices(node)
        .contains(&Notice::Refused { peer, code })
}

fn has_key(network: &Network, node: NodeId, epoch: u64) -> bool {
    let keys = &network.node(node).state().sealed_keys;
    keys.get(&site(), epoch).is_some()
}

/// Opens a stream for keys to a node in the name of another one. Returns
/// whether it was accepted.
fn open(network: &mut Network, node: NodeId, remote: NodeId, stream: u64) -> bool {
    let event = Event::StreamOpened {
        stream,
        remote,
        protocol: Protocol::Key.as_str().to_owned(),
        by_remote: true,
        token: None,
    };
    let body = encode_body(&OpenReply::accepted()).expect("encoded");
    let actions = network.inject(node, event);
    actions.contains(&Action::SendFrame { stream, body })
}

/// Asks a node for a key on such a stream.
fn ask(network: &mut Network, node: NodeId, stream: u64, epoch: u64) -> KeyReply {
    let want = KeyRequest::Want {
        site: site(),
        epoch,
    };
    let body = encode_body(&want).expect("encoded");
    let actions = network.inject(node, Event::Frame { stream, body });
    let replies: Vec<KeyReply> = actions
        .into_iter()
        .filter_map(|action| match action {
            Action::SendFrame { stream: on, body } if on == stream => {
                Some(decode_body(&body).expect("an answer"))
            }
            _ => None,
        })
        .collect();
    let [reply] = replies.as_slice() else {
        panic!("not one answer but {replies:?}");
    };
    reply.clone()
}

fn no_key(epoch: u64) -> KeyReply {
    KeyReply::None {
        site: site(),
        epoch,
    }
}

/// How often the person of a node was told exactly this.
fn told(network: &Network, node: NodeId, expected: &Notice) -> usize {
    let notices = network.notices(node).iter();
    notices.filter(|notice| *notice == expected).count()
}

/// What a person is told of a version without a key.
fn missing(seq: u64, epoch: u64) -> Notice {
    Notice::SealedKeyMissing {
        site: site(),
        seq,
        epoch,
    }
}

fn unreadable(seq: u64) -> Notice {
    Notice::SealedUnreadable {
        site: site(),
        seq,
        code: NetworkCode::SealNotOpened,
    }
}

fn take(network: &mut Network, node: NodeId, key: PrintedKey) {
    sealed(network, node, SealedCommand::TakeKey { key });
}

/// Whether the last thing a node said is that it refuses a key as wrong.
fn is_key_refused(network: &Network, node: NodeId) -> bool {
    let refusal = Notice::CommandRefused {
        code: NetworkCode::SealKeyWrong,
    };
    network.notices(node).last() == Some(&refusal)
}

fn contains(bytes: &[u8], part: &[u8]) -> bool {
    bytes.windows(part.len()).any(|window| window == part)
}

// ----- Hosts --------------------------------------------------------------

#[test]
fn a_host_stores_and_audits_a_sealed_site_without_a_key() {
    let (mut network, a) = publisher();
    let hosts = [2, 3, 4].map(|number| add_host(&mut network, a, number));
    let first = publish(&mut network, a, FIRST);
    replicate(&mut network, a, 3);
    network.advance(5);
    assert_eq!(copies(&network, a), Some((3, 3)));
    let second = publish(&mut network, a, SECOND);
    network.advance(5);
    assert_eq!(copies(&network, a), Some((3, 3)));
    assert_eq!(blobs(&network, a), parts(&network, a, &second));
    for host in hosts {
        assert!(is_hosted(&network, host, a, &second.root));
        // The new version and nothing of the old one.
        assert_eq!(blobs(&network, host), blobs(&network, a));
        assert!(!network.store(host).has(&first.root));
        let state = network.node(host).state();
        assert_eq!(state.sealed_keys.epochs().count(), 0);
        assert_eq!(read(&network, host), Err(NetworkCode::SealKeyMissing));
    }

    // It is a real check: a host that lies does not pass it.
    network.tamper(hosts[2], Some(Tamper::WrongAnswers));
    network.leap(61);
    assert_eq!(copies(&network, a), Some((3, 2)));
    assert!(refused(&network, a, hosts[2], NetworkCode::AuditFailed));
}

fn hmac_sha256(key: &[u8], parts: &[&[u8]]) -> Vec<u8> {
    let key = hmac::Key::new(hmac::HMAC_SHA256, key);
    hmac::sign(&key, &parts.concat()).as_ref().to_vec()
}

fn sha_256(bytes: &[u8]) -> Vec<u8> {
    digest::digest(&digest::SHA256, bytes).as_ref().to_vec()
}

/// What no host may ever see of a version, with the name of each.
fn secrets(network: &Network, a: NodeId) -> Vec<(String, Vec<u8>)> {
    let state = network.node(a).state();
    let (record, version) = network.node(a).sealed_version(&site()).expect("opened");
    let sites: serde_json::Value =
        serde_json::from_str(network.disk(a, StateFile::SealedSites)).expect("JSON");
    let generation = sites["sites"][0]["gen"].as_str().expect("a generation");
    let generation = hex_decode(generation).expect("hexadecimal");
    let key = state.sealed_keys.for_record(&record).expect("a key");
    let key = serde_json::to_value(key).expect("JSON");
    let key = hex_decode(key.as_str().expect("a text")).expect("hexadecimal");
    // The secret that the keys of all chunks are derived from (HKDF-Extract).
    let derivation = hmac_sha256(b"tur-network/seal/1/site", &[&SEED]);

    let mut binary: Vec<(String, Vec<u8>)> = vec![
        ("the read key".to_owned(), key),
        ("the seed".to_owned(), SEED.to_vec()),
        ("the generation".to_owned(), generation.clone()),
    ];
    let mut text: Vec<(String, Vec<u8>)> = vec![("the title".to_owned(), TITLE.into())];
    let store = network.store(a);
    for file in version.files() {
        let path = file.path();
        let mut bytes: Vec<u8> = Vec::new();
        version
            .read_file(&store, file, &mut bytes)
            .expect("the file is read");
        text.push((format!("the path {path}"), path.into()));
        text.push((format!("the content of {path}"), bytes.clone()));
        binary.push((format!("the hash of {path}"), sha_256(&bytes)));
        bytes.resize(4096, 0);
        let hash = sha_256(&bytes);
        let entry = serde_json::to_value(file).expect("JSON");
        let chunk = entry["chunks"][0][1].as_str().expect("a chunk key");
        let chunk = hex_decode(chunk).expect("hexadecimal");
        // The derivation of section 5, done here once more. So what is
        // searched for is really what is used (HKDF-Expand).
        let len = 4096u32.to_be_bytes();
        let info: [&[u8]; 6] = [b"chunk-key", &[0], &generation, &len, &hash, &[1]];
        assert_eq!(hmac_sha256(&derivation, &info), chunk);
        binary.push((format!("the padded hash of {path}"), hash));
        binary.push((format!("the key of {path}"), chunk));
    }
    binary.push(("the derivation secret".to_owned(), derivation));
    for (name, bytes) in binary {
        text.push((format!("{name}, in digits"), hex_encode(&bytes).into()));
        text.push((name, bytes));
    }
    text
}

#[test]
fn nothing_a_host_is_given_contains_a_path_a_title_or_a_plaintext_hash() {
    let (mut network, a) = publisher();
    let hosts = [2, 3].map(|number| add_host(&mut network, a, number));
    let reader = add_reader(&mut network, a, 4, Role::Peer);
    share(&mut network, a, reader);
    publish(&mut network, a, FIRST);
    let mut hidden = secrets(&network, a);
    replicate(&mut network, a, 2);
    fetch(&mut network, reader);
    assert_eq!(read(&network, reader), whole(FIRST));
    network.advance(3);
    assert_eq!(copies(&network, a), Some((2, 2)));
    unshare(&mut network, a, reader);
    let second = publish(&mut network, a, SECOND);
    hidden.extend(secrets(&network, a));
    // With another audit of the new version.
    network.leap(61);
    assert_eq!(copies(&network, a), Some((2, 2)));

    for host in hosts {
        assert!(is_hosted(&network, host, a, &second.root));
        // Everything that was ever sent to it, and all that it has stored.
        let mut seen: Vec<u8> = Vec::new();
        for (_, to, frame) in network.frames() {
            if to == host {
                seen.extend_from_slice(frame);
            }
        }
        // The search does find what was sent.
        assert!(contains(&seen, site().to_string().as_bytes()));
        assert!(contains(&seen, second.root.to_string().as_bytes()));
        for &file in StateFile::all() {
            seen.extend_from_slice(network.disk(host, file).as_bytes());
        }
        let store = network.store(host);
        for id in store.ids().expect("listed") {
            seen.extend(store.get(&id).expect("read").expect("there"));
        }
        for (name, bytes) in &hidden {
            assert!(!contains(&seen, bytes), "{name}");
        }
    }
    // On the disk of the publisher the same search does find the key.
    let mut newest_first = hidden.iter().rev();
    let found = newest_first.find(|(name, _)| name == "the read key, in digits");
    let (_, key) = found.expect("it is there");
    let on_disk = network.disk(a, StateFile::SealedKeys);
    assert!(contains(on_disk.as_bytes(), key));
}

#[test]
fn a_sealed_site_that_was_offered_as_a_small_one_is_given_up() {
    let (mut network, a) = publisher();
    let host = add_host(&mut network, a, 2);
    network.tamper(a, Some(Tamper::SmallOffers));
    publish(&mut network, a, FIRST);
    replicate(&mut network, a, 1);
    network.advance(3);
    assert!(refused(&network, host, a, NetworkCode::QuotaExceeded));
    assert_eq!(blobs(&network, host), BTreeSet::new());
    assert_eq!(network.node(host).state().pins.iter().count(), 0);
}

#[test]
fn a_host_that_does_not_take_sealed_sites_refuses_the_offer() {
    let (mut network, a) = publisher();
    let host = add_host(&mut network, a, 2);
    // The default: for the other nodes of the same person only.
    configure(&mut network, host, false, HostingSealed::OwnNodes);
    let record = publish(&mut network, a, FIRST);
    replicate(&mut network, a, 1);
    network.advance(3);
    assert!(refused(&network, host, a, NetworkCode::SealHostingOff));
    assert!(refused(&network, a, host, NetworkCode::HostRefused));
    assert_eq!(blobs(&network, host), BTreeSet::new());
    assert_eq!(copies(&network, a), Some((1, 0)));

    // The person changes their mind, and later once more.
    configure(&mut network, host, false, HostingSealed::EveryoneAllowed);
    network.leap(62);
    assert_eq!(copies(&network, a), Some((1, 1)));
    assert!(is_hosted(&network, host, a, &record.root));
    configure(&mut network, host, false, HostingSealed::Nobody);
    network.advance(1);
    assert_eq!(blobs(&network, host), BTreeSet::new());

    // A node of the same person does not have to be asked.
    let own = network.add(3, true);
    network.pair(a, Role::OwnNode, own, Role::OwnNode);
    network.allow(a, own, &[Ability::BlobFetch]);
    network.allow(own, a, &[Ability::BlobStore]);
    let command = Command::SetHosting {
        enabled: true,
        quota_bytes: ROOMY,
        per_peer_bytes: ROOMY,
    };
    network.command(own, command);
    replicate(&mut network, a, 2);
    network.advance(5);
    assert!(is_hosted(&network, own, a, &record.root));
}

#[test]
fn withdrawing_a_sealed_site_removes_a_hosted_copy() {
    let (mut network, a) = publisher();
    let host = add_host(&mut network, a, 2);
    let record = publish(&mut network, a, FIRST);
    replicate(&mut network, a, 1);
    network.advance(5);
    assert!(is_hosted(&network, host, a, &record.root));
    let envelope = SiteWithdrawal::sign(&secret(), 1, network.now()).expect("signed");
    network.command(a, Command::WithdrawSite { envelope });
    network.advance(2);
    for node in [a, host] {
        assert_eq!(network.node(node).state().pins.iter().count(), 0);
        assert_eq!(blobs(&network, node), BTreeSet::new());
    }
}

#[test]
fn a_host_that_alters_sealed_blobs_is_found_out_by_a_reader() {
    let (mut network, a) = publisher();
    let honest = add_host(&mut network, a, 2);
    let liar = add_host(&mut network, a, 3);
    publish(&mut network, a, MANY);
    replicate(&mut network, a, 2);
    network.advance(5);
    assert_eq!(copies(&network, a), Some((2, 2)));
    // The reader knows the hosts, and A only from a sheet of paper.
    let reader = network.add(4, true);
    for host in [honest, liar] {
        network.pair(host, Role::Peer, reader, Role::Peer);
        network.allow(host, reader, &[Ability::BlobFetch]);
    }
    configure(&mut network, reader, true, HostingSealed::OwnNodes);
    network.tamper(liar, Some(Tamper::WrongAnswers));
    fetch(&mut network, reader);
    assert!(network.node(reader).wrong_blobs(&liar) > 0);
    assert_eq!(network.node(reader).wrong_blobs(&honest), 0);
    let key = printed(&network, a);
    sealed(&mut network, reader, SealedCommand::TakeKey { key });
    assert_eq!(read(&network, reader), whole(MANY));
}

// ----- Who is given a key -------------------------------------------------

#[test]
fn a_grant_is_given_only_to_who_is_entitled() {
    let (mut network, a) = publisher();
    let reader = add_reader(&mut network, a, 2, Role::Peer);
    let peer = add_reader(&mut network, a, 3, Role::Peer);
    let revoked = add_reader(&mut network, a, 4, Role::Peer);
    let own = add_reader(&mut network, a, 5, Role::OwnNode);
    let trusted = add_reader(&mut network, a, 6, Role::OwnNode);
    network.allow(a, trusted, &[Ability::BlobFetch, Ability::SealKeys]);
    // The ability means nothing for a node of another person.
    network.allow(a, peer, &[Ability::BlobFetch, Ability::SealKeys]);
    let stranger = network.add(7, true);
    share(&mut network, a, reader);
    share(&mut network, a, revoked);
    assert_eq!(epoch(&publish(&mut network, a, FIRST)), 1);
    network.advance(2);
    network.command(a, Command::RevokePeer { peer: revoked });
    let due = Notice::RotationDue { site: site() };
    assert!(network.notices(a).contains(&due));
    let second = publish(&mut network, a, SECOND);
    assert_eq!((second.seq, epoch(&second)), (2, 2));
    network.advance(2);

    assert!(!open(&mut network, a, stranger, 9001));
    assert!(!open(&mut network, a, revoked, 9002));
    let refusal = NetworkCode::SealKeyRefused;
    for (stream, node, epoch) in [(9003, peer, 2), (9004, own, 2), (9005, reader, 1)] {
        assert!(!refused(&network, a, node, refusal), "{stream}");
        assert!(open(&mut network, a, node, stream));
        assert_eq!(ask(&mut network, a, stream, epoch), no_key(epoch));
        // The person is told why, and the other node is not.
        assert!(refused(&network, a, node, refusal), "{stream}");
    }
    let keys = &network.node(a).state().sealed_keys;
    let expected = keys.get(&site(), 2).expect("a key").clone();
    assert!(open(&mut network, a, trusted, 9006));
    for stream in [9005, 9006] {
        let reply = ask(&mut network, a, stream, 2);
        let KeyReply::Grant {
            epoch, key, record, ..
        } = reply
        else {
            panic!("not a key but {reply:?}");
        };
        assert_eq!((epoch, &key), (2, &expected));
        let record = SiteRecord::open(&record, network.now()).expect("a record");
        assert_eq!(record, second);
    }
    // An epoch nobody has: the node is entitled, and there is nothing to give.
    assert_eq!(ask(&mut network, a, 9006, 9), no_key(9));
    assert!(!refused(&network, a, trusted, refusal));
}

#[test]
fn a_node_of_the_same_person_has_the_key_before_it_asks_for_the_site() {
    let (mut network, a) = publisher();
    let own = add_reader(&mut network, a, 2, Role::OwnNode);
    publish(&mut network, a, FIRST);
    network.advance(3);
    assert!(!has_key(&network, own, 1));
    network.allow(a, own, &[Ability::BlobFetch, Ability::SealKeys]);
    network.advance(3);
    assert!(has_key(&network, own, 1));
    let arrived = Notice::SealedKeyArrived {
        site: site(),
        epoch: 1,
        from: Some(a),
    };
    assert!(network.notices(own).contains(&arrived));
    // The publisher is gone for good, and the key stays.
    fetch(&mut network, own);
    network.cut(a, own);
    network.restart(own);
    assert_eq!(read(&network, own), whole(FIRST));
}

#[test]
fn only_the_publishers_node_gives_keys_in_stage_one() {
    let (mut network, a) = publisher();
    let own = add_reader(&mut network, a, 2, Role::OwnNode);
    let every = [Ability::BlobFetch, Ability::SealKeys];
    network.allow(a, own, &every);
    network.allow(own, a, &every);
    publish(&mut network, a, FIRST);
    fetch(&mut network, own);
    assert_eq!(read(&network, own), whole(FIRST));
    assert!(open(&mut network, own, a, 9001));
    assert_eq!(ask(&mut network, own, 9001, 1), no_key(1));
    assert!(refused(&network, own, a, NetworkCode::SealKeyRefused));
}

#[test]
fn a_key_that_does_not_match_the_record_is_never_stored() {
    let (mut network, a) = publisher();
    let reader = add_reader(&mut network, a, 2, Role::Peer);
    share(&mut network, a, reader);
    publish(&mut network, a, FIRST);
    let before = network.disk(reader, StateFile::SealedKeys).to_owned();
    network.tamper(a, Some(Tamper::WrongKeys));
    fetch(&mut network, reader);
    assert!(refused(&network, reader, a, NetworkCode::SealKeyWrong));
    assert_eq!(network.disk(reader, StateFile::SealedKeys), before);
    assert!(!has_key(&network, reader, 1));
    assert_eq!(read(&network, reader), Err(NetworkCode::SealKeyMissing));

    // The right one is still taken.
    network.tamper(a, None);
    network.cut(a, reader);
    network.restore(a, reader);
    network.advance(LONG_ENOUGH);
    assert_eq!(read(&network, reader), whole(FIRST));
}

#[test]
fn a_node_with_sealed_keys_off_never_asks_and_never_stores() {
    let (mut network, a) = publisher();
    let reader = add_reader(&mut network, a, 2, Role::OwnNode);
    network.allow(a, reader, &[Ability::BlobFetch, Ability::SealKeys]);
    configure(&mut network, reader, false, HostingSealed::OwnNodes);
    share(&mut network, a, reader);
    let before = network.disk(reader, StateFile::SealedKeys).to_owned();
    publish(&mut network, a, FIRST);
    fetch(&mut network, reader);
    network.leap(61);
    let questions = network
        .frames()
        .into_iter()
        .filter(|(protocol, to, _)| *protocol == "tur/key/1" && *to == a)
        .filter(|(_, _, frame)| decode_body::<KeyRequest>(frame).is_ok())
        .count();
    assert_eq!(questions, 0);
    assert_eq!(network.disk(reader, StateFile::SealedKeys), before);
    let missing = Notice::SealedKeyMissing {
        site: site(),
        seq: 1,
        epoch: 1,
    };
    assert!(network.notices(reader).contains(&missing));
    // It holds the site all the same, as every node could.
    assert_eq!(blobs(&network, reader), blobs(&network, a));
    assert_eq!(read(&network, reader), Err(NetworkCode::SealKeyMissing));
    let key = printed(&network, a);
    sealed(&mut network, reader, SealedCommand::TakeKey { key });
    let refusal = Notice::CommandRefused {
        code: NetworkCode::SealKeyMissing,
    };
    assert_eq!(network.notices(reader).last(), Some(&refusal));
}

#[test]
fn a_key_never_appears_in_an_envelope_a_log_or_an_error() {
    let (mut network, a) = publisher();
    let reader = add_reader(&mut network, a, 2, Role::Peer);
    share(&mut network, a, reader);
    publish(&mut network, a, FIRST);
    fetch(&mut network, reader);
    assert_eq!(read(&network, reader), whole(FIRST));
    let key = printed(&network, a);
    let digits = serde_json::to_value(&key.key).expect("JSON");
    let digits = digits.as_str().expect("a text");

    // On the wire it is in a grant, and nowhere else.
    let mut grants = 0;
    for (protocol, to, frame) in network.frames() {
        if !contains(frame, digits.as_bytes()) {
            continue;
        }
        assert_eq!((protocol, to), ("tur/key/1", reader));
        let reply: KeyReply = decode_body(frame).expect("an answer");
        let KeyReply::Grant { record, .. } = &reply else {
            panic!("not a grant: {reply:?}");
        };
        let record = serde_json::to_string(record).expect("JSON");
        assert!(!record.contains(digits));
        assert!(!format!("{reply:?}").contains(digits));
        grants += 1;
    }
    assert_eq!(grants, 1);
    // What the program around a node may log. Bytes would be shown as numbers.
    let numbers = format!("{:?}", digits.as_bytes());
    let numbers = numbers.trim_matches(['[', ']']);
    for (_, action) in network.log() {
        let mut shown = vec![format!("{action:?}")];
        if let Action::SendFrame { stream, body } = action {
            assert!(shown[0].ends_with("body: .. }"), "{}", shown[0]);
            let (stream, body) = (*stream, body.clone());
            shown.push(format!("{:?}", Event::Frame { stream, body }));
        }
        for text in shown {
            assert!(!text.contains(digits) && !text.contains(numbers));
        }
    }
    let command = Command::Sealed(SealedCommand::TakeKey { key: key.clone() });
    let event = Event::Command(command);
    assert!(!format!("{event:?}").contains(digits));
    for node in [a, reader] {
        let state = network.node(node).state();
        assert!(!format!("{state:?}").contains(digits));
        // On the disk it is in one file.
        for &file in StateFile::all() {
            let text = network.disk(node, file);
            assert_eq!(text.contains(digits), file == StateFile::SealedKeys);
        }
    }
    let mistyped = key.to_text().replacen("tur-read:", "tur-read:a", 1);
    let error = mistyped.parse::<PrintedKey>().expect_err("refused");
    assert!(!error.to_string().contains(&mistyped[20..40]), "{error}");
}

// ----- Epochs -------------------------------------------------------------

/// A publishes the first version, and a reader has read it.
fn shared() -> (Network, NodeId, NodeId) {
    let (mut network, a) = publisher();
    let reader = add_reader(&mut network, a, 2, Role::Peer);
    share(&mut network, a, reader);
    publish(&mut network, a, FIRST);
    network.advance(1);
    let offered = Notice::SealedOffered {
        site: site(),
        by: a,
    };
    assert!(network.notices(reader).contains(&offered));
    // It is another person's site, so it is asked for only when it is wanted.
    assert!(!has_key(&network, reader, 1));
    fetch(&mut network, reader);
    assert_eq!(read(&network, reader), whole(FIRST));
    (network, a, reader)
}

#[test]
fn an_unshared_reader_cannot_read_what_is_published_afterwards() {
    let (mut network, a, reader) = shared();
    unshare(&mut network, a, reader);
    let due = Notice::RotationDue { site: site() };
    assert_eq!(network.notices(a).last(), Some(&due));
    // Until then nothing has changed for the reader.
    assert_eq!(read(&network, reader), whole(FIRST));
    let kept = blobs(&network, reader);
    let keys = &network.node(reader).state().sealed_keys;
    let key = keys.get(&site(), 1).expect("a key").clone();
    let second = publish(&mut network, a, SECOND);
    assert_eq!(epoch(&second), 2);
    network.advance(3);
    // It asked for the new key and did not get it.
    assert!(refused(&network, a, reader, NetworkCode::SealKeyRefused));
    assert_eq!(told(&network, reader, &missing(2, 2)), 1);
    // What it could read stays, and it is not told again and again.
    for minutes in [0, 61, 180] {
        network.leap(minutes);
        assert_eq!(blobs(&network, reader), kept);
        assert_eq!(read(&network, reader), whole(FIRST));
        assert!(has_key(&network, reader, 1) && !has_key(&network, reader, 2));
        assert_eq!(told(&network, reader, &missing(2, 2)), 1);
    }
    // With what it has, the new version does not open, wherever it gets it.
    let store = network.store(a);
    let error = SealedVersion::open(&store, &second, &key).expect_err("refused");
    assert_eq!(error.code, NetworkCode::SealKeyWrong);
    assert_eq!(read(&network, a), whole(SECOND));
    // Asked for by hand, the new version is said to be out of reach, and that
    // costs nothing either.
    fetch(&mut network, reader);
    let failed = Notice::SiteFetchFailed {
        site: site(),
        code: NetworkCode::SealKeyMissing,
    };
    assert_eq!(told(&network, reader, &failed), 1);
    assert_eq!(read(&network, reader), whole(FIRST));
}

/// What a reader who kept an opened version can read of each of its files with
/// the blobs that this node has.
fn still_readable(network: &Network, node: NodeId, version: &SealedVersion) -> Vec<bool> {
    let store = network.store(node);
    let readable = |file| {
        let mut bytes: Vec<u8> = Vec::new();
        version.read_file(&store, file, &mut bytes).is_ok()
    };
    version.files().iter().map(readable).collect()
}

#[test]
fn an_unshared_reader_still_reads_what_did_not_change() {
    let (mut network, a, reader) = shared();
    let (_, version) = network.node(reader).sealed_version(&site()).expect("open");
    unshare(&mut network, a, reader);
    publish(&mut network, a, SECOND);
    network.advance(3);
    // This is what the design says and what the person is told: the unchanged
    // file has the chunk key it had. A has the blobs of the second version only.
    assert_eq!(still_readable(&network, a, &version), [true, false]);
    // Its own copy of the first version is whole.
    assert_eq!(still_readable(&network, reader, &version), [true, true]);
}

#[test]
fn after_a_reseal_an_unshared_reader_reads_nothing_of_the_new_version() {
    let (mut network, a, reader) = shared();
    let opened = network.node(reader).sealed_version(&site());
    let (first, version) = opened.expect("open");
    let old = parts(&network, a, &first);
    let keys = &network.node(reader).state().sealed_keys;
    let key = keys.get(&site(), 1).expect("a key").clone();
    unshare(&mut network, a, reader);
    let random = network.seal_random();
    let reseal = SealedCommand::Reseal {
        site: site(),
        random,
    };
    sealed(&mut network, a, reseal);
    // The very same files.
    let second = publish(&mut network, a, FIRST);
    network.advance(3);
    assert!(old.is_disjoint(&parts(&network, a, &second)));
    assert_eq!(still_readable(&network, a, &version), [false, false]);
    assert_eq!(blobs(&network, reader), old);
    let store = network.store(a);
    let error = SealedVersion::open(&store, &second, &key).expect_err("refused");
    assert_eq!(error.code, NetworkCode::SealKeyWrong);
    assert_eq!(read(&network, a), whole(FIRST));
}

#[test]
fn a_revoked_own_node_is_not_given_the_next_epoch() {
    let (mut network, a) = publisher();
    let every = [Ability::BlobFetch, Ability::SealKeys];
    let lost = add_reader(&mut network, a, 2, Role::OwnNode);
    let other = add_reader(&mut network, a, 3, Role::OwnNode);
    for node in [lost, other] {
        network.allow(a, node, &every);
    }
    publish(&mut network, a, FIRST);
    network.advance(3);
    assert!(has_key(&network, lost, 1) && has_key(&network, other, 1));
    network.command(a, Command::RevokePeer { peer: lost });
    let due = Notice::RotationDue { site: site() };
    assert!(network.notices(a).contains(&due));
    assert_eq!(epoch(&publish(&mut network, a, SECOND)), 2);
    network.advance(LONG_ENOUGH);
    assert!(!open(&mut network, a, lost, 9001));
    assert!(!has_key(&network, lost, 2));
    assert!(has_key(&network, other, 2));

    // The same for one that only loses the ability.
    network.allow(a, other, &[Ability::BlobFetch]);
    assert_eq!(epoch(&publish(&mut network, a, FIRST)), 3);
    network.advance(3);
    assert!(!has_key(&network, other, 3));
}

#[test]
fn a_reader_away_during_a_rotation_reads_again_after_it_reconnects() {
    let (mut network, a, reader) = shared();
    network.cut(a, reader);
    sealed(&mut network, a, SealedCommand::Rotate { site: site() });
    assert_eq!(epoch(&publish(&mut network, a, SECOND)), 2);
    // A is not there all the time either.
    network.restart(a);
    network.advance(3);
    assert_eq!(read(&network, reader), whole(FIRST));
    network.restore(a, reader);
    network.advance(LONG_ENOUGH);
    assert_eq!(read(&network, reader), whole(SECOND));
    // The key of the epoch that is over is of no use any more.
    for node in [a, reader] {
        assert!(has_key(&network, node, 2) && !has_key(&network, node, 1));
    }
}

#[test]
fn a_version_that_comes_before_its_key_does_not_replace_a_readable_one() {
    let (mut network, a, reader) = shared();
    network.cut(a, reader);
    unshare(&mut network, a, reader);
    let second = publish(&mut network, a, SECOND);
    assert_eq!((second.seq, epoch(&second)), (2, 2));
    network.restart(a);
    network.restore(a, reader);
    network.advance(LONG_ENOUGH);
    assert_eq!(told(&network, reader, &missing(2, 2)), 1);
    assert!(!has_key(&network, reader, 2));
    assert_eq!(read(&network, reader), whole(FIRST));
    // The person at A thinks better of it.
    share(&mut network, a, reader);
    network.advance(3);
    assert_eq!(read(&network, reader), whole(SECOND));
    assert_eq!(blobs(&network, reader), parts(&network, a, &second));
    assert!(has_key(&network, reader, 2) && !has_key(&network, reader, 1));
}

#[test]
fn a_key_that_comes_before_its_version_leaves_the_one_before_readable() {
    let (mut network, a) = publisher();
    let own = add_reader(&mut network, a, 2, Role::OwnNode);
    let every = [Ability::BlobFetch, Ability::SealKeys];
    network.allow(a, own, &every);
    publish(&mut network, a, FIRST);
    network.advance(3);
    fetch(&mut network, own);
    assert_eq!(read(&network, own), whole(FIRST));
    network.cut(a, own);
    sealed(&mut network, a, SealedCommand::Rotate { site: site() });
    assert_eq!(epoch(&publish(&mut network, a, SECOND)), 2);
    // For a while it is given keys and told of no version.
    network.allow(a, own, &[Ability::SealKeys]);
    network.restart(a);
    network.restore(a, own);
    network.advance(LONG_ENOUGH);
    assert!(has_key(&network, own, 1) && has_key(&network, own, 2));
    assert_eq!(read(&network, own), whole(FIRST));
    network.allow(a, own, &every);
    network.leap(61);
    assert_eq!(read(&network, own), whole(SECOND));
    assert_eq!(told(&network, own, &missing(2, 2)), 0);
    assert!(has_key(&network, own, 2) && !has_key(&network, own, 1));
}

#[test]
fn a_reader_whose_publisher_never_returns_keeps_what_it_can_read() {
    let (mut network, a, reader) = shared();
    let host = add_host(&mut network, a, 3);
    network.pair(host, Role::Peer, reader, Role::Peer);
    network.allow(host, reader, &[Ability::BlobFetch]);
    replicate(&mut network, a, 1);
    // A may offer it to the reader first, which keeps nothing for others.
    network.advance(10);
    network.cut(a, reader);
    sealed(&mut network, a, SealedCommand::Rotate { site: site() });
    let second = publish(&mut network, a, SECOND);
    network.advance(5);
    assert!(is_hosted(&network, host, a, &second.root));
    let key = printed(&network, a);
    // From now on there is only the host, which has the new version and no key.
    network.cut(a, host);
    network.leap(3 * 24 * 60);
    assert_eq!(told(&network, reader, &missing(2, 2)), 1);
    assert_eq!(read(&network, reader), whole(FIRST));
    // After a restart it learns of the new version again.
    network.restart(reader);
    assert_eq!(read(&network, reader), whole(FIRST));
    network.advance(LONG_ENOUGH);
    assert_eq!(told(&network, reader, &missing(2, 2)), 2);
    assert_eq!(read(&network, reader), whole(FIRST));
    // The key was printed, and the host has the rest.
    take(&mut network, reader, key);
    network.advance(3);
    assert_eq!(read(&network, reader), whole(SECOND));
    assert!(has_key(&network, reader, 2) && !has_key(&network, reader, 1));
}

#[test]
fn only_the_newest_version_waits_for_its_key() {
    let (mut network, a, reader) = shared();
    unshare(&mut network, a, reader);
    publish(&mut network, a, SECOND);
    network.advance(3);
    let second = printed(&network, a);
    sealed(&mut network, a, SealedCommand::Rotate { site: site() });
    assert_eq!(epoch(&publish(&mut network, a, MANY)), 3);
    network.advance(3);
    let third = printed(&network, a);
    for (seq, epoch) in [(2, 2), (3, 3)] {
        assert_eq!(told(&network, reader, &missing(seq, epoch)), 1);
    }
    assert_eq!(read(&network, reader), whole(FIRST));
    // The key of the version that was passed over fits nothing that is known.
    take(&mut network, reader, second);
    assert!(is_key_refused(&network, reader));
    assert_eq!(read(&network, reader), whole(FIRST));
    take(&mut network, reader, third);
    network.advance(3);
    assert_eq!(read(&network, reader), whole(MANY));
}

#[test]
fn a_version_that_waits_for_its_key_is_forgotten_when_it_is_withdrawn() {
    let (mut network, a, reader) = shared();
    unshare(&mut network, a, reader);
    publish(&mut network, a, SECOND);
    network.advance(3);
    let key = printed(&network, a);
    let envelope = SiteWithdrawal::sign(&secret(), 2, network.now()).expect("signed");
    network.command(a, Command::WithdrawSite { envelope });
    network.advance(3);
    take(&mut network, reader, key);
    assert!(is_key_refused(&network, reader));
    network.leap(61);
    // What a person fetched stays with them, also when it was withdrawn.
    assert_eq!(read(&network, reader), whole(FIRST));
}

#[test]
fn a_version_that_waits_for_its_key_is_forgotten_with_the_site() {
    let (mut network, a, reader) = shared();
    unshare(&mut network, a, reader);
    publish(&mut network, a, SECOND);
    network.advance(3);
    let key = printed(&network, a);
    network.command(reader, Command::UnpinSite { site: site() });
    take(&mut network, reader, key);
    assert!(is_key_refused(&network, reader));
    network.leap(61);
    assert!(!has_key(&network, reader, 1) && !has_key(&network, reader, 2));
    assert_eq!(blobs(&network, reader), BTreeSet::new());
}

#[test]
fn a_reader_that_also_hosts_the_site_goes_on_reading_its_own_version() {
    let (mut network, a, reader) = shared();
    network.allow(reader, a, &[Ability::BlobStore]);
    configure(&mut network, reader, true, HostingSealed::EveryoneAllowed);
    let command = Command::SetHosting {
        enabled: true,
        quota_bytes: ROOMY,
        per_peer_bytes: ROOMY,
    };
    network.command(reader, command);
    replicate(&mut network, a, 1);
    network.advance(5);
    network.cut(a, reader);
    unshare(&mut network, a, reader);
    publish(&mut network, a, SECOND);
    // Its record does not follow the one the reader has.
    let third = publish(&mut network, a, MANY);
    assert_eq!((third.seq, epoch(&third)), (3, 2));
    network.restore(a, reader);
    network.advance(LONG_ENOUGH);
    network.leap(61);
    // The copy for A is replaced as on every host, and the person's is not.
    assert!(is_hosted(&network, reader, a, &third.root));
    assert_eq!(read(&network, reader), whole(FIRST));
    network.restart(reader);
    network.advance(LONG_ENOUGH);
    assert_eq!(read(&network, reader), whole(FIRST));
    let key = printed(&network, a);
    take(&mut network, reader, key);
    network.advance(3);
    assert_eq!(read(&network, reader), whole(MANY));
}

#[test]
fn a_node_that_could_never_read_a_site_takes_every_new_version() {
    let (mut network, a) = publisher();
    let reader = add_reader(&mut network, a, 2, Role::Peer);
    publish(&mut network, a, FIRST);
    fetch(&mut network, reader);
    sealed(&mut network, a, SealedCommand::Rotate { site: site() });
    let second = publish(&mut network, a, SECOND);
    network.advance(3);
    assert_eq!(blobs(&network, reader), parts(&network, a, &second));
    for number in [1, 2] {
        assert_eq!(told(&network, reader, &missing(number, number)), 1);
    }
    let key = printed(&network, a);
    take(&mut network, reader, key);
    assert_eq!(read(&network, reader), whole(SECOND));
}

/// Finding out that a blob of the kept version is gone is no reason to give up
/// its key: the blob can be fetched again, and the key perhaps not.
#[test]
fn a_kept_version_with_a_damaged_blob_is_not_given_up_for_one_without_a_key() {
    let (network, a, _) = shared();
    let state = network.node(a).state();
    let (record, _) = state.sites.newest(&site()).expect("a version");
    // The root, the lists, the head, the manifest and the files.
    let every = parts(&network, a, record);
    assert!(every.len() >= 5);
    let root = record.root;
    let mut unreadable = 0;
    for id in &every {
        let (mut network, a, reader) = shared();
        assert!(network.node(reader).reads_kept(&site()));
        network.store(reader).lock().damage(id);
        if read(&network, reader) == Err(NetworkCode::BlobMissing) {
            unreadable += 1;
        }
        unshare(&mut network, a, reader);
        assert_eq!(publish(&mut network, a, SECOND).seq, 2);
        network.advance(3);
        assert_eq!(told(&network, reader, &missing(2, 2)), 1);
        let pins = &network.node(reader).state().pins;
        assert!(pins.holds(&site(), &root), "{id} was damaged");
        assert!(has_key(&network, reader, 1));
        // With the key of the newer one there is no reason to wait.
        let key = printed(&network, a);
        take(&mut network, reader, key);
        network.advance(3);
        assert_eq!(read(&network, reader), whole(SECOND));
        assert!(!has_key(&network, reader, 1));
    }
    assert_eq!(unreadable, every.len());
}

/// But one that is here as a whole and does not open is worth nothing.
#[test]
fn a_kept_version_that_does_not_open_is_replaced_by_one_without_a_key() {
    let (mut network, a) = publisher();
    let reader = add_reader(&mut network, a, 2, Role::Peer);
    publish_broken(&mut network, a, FIRST);
    // Without a key nobody can tell.
    fetch(&mut network, reader);
    assert_eq!(told(&network, reader, &missing(1, 1)), 1);
    let key = printed(&network, a);
    take(&mut network, reader, key);
    assert!(has_key(&network, reader, 1));
    assert_eq!(told(&network, reader, &unreadable(1)), 1);
    assert!(!network.node(reader).reads_kept(&site()));
    sealed(&mut network, a, SealedCommand::Rotate { site: site() });
    let second = publish(&mut network, a, SECOND);
    assert_eq!(epoch(&second), 2);
    network.advance(3);
    let pins = &network.node(reader).state().pins;
    assert!(pins.holds(&site(), &second.root));
}

#[test]
fn a_site_that_was_given_up_leaves_no_key() {
    let (mut network, _, reader) = shared();
    network.command(reader, Command::UnpinSite { site: site() });
    network.advance(1);
    assert!(!has_key(&network, reader, 1));
    assert_eq!(blobs(&network, reader), BTreeSet::new());
}

/// The key of the newest version, as its publisher would print it.
fn printed(network: &Network, a: NodeId) -> PrintedKey {
    let state = network.node(a).state();
    let (record, _) = state.sites.newest(&site()).expect("a version");
    let key = state.sealed_keys.for_record(record).expect("a key").clone();
    PrintedKey {
        site: site(),
        epoch: epoch(record),
        key,
    }
}

#[test]
fn a_printed_read_key_opens_the_site_and_a_mistyped_one_is_refused() {
    let (mut network, a) = publisher();
    let reader = add_reader(&mut network, a, 2, Role::Peer);
    publish(&mut network, a, FIRST);
    let text = printed(&network, a).to_text();
    let key: PrintedKey = text.parse().expect("read");
    let take = |network: &mut Network, key: &PrintedKey| {
        let command = SealedCommand::TakeKey { key: key.clone() };
        sealed(network, reader, command);
        network.notices(reader).last().cloned()
    };
    let wrong = Some(Notice::CommandRefused {
        code: NetworkCode::SealKeyWrong,
    });
    // Before there is a record, nothing says that it is the right one.
    assert_eq!(take(&mut network, &key), wrong);
    fetch(&mut network, reader);
    assert_eq!(read(&network, reader), Err(NetworkCode::SealKeyMissing));

    let mut other = text.to_string();
    let last = other.pop().expect("a character");
    other.push(if last == 'a' { 'q' } else { 'a' });
    let error = other.parse::<PrintedKey>().expect_err("refused");
    assert_eq!(error.code, NetworkCode::SealKeyWrong);
    // A sheet of another site, typed without an error.
    let mut foreign = key.clone();
    foreign.key = ReadKey::from_bytes([9; 32]);
    assert_eq!(take(&mut network, &foreign), wrong);
    assert_eq!(read(&network, reader), Err(NetworkCode::SealKeyMissing));

    let arrived = Notice::SealedKeyArrived {
        site: site(),
        epoch: 1,
        from: None,
    };
    assert_eq!(take(&mut network, &key), Some(arrived));
    assert_eq!(read(&network, reader), whole(FIRST));
    network.restart(reader);
    assert_eq!(read(&network, reader), whole(FIRST));
}

#[test]
fn a_head_that_does_not_open_leaves_the_previous_version_readable() {
    let (mut network, a, reader) = shared();
    assert_eq!(publish_broken(&mut network, a, SECOND).seq, 2);
    network.advance(3);
    assert_eq!(told(&network, reader, &unreadable(2)), 1);
    assert_eq!(read(&network, reader), whole(FIRST));
    // It is not fetched again and again, and the next good version is taken.
    network.leap(125);
    assert_eq!(told(&network, reader, &unreadable(2)), 1);
    assert_eq!(read(&network, reader), whole(FIRST));
    assert_eq!(publish(&mut network, a, SECOND).seq, 3);
    network.advance(3);
    assert_eq!(read(&network, reader), whole(SECOND));
}

#[test]
fn a_head_that_does_not_open_with_a_key_that_came_later_replaces_nothing() {
    let (mut network, a, reader) = shared();
    unshare(&mut network, a, reader);
    let broken = publish_broken(&mut network, a, SECOND);
    assert_eq!((broken.seq, epoch(&broken)), (2, 2));
    network.advance(3);
    // Without the key nobody can tell that it is broken.
    assert_eq!(told(&network, reader, &missing(2, 2)), 1);
    assert_eq!(told(&network, reader, &unreadable(2)), 0);
    assert_eq!(read(&network, reader), whole(FIRST));
    let key = printed(&network, a);
    take(&mut network, reader, key);
    network.advance(3);
    assert!(has_key(&network, reader, 2));
    for minutes in [0, 125] {
        network.leap(minutes);
        assert_eq!(told(&network, reader, &unreadable(2)), 1);
        assert_eq!(read(&network, reader), whole(FIRST));
    }
    // The next version of that epoch is good, and its key is here.
    let third = publish(&mut network, a, SECOND);
    assert_eq!((third.seq, epoch(&third)), (3, 2));
    network.advance(3);
    assert_eq!(read(&network, reader), whole(SECOND));
}
