// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Sealed sites between whole daemons over 127.0.0.1: hosts that never have a
//! key, readers that are added and taken away, and what the daemon must do so
//! that no key is lost and none is written where it does not belong.
//!
//! That `tur/key/1` is carried at all is shown by every test in which a reader
//! gets a key: there is no other way to it but a printed one.
//!
//! What the daemons send is recorded where it is handed to the transport and
//! where it comes from there, because on the wire it is encrypted. The log is
//! recorded line by line as it is written.

mod support;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use serde_json::Value;
use tur_network::blobstore::DirStore;
use tur_network::encoding::{hex_decode, hex_encode};
use tur_network::record::Ability;
use tur_network::sealed::SealedVersion;
use tur_network::settings::{HostingSealed, Settings};
use tur_network::trust::Role;
use tur_network::{NetworkCode, NodeState, SiteId, StateFile};
use tur_networkd::config::Recording;
use tur_networkd::control::{
    self, Call, Nothing, Operation, Progress, ReadKeyTaken, ReadKeyText, SealedStatus, SettingsSet,
    SiteCreate, SiteCreated, SiteExport, SiteImport, SiteName, SiteOpen, SitePublish, SiteReseal,
    SiteRotated, SiteShare, SiteShared, SiteUnpin, SiteUnshare, SiteUnshared, TakeReadKey,
};
use tur_networkd::log::now_ms;
use tur_networkd::{Failure, ShellCode};

use support::{Scratch, TestNode, pair, pair_as, pattern, taking_part, until};

const NAME: &str = "letters";
const TITLE: &str = "Private letters of May";

/// The files of a directory with their paths, sorted.
type Files = Vec<(String, Vec<u8>)>;

/// The first version of the site. One file has several chunks.
fn first() -> Files {
    vec![
        ("large.bin".to_owned(), pattern(5, 600 * 1024)),
        (
            "letters/one.txt".to_owned(),
            b"the first private letter".to_vec(),
        ),
        (
            "letters/two.txt".to_owned(),
            b"the second private letter".to_vec(),
        ),
    ]
}

/// A later one, of which one file has changed.
fn changed(text: &str) -> Files {
    let mut files = first();
    files[2].1 = text.as_bytes().to_vec();
    files
}

fn write_files(directory: &Path, files: &Files) {
    for (path, bytes) in files {
        let path = directory.join(path);
        fs::create_dir_all(path.parent().expect("a directory")).expect("created");
        fs::write(path, bytes).expect("written");
    }
}

/// Every file below a directory. Empty if there is no such directory.
fn files_below(directory: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries {
        let path = entry.expect("listed").path();
        if path.is_dir() {
            found.extend(files_below(&path));
        } else {
            found.push(path);
        }
    }
    found.sort();
    found
}

fn read_files(directory: &Path) -> Files {
    files_below(directory)
        .into_iter()
        .map(|path| {
            let name = path.strip_prefix(directory).expect("below it");
            let name = name.to_str().expect("UTF-8").to_owned();
            (name, fs::read(&path).expect("read"))
        })
        .collect()
}

fn blobs(node: &TestNode) -> Vec<PathBuf> {
    files_below(&node.directory().join("blobs"))
}

/// A node whose log and whose frames are recorded. It is not started yet.
fn watched(number: u8, settings: &Settings) -> TestNode {
    let mut node = TestNode::new(number, settings);
    watch(&mut node);
    node
}

fn watch(node: &mut TestNode) {
    // Kept until the process ends, like the daemon could.
    let log: &'static Mutex<String> = Box::leak(Box::default());
    let frames: &'static Recording = Box::leak(Box::default());
    node.config.testing.log = Some(log);
    node.config.testing.frames = Some(frames);
}

fn log_of(node: &TestNode) -> String {
    let log = node.config.testing.log.expect("it is watched");
    log.lock().expect("not poisoned").clone()
}

/// Everything a node has sent and received.
fn frames_of(node: &TestNode) -> Vec<u8> {
    let frames = node.config.testing.frames.expect("it is watched");
    let frames = frames.lock().expect("not poisoned");
    let mut all = Vec::new();
    for (_, body) in frames.iter() {
        all.extend_from_slice(body);
        // So that nothing is found that no single frame has.
        all.push(0);
    }
    all
}

