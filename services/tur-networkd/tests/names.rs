// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The ledger of names between whole daemons over 127.0.0.1: four witnesses,
//! and followers that dial them.
//!
//! Epochs are short here, and an operation needs a few of them to become final.
//! Everything that waits has a limit and says what it waited for. How many of
//! these tests run at once is limited, because each has up to seven daemons
//! that write to the disk several times in each epoch.

mod support;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iroh::endpoint::{Connection, ConnectionError, presets};
use iroh::{Endpoint, EndpointAddr, PublicKey, SecretKey};
use tokio::sync::{Semaphore, SemaphorePermit};
use tokio::time::{sleep, timeout};
use tur_names::block::GenesisBody;
use tur_names::op::{Permission, TargetChoice, commitment};
use tur_names::owner::write_new_owner_key;
use tur_names::record::Change;
use tur_names::snapshot::Snapshot;
use tur_names::wire::{Message, PROTOCOL, encode};
use tur_names::witness::SILENT_EPOCHS;
use tur_names::{
    Action, BlockId, Genesis, Name, NamesCode, OpId, Operation, OwnerKey, OwnerSecret, OwnerSpec,
    Salt, SignedOperation, Target,
};
use tur_network::record::Ability;
use tur_network::{NetworkCode, NodeSecret, SiteId};
use tur_networkd::config::NamesConfig;
use tur_networkd::control::{Call, Nothing, SiteCreate, SiteCreated};
use tur_networkd::control_names::{
    AddContact, AskHistory, AskOffers, AskOperation, ContactList, Decision, NameHistory, NameOnly,
    NamesStatus, Offers, RemoveContact, Resolved, Shown, SiteHere, Submission, SubmitName,
    TrackedList, WitnessRole, silence, states,
};
use tur_networkd::log::now_ms;
use tur_networkd::names::init_witness;
use tur_networkd::names::link::{CloseCode, GUEST_FRAME, frame};
use tur_networkd::{Failure, ShellCode};

use support::{PATIENCE, Scratch, TestNode, pair, taking_part, until};

/// The length of an epoch, in milliseconds. A slow machine has to write to the
/// disk and check signatures for four witnesses within it.
const EPOCH_MS: u64 = 400;

const DAY_MS: u64 = 86_400_000;

/// How long an operation may take to become final.
const FINAL: Duration = Duration::from_secs(40);

/// The name in the owner's brief. No real ledger should offer `.ai`.
const NAME: &str = "mycompany.ai";

/// How many of these tests run at once.
static PLACES: Semaphore = Semaphore::const_new(2);

async fn place() -> SemaphorePermit<'static> {
    PLACES.acquire().await.expect("never closed")
}

/// A person who owns names.
fn person(number: u8) -> OwnerSecret {
    OwnerSecret::from_seed([number; 32])
}

fn alice() -> OwnerSecret {
    person(101)
}

fn bob() -> OwnerSecret {
    person(102)
}

fn administrator() -> OwnerSecret {
    person(103)
}

fn single(secret: &OwnerSecret) -> OwnerSpec {
    OwnerSpec::single(secret.key())
}

/// A ledger with its genesis document in a file, and the witnesses that run.
struct Ledger {
    genesis: Genesis,
    scratch: Scratch,
    witnesses: Vec<TestNode>,
    /// The addresses of the witnesses that were started.
    contacts: Vec<String>,
}

impl Ledger {
    /// A ledger of four witnesses, of which the first `running` are started.
    async fn with(running: usize) -> Ledger {
        let ids = (0..4).map(|index| NodeSecret::from_seed([21 + index; 32]).node_id());
        let genesis = Genesis::create(GenesisBody {
            note: "a test".to_owned(),
            witnesses: ids.collect(),
            epoch_ms: EPOCH_MS,
            open_suffixes: vec!["ai".to_owned(), "tur.alt".to_owned()],
            max_ops: 16,
            max_registrations_per_key_per_day: 16,
            min_recovery_delay_ms: DAY_MS,
            min_commit_age_ms: EPOCH_MS,
            max_commit_age_ms: DAY_MS,
            name_lifetime_ms: 365 * DAY_MS,
            grace_ms: 30 * DAY_MS,
        })
        .expect("a genesis document");
        let scratch = Scratch::new();
        std::fs::write(scratch.path().join("genesis.json"), genesis.text()).expect("written");
        let mut ledger = Ledger {
            genesis,
            scratch,
            witnesses: Vec::new(),
            contacts: Vec::new(),
        };
        for _ in 0..running {
            ledger.start_witness().await;
        }
        ledger
    }

    fn config(&self) -> NamesConfig {
        NamesConfig::new(self.scratch.path().join("genesis.json"))
    }

    /// Starts the next witness and tells every witness where it is. It has
    /// never voted, and that is said as a person says it.
    async fn start_witness(&mut self) {
        let number = 21 + u8::try_from(self.witnesses.len()).expect("a few");
        let mut node = TestNode::new(number, &taking_part());
        let mut names = self.config();
        names.witness = true;
        names.contacts = self.contacts.clone();
        init_witness(node.directory(), &names.ledger).expect("made ready");
        node.config.names = Some(names);
        node.start().await;
        let address = node.keep_address();
        let contact = format!("{}@{}", node.id, address);
        self.witnesses.push(node);
        for witness in self.witnesses.iter().filter(|node| node.is_running()) {
            add_contact(witness, &contact);
        }
        self.contacts.push(contact);
    }

    /// A node that follows the ledger and serves browsers.
    async fn follower(&self, number: u8) -> TestNode {
        self.follower_with(number, 600).await
    }

    async fn follower_with(&self, number: u8, max_stale: u64) -> TestNode {
        let mut node = TestNode::new(number, &taking_part());
        node.config.gateway = "127.0.0.1:0".parse().ok();
        let mut names = self.config();
        names.contacts = self.contacts.clone();
        names.max_stale = max_stale;
        node.config.names = Some(names);
        node.start().await;
        node
    }

    /// Makes and signs an operation as the command line does, from what a node
    /// says about the name.
    fn sign(
        &self,
        node: &TestNode,
        name: Option<&str>,
        action: Action,
        signer: &OwnerSecret,
    ) -> SignedOperation {
        let next = name.and_then(|name| show(node, name).next);
        let (epoch, version) = next.map_or((0, 0), |next| (next.epoch, next.version));
        // An answer to an offer states no version.
        let version = if matches!(action, Action::TransferAccept { .. }) {
            0
        } else {
            version
        };
        let operation = Operation {
            ledger: self.genesis.ledger(),
            name: name.map(|name| Name::parse(name).expect("a name")),
            epoch,
            version,
            valid_until: now_ms() + 600_000,
            action,
        };
        SignedOperation::sign(&operation, &[signer]).expect("signed")
    }

    /// Announces and registers a name through a node. Both operations are
    /// handed in at once: the node keeps the second until it may be seen.
    async fn register(&self, node: &TestNode, name: &str, owner: &OwnerSecret) {
        let salt = Salt::from_bytes([7; 32]);
        let owner_spec = single(owner);
        let parsed = Name::parse(name).expect("a name");
        let announced = Action::RegisterCommit {
            commitment: commitment(&self.genesis.ledger(), &parsed, &owner_spec, &salt),
        };
        let registration = Action::Register {
            owner: owner_spec,
            target: None,
            salt,
        };
        let announced = self.sign(node, None, announced, owner);
        let registration = self.sign(node, Some(name), registration, owner);
        let first = submit(node, &announced);
        assert_eq!(first.state, states::PENDING);
        let second = submit(node, &registration);
        assert_eq!(second.state, states::HELD);
        assert!(first.saved && second.saved);
        assert_eq!(tracked(node).len(), 2);
        recorded(node, first.operation).await;
        recorded(node, second.operation).await;
    }

    /// Does something with a name and waits until it is recorded.
    async fn done(
        &self,
        node: &TestNode,
        name: &str,
        action: Action,
        signer: &OwnerSecret,
    ) -> OpId {
        let operation = self.sign(node, Some(name), action, signer);
        let id = submit(node, &operation).operation;
        recorded(node, id).await;
        id
    }
}

fn add_contact(node: &TestNode, contact: &str) {
    let list: ContactList = node
        .call(&Call::NamesContactAdd(AddContact {
            contact: contact.to_owned(),
        }))
        .expect("added");
    assert!(list.contacts.iter().any(|known| known == contact));
}

fn status(node: &TestNode) -> NamesStatus {
    node.call(&Call::NamesStatus(Nothing {}))
        .expect("the status")
}

fn show(node: &TestNode, name: &str) -> Shown {
    let name = name.to_owned();
    node.call(&Call::NamesShow(NameOnly { name }))
        .expect("shown")
}

fn resolve(node: &TestNode, name: &str) -> Resolved {
    let name = name.to_owned();
    node.call(&Call::NamesResolve(NameOnly { name }))
        .expect("resolved")
}

fn history(node: &TestNode, name: &str) -> NameHistory {
    node.call(&Call::NamesHistory(AskHistory {
        name: name.to_owned(),
        skip: 0,
        limit: None,
    }))
    .expect("the history")
}

fn tracked(node: &TestNode) -> Vec<Submission> {
    let list: TrackedList = node
        .call(&Call::NamesTracked(Nothing {}))
        .expect("the operations");
    list.operations
}

fn submit(node: &TestNode, operation: &SignedOperation) -> Submission {
    let operation = serde_json::to_string_pretty(operation).expect("JSON");
    let decision: Decision = node
        .call(&Call::NamesSubmit(SubmitName { operation }))
        .expect("taken");
    decision.submission
}

fn ask_operation(node: &TestNode, id: OpId) -> Result<Submission, Failure> {
    let operation = id.to_string();
    node.call::<Decision>(&Call::NamesWait(AskOperation { operation }))
        .map(|decision| decision.submission)
}

fn is_open(submission: &Submission) -> bool {
    submission.state == states::HELD || submission.state == states::PENDING
}

/// Waits until an operation is recorded.
async fn recorded(node: &TestNode, id: OpId) {
    let start = Instant::now();
    loop {
        let submission = ask_operation(node, id).expect("known");
        if submission.state == states::FINAL {
            return;
        }
        assert!(is_open(&submission), "refused: {submission:?}");
        assert!(
            start.elapsed() < FINAL,
            "not final in time: {submission:?}; {:?}",
            status(node)
        );
        sleep(Duration::from_millis(50)).await;
    }
}