/// Everything in the state directory of a node, blobs too.
fn disk_of(node: &TestNode) -> Vec<u8> {
    let mut all = Vec::new();
    for path in files_below(node.directory()) {
        // The control socket is there too, and a file can be replaced
        // meanwhile.
        if let Ok(bytes) = fs::read(&path) {
            all.extend(bytes);
            all.push(0);
        }
    }
    all
}

fn contains(bytes: &[u8], part: &[u8]) -> bool {
    let Some((begin, _)) = part.split_first() else {
        return true;
    };
    let mut rest = bytes;
    while let Some(position) = rest.iter().position(|byte| byte == begin) {
        rest = &rest[position..];
        if rest.starts_with(part) {
            return true;
        }
        rest = &rest[1..];
    }
    false
}

fn state_of(node: &TestNode) -> NodeState {
    NodeState::load(node.directory(), now_ms() / 1000).expect("the state is read")
}

fn epochs_of(node: &TestNode) -> Vec<u64> {
    let state = state_of(node);
    state.sealed_keys.epochs().map(|(_, epoch)| epoch).collect()
}

/// Settings of a node that takes part and wants to read sealed sites.
fn reading() -> Settings {
    Settings {
        sealed_keys: true,
        ..taking_part()
    }
}

fn create_sealed(node: &TestNode) -> SiteId {
    let created: SiteCreated = node
        .call(&Call::SiteCreate(SiteCreate {
            name: NAME.to_owned(),
            title: Some(TITLE.to_owned()),
            sealed: true,
        }))
        .expect("created");
    created.site
}

fn try_publish(node: &TestNode, directory: &Path) -> Result<Operation, Failure> {
    node.call(&Call::SitePublish(SitePublish {
        site: NAME.to_owned(),
        directory: directory.to_str().expect("UTF-8").to_owned(),
        title: None,
    }))
}

fn share(node: &TestNode, with: &TestNode) -> SiteShared {
    node.call(&Call::SiteShare(SiteShare {
        site: NAME.to_owned(),
        node: with.id.to_string(),
    }))
    .expect("shared")
}

fn unshare(node: &TestNode, with: &TestNode, confirm: bool) -> Result<SiteUnshared, Failure> {
    node.call(&Call::SiteUnshare(SiteUnshare {
        site: NAME.to_owned(),
        node: with.id.to_string(),
        confirm,
    }))
}

fn sealed_status(node: &TestNode, site: SiteId) -> SealedStatus {
    let status = node.site(site).expect("known");
    assert!(status.site.sealed);
    status.sealed.expect("a sealed site")
}

/// The version that can be read on a node, if there is one.
fn readable(node: &TestNode, site: SiteId) -> Option<u64> {
    let status = node.site(site).ok()?;
    status.sealed?.readable_version
}

async fn reads(node: &TestNode, site: SiteId, version: u64) {
    until("the version can be read", || {
        readable(node, site) == Some(version)
    })
    .await;
}

/// The files of the version that a node can read.
async fn opened(node: &TestNode, site: SiteId) -> Files {
    let scratch = Scratch::new();
    let target = scratch.path().join("open");
    let operation: Operation = node
        .call(&Call::SiteOpen(SiteOpen {
            site: site.to_string(),
            directory: target.to_str().expect("UTF-8").to_owned(),
        }))
        .expect("begun");
    node.done(&operation).await;
    read_files(&target)
}

fn read_key(node: &TestNode) -> ReadKeyText {
    node.call(&Call::SiteReadKey(SiteName {
        site: NAME.to_owned(),
    }))
    .expect("a key")
}