/// Hands in an operation that has to be refused, and returns the code.
async fn refused(node: &TestNode, operation: &SignedOperation) -> Option<NamesCode> {
    let id = submit(node, operation).operation;
    until("the operation is decided", || {
        !is_open(&ask_operation(node, id).expect("known"))
    })
    .await;
    let submission = ask_operation(node, id).expect("known");
    assert_eq!(submission.state, states::REFUSED, "{submission:?}");
    submission.code
}

fn owner_of(node: &TestNode, name: &str) -> Option<(OwnerKey, u64)> {
    let shown = show(node, name);
    let key = shown.owner?.keys.first()?.key;
    Some((key, shown.record?.epoch))
}

/// Waits until every node says that this person owns the name in this epoch.
async fn all_say(nodes: &[&TestNode], name: &str, owner: &OwnerSecret, epoch: u64) {
    for node in nodes {
        until("the node knows the owner", || {
            owner_of(node, name) == Some((owner.key(), epoch))
        })
        .await;
    }
}

fn shows(site: SiteId) -> Action {
    Action::SetTarget {
        target: Some(Target::newest(site)),
    }
}

/// Publishes a site of one page.
async fn publish(node: &TestNode, text: &str) -> SiteId {
    let source = Scratch::new();
    std::fs::write(source.path().join("index.html"), text).expect("written");
    let site = node.create_site("home");
    node.publish("home", source.path()).await;
    site
}

/// Waits until a browser gets this page under a name.
async fn read_by_name(node: &TestNode, name: &str, text: &str) {
    let start = Instant::now();
    loop {
        let page = node.browse_name(name, "/").await;
        if page.status == 200 && page.body == text.as_bytes() {
            return;
        }
        assert!(
            start.elapsed() < PATIENCE,
            "the name does not show the site: {} {}",
            page.head,
            String::from_utf8_lossy(&page.body)
        );
        sleep(Duration::from_millis(50)).await;
    }
}