/// What nobody without a key may ever see of the site of a publisher, with the
/// name of each. The keys of the chunks are read from the opened version.
fn secrets(node: &TestNode, site: SiteId) -> Vec<(String, Vec<u8>)> {
    let state = state_of(node);
    let store = DirStore::new(node.directory());
    let (record, _) = state.sites.newest(&site).expect("a version");
    let key = state.sealed_keys.for_record(record).expect("a key");
    let version = SealedVersion::open(&store, record, key).expect("opened");
    let mut found = vec![("the title".to_owned(), TITLE.as_bytes().to_vec())];
    let mut digits = vec![("the read key".to_owned(), text_of(key))];
    let entry = state.sealed_sites.get(&site).expect("an entry");
    digits.push(("the generation".to_owned(), text_of(entry.generation())));
    let mut chunk_keys = 0;
    for file in version.files() {
        let path = file.path();
        let mut bytes: Vec<u8> = Vec::new();
        version
            .read_file(&store, file, &mut bytes)
            .expect("the file is read");
        bytes.truncate(24);
        found.push((format!("the path {path}"), path.as_bytes().to_vec()));
        found.push((format!("the content of {path}"), bytes));
        let entry = serde_json::to_value(file).expect("JSON");
        for chunk in entry["chunks"].as_array().expect("the chunks") {
            let key = chunk[1].as_str().expect("a key").to_owned();
            digits.push((format!("a chunk key of {path}"), key));
            chunk_keys += 1;
        }
    }
    assert!(chunk_keys > version.files().len(), "one file has several");
    for (name, text) in digits {
        let bytes = hex_decode(&text).expect("hexadecimal");
        assert_eq!(hex_encode(&bytes), text);
        found.push((format!("{name}, in digits"), text.into_bytes()));
        found.push((name, bytes));
    }
    found
}

fn text_of(secret: &impl serde::Serialize) -> String {
    let value = serde_json::to_value(secret).expect("JSON");
    value.as_str().expect("a text").to_owned()
}

/// Runs the program against the daemon of a node and returns what it printed.
fn printed(node: &TestNode, arguments: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_tur-networkd"))
        .arg("--control")
        .arg(&node.config.control)
        .args(arguments)
        .output()
        .expect("it runs");
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{arguments:?}: {errors}");
    String::from_utf8(output.stdout).expect("text")
}

/// As [`printed`], for a program that is given a line on its standard input.
fn printed_for(node: &TestNode, arguments: &[&str], line: &str) -> String {
    let mut program = Command::new(env!("CARGO_BIN_EXE_tur-networkd"))
        .arg("--control")
        .arg(&node.config.control)
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("it runs");
    let mut input = program.stdin.take().expect("an input");
    writeln!(input, "{line}").expect("written");
    // It has to do with the line alone: the input is still open.
    let output = program.wait_with_output().expect("it ends");
    drop(input);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{arguments:?}: {errors}");
    String::from_utf8(output.stdout).expect("text")
}

/// T12, T13 and T26: two hosts keep a site without ever seeing a key, and are
/// enough for a reader when the publisher does not come back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sealed_site_outlives_its_publisher_on_hosts_that_cannot_read_it() {
    let mut a = watched(1, &taking_part());
    // A host of somebody else takes sealed sites only if it says so. One of the
    // same person does without.
    let everyone = Settings {
        hosting_sealed: HostingSealed::EveryoneAllowed,
        ..taking_part()
    };
    let mut b = watched(2, &everyone);
    let mut c = watched(3, &taking_part());
    let mut e = watched(4, &reading());
    for node in [&mut a, &mut b, &mut c, &mut e] {
        node.start().await;
    }
    pair(&a, &b).await;
    pair_as(Role::OwnNode, &a, &c).await;
    for (host, domain) in [(&b, "home"), (&c, "office")] {
        a.allow(host, &[Ability::BlobFetch], Some(domain));
        host.allow(&a, &[Ability::BlobStore], None);
        assert!(host.host().enabled);
    }

    let source = Scratch::new();
    write_files(source.path(), &first());
    let site = create_sealed(&a);
    assert_eq!(a.publish(NAME, source.path()).await, 1);
    assert_eq!(readable(&a, site), Some(1));
    a.replicate(site, 2);
    until("both hosts answered an audit", || a.answered(site) == 2).await;

    // The reader is another computer of the same person. It gets the key before
    // it has anything of the site.
    let events = e.subscribe();
    pair_as(Role::OwnNode, &a, &e).await;
    pair(&b, &e).await;
    b.allow(&e, &[Ability::BlobFetch], None);
    a.allow(&e, &[Ability::BlobFetch, Ability::SealKeys], None);
    until("the reader has the key", || {
        !events.named("sealed_key_arrived").is_empty()
    })
    .await;

    // The key on the terminal, once.
    let shown = printed(&a, &["site", "read-key", "show", NAME]);
    let key = shown.lines().next().expect("a line").to_owned();
    assert_eq!(key, read_key(&a).text);
    let mut hidden = secrets(&a, site);
    hidden.push(("the printed key".to_owned(), key.into_bytes()));
    let status: Value = a
        .call(&Call::SiteStatus(SiteName {
            site: NAME.to_owned(),
        }))
        .expect("a status");

    a.stop().await;
    until("the publisher is gone", || {
        !b.is_connected(&a) && !e.is_connected(&a)
    })
    .await;
    assert!(readable(&e, site).is_none());
    assert_eq!(e.fetch(site, None).await, 1);
    reads(&e, site, 1).await;
    assert!(opened(&e, site).await == first());
    assert_eq!(e.site(site).expect("known").site.title, TITLE);

    let name = site.to_string();
    for host in [&b, &c] {
        let described = host.site(site).expect("known");
        assert!(described.complete && described.site.title.is_empty());
        let code = sealed_status(host, site).code;
        assert_eq!(code.as_deref(), Some(NetworkCode::SealKeyMissing.as_str()));
        assert!(epochs_of(host).is_empty());
        let (frames, disk) = (frames_of(host), disk_of(host));
        // The search does find what is there.
        assert!(contains(&frames, name.as_bytes()));
        assert!(contains(&disk, name.as_bytes()));
        for (what, bytes) in &hidden {
            assert!(!contains(&frames, bytes), "a host was sent {what}");
            assert!(!contains(&disk, bytes), "a host has stored {what}");
        }
    }
    // The key did travel, to the reader, and the same search finds it there.
    let digits = hidden
        .iter()
        .find(|(what, _)| what == "the read key, in digits")
        .map(|(_, bytes)| bytes.clone())
        .expect("it is among them");
    for node in [&a, &e] {
        assert!(contains(&frames_of(node), &digits));
        assert!(contains(&disk_of(node), &digits));
    }
    let status = status.to_string();
    for (what, bytes) in &hidden {
        for node in [&a, &b, &c, &e] {
            assert!(
                !contains(log_of(node).as_bytes(), bytes),
                "a log has {what}"
            );
        }
        // The title is told to the person here.
        let allowed = what == "the title";
        assert!(allowed || !contains(status.as_bytes(), bytes), "{what}");
    }
    assert!(log_of(&e).contains("sealed_key_arrived"));
    assert!(log_of(&b).contains(&name));

    // Whoever takes fewer sites deletes those that are left out, and is asked
    // first.
    let narrow = |confirm: bool| {
        b.call::<control::Settings>(&Call::SettingsSet(SettingsSet {
            hosting_sealed: Some(HostingSealed::OwnNodes),
            confirm,
            ..SettingsSet::default()
        }))
    };
    let refused = narrow(false).expect_err("not confirmed");
    assert_eq!(refused.code, ShellCode::NotConfirmed.as_str());
    assert!(b.site(site).expect("known").complete);
    let changed = narrow(true).expect("changed");
    assert_eq!(changed.hosting_sealed, HostingSealed::OwnNodes);
    assert!(changed.consequences.is_some());
    until("the copy is deleted", || blobs(&b).is_empty()).await;
    assert!(state_of(&b).pins.iter().next().is_none());
    assert!(c.site(site).expect("known").complete);
}