/// The whole story with so many of the four witnesses.
async fn demonstrate(running: usize) {
    let ledger = Ledger::with(running).await;
    let hers = ledger.follower(11).await;
    let his = ledger.follower(12).await;
    let reader = ledger.follower(13).await;
    let nodes = [&hers, &his, &reader];
    for seller in [&hers, &his] {
        pair(seller, &reader).await;
        seller.allow(&reader, &[Ability::BlobFetch], None);
    }

    // Alice registers the name through her node and lets it show her site.
    let her_site = publish(&hers, "<p>from Alice").await;
    ledger.register(&hers, NAME, &alice()).await;
    ledger.done(&hers, NAME, shows(her_site), &alice()).await;
    all_say(&nodes, NAME, &alice(), 1).await;
    until("the reader knows the target", || {
        resolve(&reader, NAME).target == Some(Target::newest(her_site))
    })
    .await;
    // It knows what the name shows and does not have it.
    let page = reader.browse_name(NAME, "/").await;
    assert_eq!(page.status, 404);
    let text = String::from_utf8_lossy(&page.body).into_owned();
    assert!(
        text.contains(ShellCode::NamesSiteMissing.as_str()),
        "{text}"
    );
    assert!(text.contains(&her_site.to_string()), "{text}");
    reader.fetch(her_site, Some(&hers)).await;
    read_by_name(&reader, NAME, "<p>from Alice").await;
    let page = reader.browse_name(NAME, "/").await;
    assert_eq!(page.header("TUR-Name"), Some(NAME));
    assert_eq!(page.header("TUR-Site"), Some(her_site.to_string().as_str()));
    assert_eq!(page.header("TUR-Name-Epoch"), Some("1"));
    assert!(page.header("TUR-Names-Verified-As-Of").is_some());

    // An administrator, and two operations that are signed now and kept.
    let appointed = Action::SetAdmin {
        key: administrator().key(),
        permissions: vec![Permission::Target],
        until: now_ms() + DAY_MS,
    };
    ledger.done(&hers, NAME, appointed, &alice()).await;
    let kept = [alice(), administrator()].map(|signer| {
        ledger.sign(
            &hers,
            Some(NAME),
            Action::SetTarget { target: None },
            &signer,
        )
    });

    // Alice offers the name to Bob. Nothing has changed yet.
    let offered = Action::TransferStart {
        to: single(&bob()),
        keep_target: true,
        expires_at: now_ms() + DAY_MS,
        note_hash: None,
    };
    let start = ledger.done(&hers, NAME, offered, &alice()).await;
    let ask_offers = Call::NamesOffers(AskOffers {
        key: bob().key().to_string(),
    });
    let offers = || -> Offers { his.call(&ask_offers).expect("the offers") };
    until("Bob's node shows the offer", || offers().offers.len() == 1).await;
    let offer = offers().offers.remove(0);
    assert_eq!((offer.name.as_str(), offer.transfer), (NAME, start));
    assert_eq!(offer.from.keys[0].key, alice().key());
    assert_eq!(offer.to.keys[0].key, bob().key());
    assert_eq!(offer.to.keys[0].fingerprint, bob().key().fingerprint());
    assert_eq!(offer.to.keys[0].spoken, bob().key().spoken());
    assert!(offer.keep_target);
    assert_eq!(offer.target, Some(Target::newest(her_site)));
    assert_eq!(offer.below.included_count, 0);
    assert_eq!(offer.below.not_included_count, 0);
    for node in nodes {
        assert_eq!(owner_of(node, NAME), Some((alice().key(), 1)));
    }

    // Bob accepts, and every node says so.
    let accepted = Action::TransferAccept {
        transfer: start,
        target: TargetChoice::Keep,
    };
    ledger.done(&his, NAME, accepted, &bob()).await;
    all_say(&nodes, NAME, &bob(), 2).await;

    // What Alice and her administrator signed before is void, and so is what
    // they sign now.
    for operation in &kept {
        let code = refused(&hers, operation).await;
        assert_eq!(code, Some(NamesCode::OpWrongEpoch));
    }
    for signer in [alice(), administrator()] {
        let clear = Action::SetTarget { target: None };
        let operation = ledger.sign(&hers, Some(NAME), clear, &signer);
        let code = refused(&hers, &operation).await;
        assert_eq!(code, Some(NamesCode::NotAuthorised));
    }
    // The site stays until Bob changes it.
    read_by_name(&reader, NAME, "<p>from Alice").await;
    let page = reader.browse_name(NAME, "/").await;
    assert_eq!(page.header("TUR-Name-Epoch"), Some("2"));

    let his_site = publish(&his, "<p>from Bob").await;
    reader.fetch(his_site, Some(&his)).await;
    ledger.done(&his, NAME, shows(his_site), &bob()).await;
    read_by_name(&reader, NAME, "<p>from Bob").await;

    // Everybody reads the same history.
    until("everybody has the last step", || {
        nodes.iter().all(|node| history(node, NAME).count == 6)
    })
    .await;
    let steps = history(&hers, NAME).entries;
    for node in nodes {
        assert_eq!(history(node, NAME).entries, steps);
    }
    assert!(matches!(steps[0].change, Change::Registered { .. }));
    assert!(matches!(steps[1].change, Change::TargetSet { .. }));
    assert!(matches!(steps[2].change, Change::AdminSet { .. }));
    assert!(matches!(steps[3].change, Change::TransferStarted { .. }));
    assert!(matches!(steps[4].change, Change::Transferred { .. }));
    assert!(matches!(steps[5].change, Change::TargetSet { .. }));
    assert_eq!(steps[3].operation, start);
    assert_eq!(steps[4].signers, vec![bob().key()]);
    for witness in &ledger.witnesses {
        let role = status(witness).witness.expect("a witness");
        assert!(role.running);
        assert_eq!(role.evidence, 0);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_demonstration_of_the_brief() {
    let _place = place().await;
    demonstrate(4).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_demonstration_with_one_witness_that_is_never_there() {
    let _place = place().await;
    demonstrate(3).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn with_two_of_four_witnesses_nothing_becomes_final_and_nothing_wrong() {
    let _place = place().await;
    let mut ledger = Ledger::with(2).await;
    let node = ledger.follower(11).await;
    let announced = Action::RegisterCommit {
        commitment: commitment(
            &ledger.genesis.ledger(),
            &Name::parse(NAME).expect("a name"),
            &single(&alice()),
            &Salt::from_bytes([7; 32]),
        ),
    };
    let operation = ledger.sign(&node, None, announced, &alice());
    let id = submit(&node, &operation).operation;
    until("both witnesses are connected", || {
        let witnesses = status(&node).witnesses;
        witnesses.iter().filter(|one| one.connected).count() == 2
    })
    .await;
    sleep(Duration::from_millis(EPOCH_MS * 12)).await;
    let submission = ask_operation(&node, id).expect("known");
    assert_eq!(submission.state, states::PENDING);
    for one in ledger.witnesses.iter().chain([&node]) {
        let fresh = status(one).freshness;
        assert_eq!(fresh.height, 0);
        assert_eq!(fresh.verified_as_of, None);
        assert_eq!(fresh.standing, "unconfirmed");
    }

    ledger.start_witness().await;
    add_contact(&node, &ledger.contacts[2]);
    recorded(&node, id).await;
    until("a quorum confirms it", || {
        status(&node).freshness.standing == "current"
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_follower_that_restarts_knows_what_it_knew() {
    let _place = place().await;
    let ledger = Ledger::with(4).await;
    let hers = ledger.follower(11).await;
    let mut other = ledger.follower(12).await;
    ledger.register(&hers, NAME, &alice()).await;
    all_say(&[&other], NAME, &alice(), 1).await;
    let steps = history(&other, NAME).entries;

    // It is started again without the address of any witness, so what it says
    // comes from its disk.
    for witness in &ledger.witnesses {
        let node = witness.id.to_string();
        let _: ContactList = other
            .call(&Call::NamesContactRemove(RemoveContact { node }))
            .expect("removed");
    }
    other.stop().await;
    let site = publish(&hers, "<p>later").await;
    ledger.done(&hers, NAME, shows(site), &alice()).await;
    if let Some(names) = &mut other.config.names {
        names.contacts.clear();
    }
    other.start().await;
    assert_eq!(owner_of(&other, NAME), Some((alice().key(), 1)));
    assert_eq!(history(&other, NAME).entries, steps);
    let found = resolve(&other, NAME);
    assert_eq!(found.target, None);
    assert_eq!(found.freshness.verified_as_of, None);
    assert_eq!(found.freshness.standing, "unconfirmed");
    // And a browser is not told anything that nobody confirmed.
    let page = other.browse_name(NAME, "/").await;
    assert_eq!(page.status, 503);

    for contact in &ledger.contacts {
        add_contact(&other, contact);
    }
    until("it caught up", || {
        let found = resolve(&other, NAME);
        found.target == Some(Target::newest(site)) && found.freshness.standing == "current"
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_witness_that_restarts_votes_no_second_time() {
    let _place = place().await;
    let mut ledger = Ledger::with(4).await;
    let node = ledger.follower(11).await;
    ledger.register(&node, NAME, &alice()).await;
    let role = |ledger: &Ledger, index: usize| {
        status(&ledger.witnesses[index]).witness.expect("a witness")
    };
    for round in 0..3u8 {
        let before = role(&ledger, 0).last_epoch;
        let site = NodeSecret::from_seed([round; 32]);
        // Not a site that exists. Nothing here reads it.
        let site = SiteId::from_bytes(*site.node_id().as_bytes());
        let operation = ledger.sign(&node, Some(NAME), shows(site), &alice());
        let id = submit(&node, &operation).operation;
        // Another moment of an epoch in each round.
        sleep(Duration::from_millis(EPOCH_MS + 130 * u64::from(round))).await;
        ledger.witnesses[0].stop().await;
        ledger.witnesses[0].start().await;
        assert!(role(&ledger, 0).last_epoch >= before);
        recorded(&node, id).await;
    }
    until("it has everything again", || {
        let height = status(&node).freshness.height;
        status(&ledger.witnesses[0]).freshness.height >= height
    })
    .await;
    // Two votes in one epoch would have been noticed by all others.
    for index in 0..4 {
        let role = role(&ledger, index);
        assert!(role.running, "{role:?}");
        assert_eq!(role.evidence, 0);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_node_that_is_cut_off_says_so() {
    let _place = place().await;
    let mut ledger = Ledger::with(4).await;
    let reader = ledger.follower_with(13, 4).await;
    let site = publish(&reader, "<p>here").await;
    ledger.register(&reader, NAME, &alice()).await;
    ledger.done(&reader, NAME, shows(site), &alice()).await;
    read_by_name(&reader, NAME, "<p>here").await;

    for witness in &mut ledger.witnesses {
        witness.stop().await;
    }
    // What was on its way when they stopped has arrived after this.
    sleep(Duration::from_millis(EPOCH_MS)).await;
    let last = resolve(&reader, NAME).freshness.verified_as_of;
    assert!(last.is_some());
    let start = Instant::now();
    loop {
        let page = reader.browse_name(NAME, "/").await;
        if page.status == 503 {
            let text = String::from_utf8_lossy(&page.body).into_owned();
            assert!(text.contains(ShellCode::NamesStale.as_str()), "{text}");
            assert!(!text.contains("<p>here"), "{text}");
            break;
        }
        assert_eq!(page.status, 200);
        assert!(start.elapsed() < PATIENCE, "still served");
        sleep(Duration::from_millis(100)).await;
    }
    // It still says what it knows, and as of when.
    let found = resolve(&reader, NAME);
    assert_eq!(found.target, Some(Target::newest(site)));
    assert_eq!(found.freshness.verified_as_of, last);
    // The site itself is served under its own name as before.
    assert_eq!(reader.browse(site, "/").await.status, 200);
}

/// By identifier this is tested in `sealed.rs`.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_name_does_not_open_a_sealed_site_for_browsers() {
    let _place = place().await;
    let ledger = Ledger::with(3).await;
    let mut node = ledger.follower(13).await;
    node.stop().await;
    let log: &'static Mutex<String> = Box::leak(Box::default());
    node.config.testing.log = Some(log);
    node.start().await;

    let open = publish(&node, "<p>open").await;
    let source = Scratch::new();
    std::fs::write(source.path().join("index.html"), "<p>sealed").expect("written");
    let sealed: SiteCreated = node
        .call(&Call::SiteCreate(SiteCreate {
            name: "diary".to_owned(),
            title: None,
            sealed: true,
        }))
        .expect("created");
    node.publish("diary", source.path()).await;

    ledger.register(&node, NAME, &alice()).await;
    ledger.done(&node, NAME, shows(open), &alice()).await;
    read_by_name(&node, NAME, "<p>open").await;
    let code = NetworkCode::SealGatewayClosed.as_str();
    assert!(!log.lock().expect("not poisoned").contains(code));

    ledger.done(&node, NAME, shows(sealed.site), &alice()).await;
    until("the name shows the sealed site", || {
        resolve(&node, NAME).target == Some(Target::newest(sealed.site))
    })
    .await;
    let page = node.browse_name(NAME, "/").await;
    assert_eq!(page.status, 404);
    // The words for a site that is not here. Only the log says more.
    let text = String::from_utf8_lossy(&page.body).into_owned();
    assert!(
        text.contains(ShellCode::NamesSiteMissing.as_str()),
        "{text}"
    );
    assert!(!text.contains(code), "{text}");
    assert!(log.lock().expect("not poisoned").contains(code));
    assert_eq!(node.browse(open, "/").await.body, b"<p>open");
}

/// A program that is no node of anybody, and dials with any protocol.
async fn stranger(number: u8) -> Endpoint {
    Endpoint::builder(presets::Minimal)
        .secret_key(SecretKey::from_bytes(&[number; 32]))
        .clear_ip_transports()
        .bind_addr("127.0.0.1:0")
        .expect("an address")
        .bind()
        .await
        .expect("bound")
}

async fn dial(endpoint: &Endpoint, node: &TestNode) -> Option<Connection> {
    let mut address = EndpointAddr::new(PublicKey::from_bytes(node.id.as_bytes()).expect("a key"));
    for listening in node.status().listening {
        address = address.with_ip_addr(listening.parse().expect("an address"));
    }
    timeout(PATIENCE, endpoint.connect(address, PROTOCOL.as_bytes()))
        .await
        .expect("an answer")
        .ok()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stranger_cannot_use_the_ledger_protocol_of_a_follower() {
    let _place = place().await;
    let ledger = Ledger::with(0).await;
    let follower = ledger.follower(11).await;
    let plain = TestNode::started(12).await;
    let endpoint = stranger(9).await;
    for node in [&follower, &plain] {
        assert!(dial(&endpoint, node).await.is_none());
    }
    let failure = plain
        .call::<NamesStatus>(&Call::NamesStatus(Nothing {}))
        .expect_err("there is no ledger");
    assert_eq!(failure.code, ShellCode::NamesOff.as_str());
    endpoint.close().await;
}

/// Sends these messages, reads and forgets what is answered, and returns the
/// code with which the witness closes the connection.
async fn closed_with(connection: &Connection, frames: Vec<Arc<Vec<u8>>>) -> u64 {
    let (mut send, mut recv) = connection.open_bi().await.expect("a stream");
    let writer = tokio::spawn(async move {
        for frame in frames {
            if send.write_all(&frame).await.is_err() {
                return None;
            }
        }
        // Kept, because the end of the stream would end the connection too.
        Some(send)
    });
    let reader = tokio::spawn(async move {
        let mut ignored = vec![0u8; 16 * 1024];
        while let Ok(Some(_)) = recv.read(&mut ignored).await {}
    });
    let end = timeout(PATIENCE, connection.closed())
        .await
        .expect("it is closed");
    let _ = writer.await;
    let _ = reader.await;
    let ConnectionError::ApplicationClosed(close) = end else {
        panic!("closed in another way: {end}");
    };
    close.error_code.into_inner()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_witness_closes_a_connection_that_floods_it() {
    let _place = place().await;
    let ledger = Ledger::with(1).await;
    let witness = &ledger.witnesses[0];
    let endpoint = stranger(9).await;

    // Far more questions than a minute allows.
    let question = Message::GetBlocks {
        after: 0,
        tip: BlockId::from_bytes([0; 32]),
    };
    let question = encode(ledger.genesis.ledger(), &question).expect("encodes");
    let question = frame(&question).expect("short enough");
    let connection = dial(&endpoint, witness).await.expect("connected");
    let code = closed_with(&connection, vec![question; 3_000]).await;
    assert_eq!(code, u64::from(CloseCode::Flooded.number()));

    // A message that is longer than a guest may send, and one that is none.
    for body in [vec![b' '; GUEST_FRAME + 1], b"nonsense".to_vec()] {
        let connection = dial(&endpoint, witness).await.expect("connected");
        let frames = vec![frame(&body).expect("short enough")];
        let code = closed_with(&connection, frames).await;
        assert_eq!(code, u64::from(CloseCode::Invalid.number()));
    }
    until("nobody is left", || {
        status(witness).witness.is_some_and(|role| role.guests == 0)
    })
    .await;
    assert!(status(witness).witness.expect("a witness").running);
    endpoint.close().await;
}

/// Runs the program of the daemon against a node, as a person would.
fn command(node: &TestNode, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tur-networkd"))
        .arg("--control")
        .arg(&node.config.control)
        .args(arguments)
        .output()
        .expect("it runs")
}

/// As [`command`], for one that has to succeed. Returns what it printed.
fn printed(node: &TestNode, arguments: &[&str]) -> String {
    let output = command(node, arguments);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{arguments:?}: {errors}");
    String::from_utf8(output.stdout).expect("text")
}

/// Runs the command line that makes and signs operations.
fn sign_offline(arguments: &[&str]) {
    let (mut out, mut errors) = (Vec::new(), Vec::new());
    let program = std::iter::once("tur-names");
    let all = program.chain(arguments.iter().copied());
    let status = tur_names::cli::run(all, &mut out, &mut errors);
    let errors = String::from_utf8_lossy(&errors);
    assert_eq!(status, 0, "{arguments:?}: {errors}");
}

fn text_of(path: &Path) -> &str {
    path.to_str().expect("UTF-8")
}

/// Exports the state of a node, as soon as the witnesses confirm it.
async fn export(node: &TestNode, file: &Path) {
    let arguments = ["names", "state", "export", text_of(file)];
    until("the state is exported", || {
        command(node, &arguments).status.success()
    })
    .await;
}

/// Hands in the operation in a file and waits until it is recorded.
async fn submit_file(node: &TestNode, file: &Path) {
    printed(node, &["names", "submit", text_of(file)]);
    let text = std::fs::read_to_string(file).expect("read");
    let operation: SignedOperation = serde_json::from_str(&text).expect("an operation");
    recorded(node, operation.id()).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_exported_state_is_all_the_offline_program_needs() {
    let _place = place().await;
    let ledger = Ledger::with(4).await;
    let hers = ledger.follower(11).await;
    let his = ledger.follower(12).await;
    ledger.register(&hers, NAME, &alice()).await;

    let work = Scratch::new();
    let file = |name: &str| work.path().join(name);
    let (her_key, his_key) = (file("alice.json"), file("bob.json"));
    write_new_owner_key(&her_key, [101; 32]).expect("written");
    write_new_owner_key(&his_key, [102; 32]).expect("written");

    // Neither of them types an epoch, a version or an identifier.
    let state = file("state.json");
    export(&hers, &state).await;
    let mode = std::fs::metadata(&state)
        .expect("there")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    let read = std::fs::read_to_string(&state).expect("read");
    let read = Snapshot::read(&read).expect("valid");
    assert_eq!(read.genesis, ledger.genesis);
    assert_eq!(read.state.records().count(), 1);
    let offer = file("offer.json");
    let to = bob().key().to_string();
    sign_offline(&[
        "op",
        "transfer-start",
        "--name",
        NAME,
        "--key",
        text_of(&her_key),
        "--state",
        text_of(&state),
        "--to",
        &to,
        "--out",
        text_of(&offer),
    ]);
    submit_file(&hers, &offer).await;

    until("his node has the offer", || {
        show(&his, NAME).offer.is_some()
    })
    .await;
    // A saved state is replaced by a newer one.
    export(&his, &state).await;
    let answer = file("answer.json");
    sign_offline(&[
        "op",
        "transfer-accept",
        "--name",
        NAME,
        "--key",
        text_of(&his_key),
        "--state",
        text_of(&state),
        "--out",
        text_of(&answer),
    ]);
    submit_file(&his, &answer).await;
    all_say(&[&hers, &his], NAME, &bob(), 2).await;

    // Another file is not.
    let before = std::fs::read(&her_key).expect("read");
    let output = command(&hers, &["names", "state", "export", text_of(&her_key)]);
    assert!(!output.status.success());
    let errors = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(
        errors.contains(NamesCode::FileUnwritable.as_str()),
        "{errors}"
    );
    assert_eq!(std::fs::read(&her_key).expect("read"), before);

    // A node that no witness has confirmed anything to exports only if it is
    // told to.
    let mut alone = TestNode::new(13, &taking_part());
    alone.config.names = Some(ledger.config());
    alone.start().await;
    let old = file("old.json");
    let output = command(&alone, &["names", "state", "export", text_of(&old)]);
    assert!(!output.status.success());
    let errors = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(errors.contains(ShellCode::NamesStale.as_str()), "{errors}");
    assert!(!old.exists());
    let arguments = ["names", "state", "export", "--even-if-stale", text_of(&old)];
    let text = printed(&alone, &arguments);
    assert!(text.contains("NOT CONFIRMED"), "{text}");
    let read = std::fs::read_to_string(&old).expect("read");
    assert_eq!(Snapshot::read(&read).expect("valid").height, 0);
}

/// Publishes the next version of the site that [`publish`] has made.
async fn publish_again(node: &TestNode, text: &str) {
    let source = Scratch::new();
    std::fs::write(source.path().join("index.html"), text).expect("written");
    node.publish("home", source.path()).await;
    // The node deletes what it does not keep any more with its next tick,
    // once in a second.
    sleep(Duration::from_secs(3)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_name_that_shows_one_version_goes_on_showing_it() {
    let _place = place().await;
    let ledger = Ledger::with(4).await;
    let mut hers = ledger.follower(11).await;
    let reader = ledger.follower(12).await;
    let late = ledger.follower(13).await;
    for other in [&reader, &late] {
        pair(&hers, other).await;
        hers.allow(other, &[Ability::BlobFetch], None);
    }
    let site = publish(&hers, "<p>first").await;
    reader.fetch(site, Some(&hers)).await;
    ledger.register(&hers, NAME, &alice()).await;

    // What is printed goes into the other program as it is.
    let status = printed(&hers, &["site", "status", "home"]);
    let pin = status
        .lines()
        .find_map(|line| line.trim().strip_prefix("pin: "))
        .expect("a pin");
    assert!(printed(&hers, &["site", "list"]).contains(pin));
    let work = Scratch::new();
    let file = |name: &str| work.path().join(name);
    let (key, state, operation) = (file("key.json"), file("state.json"), file("target.json"));
    write_new_owner_key(&key, [101; 32]).expect("written");
    export(&hers, &state).await;
    let target = site.to_string();
    sign_offline(&[
        "op",
        "set-target",
        "--name",
        NAME,
        "--key",
        text_of(&key),
        "--state",
        text_of(&state),
        "--target",
        &target,
        "--pin",
        pin,
        "--out",
        text_of(&operation),
    ]);
    submit_file(&hers, &operation).await;
    let nodes = [&hers, &reader, &late];
    for node in nodes {
        until("the node knows the version", || {
            resolve(node, NAME).target.is_some()
        })
        .await;
    }
    let target = resolve(&hers, NAME).target.expect("a target");
    let shown = target.pin.expect("one version");
    assert_eq!(format!("{}:{}", shown.seq, shown.record_id), pin);
    let here = SiteHere {
        version: 1,
        record: shown.record_id,
    };
    assert_eq!(show(&hers, NAME).site_here, Some(here));
    assert!(printed(&hers, &["names", "show", NAME]).contains(pin));
    assert_eq!(show(&late, NAME).site_here, None);

    // The site goes on, and the name does not.
    publish_again(&hers, "<p>second").await;
    until("the reader has the new version", || {
        reader.version_of(site) == Some(2)
    })
    .await;
    sleep(Duration::from_secs(3)).await;
    for node in [&hers, &reader] {
        read_by_name(node, NAME, "<p>first").await;
        assert_eq!(node.browse(site, "/").await.body, b"<p>second");
        assert_eq!(show(node, NAME).site_here.map(|here| here.version), Some(2));
    }

    // Who fetches the site only now does not get the old version.
    late.fetch(site, Some(&hers)).await;
    let start = Instant::now();
    loop {
        let page = late.browse_name(NAME, "/").await;
        let text = String::from_utf8_lossy(&page.body).into_owned();
        if page.status == 404 && text.contains(ShellCode::NamesVersionMissing.as_str()) {
            break;
        }
        assert_ne!(page.status, 200, "{text}");
        assert!(start.elapsed() < PATIENCE, "{} {text}", page.head);
        sleep(Duration::from_millis(50)).await;
    }

    // Also after a restart, when the node deletes again.
    hers.stop().await;
    hers.start().await;
    publish_again(&hers, "<p>third").await;
    read_by_name(&hers, NAME, "<p>first").await;
    assert_eq!(hers.browse(site, "/").await.body, b"<p>third");
}

fn role(node: &TestNode) -> WitnessRole {
    status(node).witness.expect("a witness")
}

/// Where a node keeps what it has as a witness of a ledger.
fn witness_directory(node: &TestNode, genesis: &Genesis) -> PathBuf {
    let ledger = genesis.ledger().to_string();
    node.directory().join("names").join(ledger).join("witness")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_witness_that_lost_its_directory_is_silent_and_comes_back() {
    let _place = place().await;
    let mut ledger = Ledger::with(4).await;
    let node = ledger.follower(11).await;
    ledger.register(&node, NAME, &alice()).await;
    for witness in &ledger.witnesses {
        assert_eq!(role(witness).silent_until, None);
    }
    // Not a site that exists. Nothing here reads it.
    let site = |number: u8| {
        let secret = NodeSecret::from_seed([number; 32]);
        shows(SiteId::from_bytes(*secret.node_id().as_bytes()))
    };

    ledger.witnesses[0].stop().await;
    let lost = witness_directory(&ledger.witnesses[0], &ledger.genesis);
    std::fs::remove_dir_all(&lost).expect("removed");
    let before = status(&node).epoch;
    let started = Instant::now();
    ledger.witnesses[0].start().await;
    let first = role(&ledger.witnesses[0]);
    let until_epoch = first.silent_until.expect("silent");
    assert!(first.running, "{first:?}");
    assert!(until_epoch >= before + SILENT_EPOCHS - 1, "{first:?}");
    assert_eq!(first.silent_for.as_deref(), Some(silence::WINDOW));
    let text = printed(&ledger.witnesses[0], &["names", "status"]);
    assert!(text.contains("THE WITNESS HERE IS SILENT"), "{text}");

    // The ledger goes on with the other three, and to start it again does not
    // help the one that is silent.
    ledger.done(&node, NAME, site(1), &alice()).await;
    ledger.witnesses[0].stop().await;
    ledger.witnesses[0].start().await;
    let second = role(&ledger.witnesses[0]);
    assert_eq!(second.silent_until, Some(until_epoch), "{second:?}");

    let mut now = second;
    while now.silent_until.is_some() {
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "still silent: {now:?}"
        );
        sleep(Duration::from_millis(100)).await;
        now = role(&ledger.witnesses[0]);
    }
    assert!(status(&ledger.witnesses[0]).epoch > until_epoch);

    // With another one away, nothing becomes final without its vote.
    ledger.witnesses[1].stop().await;
    ledger.done(&node, NAME, site(2), &alice()).await;
    assert!(role(&ledger.witnesses[0]).last_epoch > until_epoch);
    for index in [0, 2, 3] {
        let role = role(&ledger.witnesses[index]);
        assert!(role.running, "{role:?}");
        assert_eq!((role.evidence, role.evidence_files), (0, 0), "{role:?}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_init_command_refuses_a_store_that_exists() {
    let _place = place().await;
    let ledger = Ledger::with(0).await;
    let file = ledger.config().ledger;
    let init = |node: &TestNode| {
        let arguments = [
            "names",
            "witness-init",
            "--names-ledger",
            text_of(&file),
            "--state-dir",
            text_of(node.directory()),
        ];
        command(node, &arguments)
    };
    let refused = |node: &TestNode, code: ShellCode| {
        let output = init(node);
        assert!(!output.status.success());
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(errors.contains(code.as_str()), "{errors}");
    };
    let mut names = ledger.config();
    names.witness = true;

    let mut witness = TestNode::new(21, &taking_part());
    witness.config.names = Some(names.clone());
    let output = init(&witness);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{errors}");
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("never voted"), "{text}");
    refused(&witness, ShellCode::NamesWitnessExists);
    witness.start().await;
    assert_eq!(role(&witness).silent_until, None);
    refused(&witness, ShellCode::AlreadyRunning);
    witness.stop().await;
    refused(&witness, ShellCode::NamesWitnessExists);

    // Without the command a new witness starts too, and is silent. Then it is
    // too late for the command.
    let mut other = TestNode::new(22, &taking_part());
    other.config.names = Some(names);
    other.start().await;
    assert!(role(&other).silent_until.is_some());
    other.stop().await;
    refused(&other, ShellCode::NamesWitnessExists);

    // A node that is not in the genesis document.
    let stranger = TestNode::new(11, &taking_part());
    refused(&stranger, ShellCode::NamesNotAWitness);
}