/// Readers come and go, and everybody is stopped and started once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_reader_who_is_taken_away_keeps_the_old_and_does_not_get_the_new() {
    let mut a = TestNode::started(1).await;
    let mut b = TestNode::new(2, &reading());
    let mut d = TestNode::new(3, &reading());
    watch(&mut b);
    b.start().await;
    d.start().await;
    a.keep_address();
    d.keep_address();
    let events = b.subscribe();
    for reader in [&b, &d] {
        pair(&a, reader).await;
    }

    let source = Scratch::new();
    write_files(source.path(), &first());
    let site = create_sealed(&a);
    assert_eq!(a.publish(NAME, source.path()).await, 1);
    for reader in [&b, &d] {
        // A key without the files is of no use, and the person is told.
        assert!(!share(&a, reader).can_fetch);
        a.allow(reader, &[Ability::BlobFetch], None);
        assert!(share(&a, reader).can_fetch);
    }
    until("the reader is told of the site", || {
        !events.named("sealed_offered").is_empty()
    })
    .await;
    for reader in [&b, &d] {
        assert_eq!(reader.fetch(site, None).await, 1);
        reads(reader, site, 1).await;
        assert!(opened(reader, site).await == first());
    }
    d.stop().await;

    // Nothing happens before the person has read what the reader keeps.
    let refused = unshare(&a, &b, false).expect_err("not confirmed");
    assert_eq!(refused.code, ShellCode::NotConfirmed.as_str());
    assert!(refused.message.contains("everything it has fetched"));
    let before = sealed_status(&a, site).publishing.expect("published here");
    assert_eq!(before.readers.len(), 2);
    assert!(!before.rotation_due);
    let done = unshare(&a, &b, true).expect("taken away");
    assert!(refused.message.starts_with(&done.consequences));
    let after = sealed_status(&a, site).publishing.expect("published here");
    assert_eq!(after.readers.len(), 1);
    assert!(after.rotation_due);
    let unknown = unshare(&a, &b, true).expect_err("no reader");
    assert_eq!(unknown.code, NetworkCode::PeerUnknown.as_str());

    let second = changed("the second letter, written anew");
    write_files(source.path(), &second);
    assert_eq!(a.publish(NAME, source.path()).await, 2);
    assert_eq!(sealed_status(&a, site).epoch, Some(2));
    until("the reader misses the key", || {
        !events.named("sealed_key_missing").is_empty()
    })
    .await;
    assert_eq!(readable(&b, site), Some(1));
    assert!(opened(&b, site).await == first());
    assert_eq!(epochs_of(&b), [1]);

    // The new version on a disk does not take the place of the old one either.
    let disk = Scratch::new();
    let package = disk.path().join("package");
    let package = package.to_str().expect("UTF-8").to_owned();
    let export: Operation = a
        .call(&Call::SiteExport(SiteExport {
            site: NAME.to_owned(),
            directory: package.clone(),
        }))
        .expect("begun");
    assert_eq!(a.done(&export).await, 2);
    let import: Operation = b
        .call(&Call::SiteImport(SiteImport {
            directory: package,
            replace_readable: false,
        }))
        .expect("begun");
    until("the import has ended", || {
        b.operation(import.id).state != Progress::Running
    })
    .await;
    let code = b.operation(import.id).code;
    assert_eq!(code.as_deref(), Some(NetworkCode::SealKeyMissing.as_str()));
    assert_eq!(readable(&b, site), Some(1));

    // The other reader was away meanwhile. It starts again without anybody to
    // ask, and reads what it has.
    a.stop().await;
    d.start().await;
    assert_eq!(readable(&d, site), Some(1));
    assert!(opened(&d, site).await == first());

    // The publisher comes back with its keys, its epoch and its readers.
    a.start().await;
    assert_eq!(readable(&a, site), Some(2));
    let third = changed("a third text");
    write_files(source.path(), &third);
    assert_eq!(a.publish(NAME, source.path()).await, 3);
    let status = sealed_status(&a, site);
    assert_eq!(status.epoch, Some(2));
    assert_eq!(status.publishing.expect("published here").readers.len(), 1);
    reads(&d, site, 3).await;
    assert!(opened(&d, site).await == third);

    // A new epoch at once, and then other keys for everything.
    let rotated: SiteRotated = a
        .call(&Call::SiteRotate(SiteName {
            site: NAME.to_owned(),
        }))
        .expect("published");
    assert_eq!((rotated.version, rotated.epoch), (4, 3));
    reads(&d, site, 4).await;
    let kept: Vec<PathBuf> = blobs(&a);
    let reseal = |confirm: bool| {
        a.call::<Operation>(&Call::SiteReseal(SiteReseal {
            site: NAME.to_owned(),
            directory: None,
            confirm,
        }))
    };
    let refused = reseal(false).expect_err("not confirmed");
    assert_eq!(refused.code, ShellCode::NotConfirmed.as_str());
    let operation = reseal(true).expect("begun");
    assert_eq!(a.done(&operation).await, 5);
    assert_eq!(sealed_status(&a, site).epoch, Some(4));
    reads(&d, site, 5).await;
    assert!(opened(&d, site).await == third);
    until("nothing of the version before is left", || {
        let now = blobs(&a);
        kept.iter().all(|blob| !now.contains(blob))
    })
    .await;
    assert_eq!(readable(&b, site), Some(1));

    // Unless the person gives it the key by hand.
    let key = read_key(&a);
    assert_eq!(key.epoch, 4);
    let take = |text: String| b.call::<ReadKeyTaken>(&Call::SiteReadKeyTake(TakeReadKey { text }));
    let mut wrong = key.text.clone();
    let last = wrong.pop().expect("not empty");
    wrong.push(if last == '0' { '1' } else { '0' });
    let refused = take(wrong.clone()).expect_err("mistyped");
    assert_eq!(refused.code, NetworkCode::SealKeyWrong.as_str());
    assert!(!refused.message.contains(&wrong));
    until("the reader knows the newest version", || {
        let missing = events.named("sealed_key_missing");
        missing.iter().any(|data| data["version"] == 5)
    })
    .await;
    let printed_key = ["site", "read-key", "take", "--json"];
    let taken = printed_for(&b, &printed_key, &key.text);
    let taken: ReadKeyTaken = serde_json::from_str(&taken).expect("the result");
    assert_eq!((taken.site, taken.epoch), (site, 4));
    reads(&b, site, 5).await;
    assert!(opened(&b, site).await == third);
    let log = log_of(&b);
    assert!(log.contains("sealed_key_arrived"));
    assert!(!log.contains(&key.text) && !log.contains(&wrong));

    // Who gives up the copy loses the key with it, and is told so first.
    let unpin = Call::SiteUnpin(SiteUnpin {
        site: site.to_string(),
        confirm: false,
    });
    let refused = b.call::<Nothing>(&unpin).expect_err("not confirmed");
    assert_eq!(refused.code, ShellCode::NotConfirmed.as_str());
    assert!(refused.message.contains("read keys are deleted"));
    assert_eq!(readable(&b, site), Some(5));
    assert_eq!(epochs_of(&b), [4]);
    printed(&b, &["site", "unpin", &site.to_string(), "--yes"]);
    assert_eq!(readable(&b, site), None);
    assert!(epochs_of(&b).is_empty());
    until("the copy is deleted", || blobs(&b).is_empty()).await;
}

/// T20 by identifier. By name it is in `names.rs`, where there is a ledger.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_gateway_does_not_serve_a_sealed_site() {
    let mut a = watched(1, &taking_part());
    a.config.gateway = "127.0.0.1:0".parse().ok();
    a.start().await;
    let source = Scratch::new();
    fs::write(source.path().join("index.html"), "<p>a page").expect("written");
    let sealed = create_sealed(&a);
    a.publish(NAME, source.path()).await;
    let open = a.create_site("open");
    a.publish("open", source.path()).await;

    assert_eq!(a.browse(open, "/").await.body, b"<p>a page");
    assert!(!log_of(&a).contains(NetworkCode::SealGatewayClosed.as_str()));
    // A browser is told the same as about a site that is not here at all.
    let absent = tur_network::SiteSecret::from_seed([99; 32]).site_id();
    let absent = a.browse(absent, "/").await;
    assert_eq!(absent.status, 404);
    for path in ["/", "/index.html", "/nothing"] {
        let page = a.browse(sealed, path).await;
        assert_eq!(page.status, 404);
        assert_eq!(page.head, absent.head);
        assert_eq!(page.body, absent.body);
    }
    assert_eq!(a.browse(open, "/").await.status, 200);
    // The log says why, and not for every request.
    let log = log_of(&a);
    let told: Vec<&str> = log
        .lines()
        .filter(|line| line.contains(NetworkCode::SealGatewayClosed.as_str()))
        .collect();
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].contains("gateway_refused") && told[0].contains(&sealed.to_string()));
}

/// The first duty of a publisher: no version without its key on the disk.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_is_sealed_while_the_key_cannot_be_written() {
    let mut a = TestNode::started(1).await;
    let source = Scratch::new();
    write_files(source.path(), &first());
    let site = create_sealed(&a);
    // A directory cannot be replaced by a file, whoever tries.
    let keys = a.directory().join(StateFile::SealedKeys.as_str());
    fs::create_dir(&keys).expect("created");
    // The second time the node has the key in memory already.
    for _ in 0..2 {
        let failure = try_publish(&a, source.path()).expect_err("refused");
        assert_eq!(failure.code, NetworkCode::StateUnwritable.as_str());
        assert!(failure.message.contains("nothing was published"));
        assert!(blobs(&a).is_empty());
        assert_eq!(a.version_of(site), None);
    }
    let unsaved = a.status().unsaved;
    assert_eq!(unsaved, [StateFile::SealedKeys.as_str()]);

    fs::remove_dir(&keys).expect("removed");
    assert_eq!(a.publish(NAME, source.path()).await, 1);
    a.stop().await;
    a.start().await;
    assert!(opened(&a, site).await == first());
}

/// The second duty: what is meant to be sealed is never published open, even if
/// the file that says so is lost.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_site_stays_sealed_when_the_list_of_sealed_sites_is_lost() {
    let mut a = TestNode::started(1).await;
    let source = Scratch::new();
    write_files(source.path(), &first());
    let site = create_sealed(&a);
    let notes: SiteCreated = a
        .call(&Call::SiteCreate(SiteCreate {
            name: "notes".to_owned(),
            title: Some("Notes".to_owned()),
            sealed: true,
        }))
        .expect("created");
    a.stop().await;
    // Of the second site only its key is left that says so.
    let mark = tur_networkd::sealed::mark_path(a.directory(), &notes.site);
    fs::remove_file(&mark).expect("removed");
    let list = a.directory().join(StateFile::SealedSites.as_str());
    fs::remove_file(&list).expect("removed");

    a.start().await;
    let mark = tur_networkd::sealed::mark_path(a.directory(), &site);
    let text = fs::read(&mark).expect("read");
    // Whoever cannot read the mark does not guess.
    fs::write(&mark, "damaged").expect("written");
    let refused = try_publish(&a, source.path()).expect_err("refused");
    assert_eq!(refused.code, NetworkCode::StateInvalid.as_str());
    assert!(blobs(&a).is_empty());
    fs::write(&mark, text).expect("written");

    assert_eq!(a.publish(NAME, source.path()).await, 1);
    let state = state_of(&a);
    let (record, _) = state.sites.newest(&site).expect("a version");
    assert!(record.sealed.is_some() && record.title.is_empty());

    assert!(a.site(notes.site).expect("known").site.sealed);
    let publish = |title: Option<String>| {
        a.call::<Operation>(&Call::SitePublish(SitePublish {
            site: "notes".to_owned(),
            directory: source.path().to_str().expect("UTF-8").to_owned(),
            title,
        }))
    };
    // Its title was in the mark, and is not made up.
    let refused = publish(None).expect_err("refused");
    assert_eq!(refused.code, ShellCode::RequestInvalid.as_str());
    let operation = publish(Some("Notes".to_owned())).expect("begun");
    assert_eq!(a.done(&operation).await, 1);
    let state = state_of(&a);
    let (record, _) = state.sites.newest(&notes.site).expect("a version");
    assert!(record.sealed.is_some() && record.title.is_empty());
    assert_eq!(a.site(notes.site).expect("known").site.title, "Notes");
    for blob in blobs(&a) {
        let bytes = fs::read(blob).expect("read");
        assert!(!contains(&bytes, b"private letter"));
    }
    let status = a.site(site).expect("known");
    assert!(status.site.sealed && status.site.own);
    assert_eq!(status.site.title, TITLE);
    assert!(opened(&a, site).await == first());
}
