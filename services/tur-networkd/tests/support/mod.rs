// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Whole daemons inside the test process, each with a state directory and a
//! control socket of its own, and used only through the socket.

// Not every test program uses everything here.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};
use tur_network::files::create_private_directory;
use tur_network::identity::{self, KEY_FILE};
use tur_network::record::Ability;
use tur_network::settings::{SETTINGS_FILE, Settings};
use tur_network::trust::Role;
use tur_network::{NodeId, NodeSecret, NodeState, SiteId};
use tur_networkd::client::Client;
use tur_networkd::control::{
    Call, Confirm, EventLine, Hosting, HostingSet, Invitation, Invite, Join, Joining, Link,
    Messages, Nothing, Operation, Operations, Pairing, Pairings, Peer, PeerSet, PeerStatus, Peers,
    Progress, ReadMailbox, Replication, Send, Sent, SiteCreate, SiteCreated, SiteFetch, SiteName,
    SitePublish, SiteReplicate, SiteStatus, Status,
};
use tur_networkd::{Config, Failure};

/// How long anything may take. Far longer than it does take.
pub const PATIENCE: Duration = Duration::from_secs(45);

/// A scratch directory that only its owner can enter, removed on drop.
pub struct Scratch {
    path: PathBuf,
}

impl Scratch {
    /// An empty directory of its own. The names are short, because the path of
    /// a socket has at most 107 bytes.
    pub fn new() -> Scratch {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let process = std::process::id();
        let path = std::env::temp_dir().join(format!("turd-{process}-{unique}"));
        let _ = std::fs::remove_dir_all(&path);
        create_private_directory(&path).expect("the directory is created");
        Scratch { path }
    }

    /// The directory.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Waits until something is so.
pub async fn until(what: &str, mut is_so: impl FnMut() -> bool) {
    let start = Instant::now();
    while !is_so() {
        assert!(start.elapsed() < PATIENCE, "still waiting: {what}");
        sleep(Duration::from_millis(50)).await;
    }
}

/// A daemon that runs.
struct Running {
    stop: oneshot::Sender<()>,
    task: JoinHandle<Result<(), Failure>>,
}

/// A node with its daemon.
pub struct TestNode {
    scratch: Scratch,
    /// What the daemon is started with.
    pub config: Config,
    /// The identifier.
    pub id: NodeId,
    running: Option<Running>,
}

impl TestNode {
    /// A node with the key made of `number`, listening on 127.0.0.1, whose
    /// daemon is not started yet.
    pub fn new(number: u8, settings: &Settings) -> TestNode {
        let scratch = Scratch::new();
        let secret = NodeSecret::from_seed([number; 32]);
        let id = secret.node_id();
        identity::write_new(&scratch.path().join(KEY_FILE), &secret).expect("the key is written");
        settings
            .save(&scratch.path().join(SETTINGS_FILE))
            .expect("the settings are written");
        let mut config = Config::new(
            scratch.path().to_path_buf(),
            scratch.path().join("run").join("control.sock"),
        );
        config.bind = "127.0.0.1:0".parse().ok();
        config.allow_loopback = true;
        config.label = format!("node {number}");
        TestNode {
            scratch,
            config,
            id,
            running: None,
        }
    }

    /// A node that takes part, with its daemon started.
    pub async fn started(number: u8) -> TestNode {
        let mut node = TestNode::new(number, &taking_part());
        node.start().await;
        node
    }

    /// A node that takes part and serves browsers, with its daemon started.
    pub async fn with_gateway(number: u8) -> TestNode {
        let mut node = TestNode::new(number, &taking_part());
        node.config.gateway = "127.0.0.1:0".parse().ok();
        node.start().await;
        node
    }

    /// The state directory.
    pub fn directory(&self) -> &Path {
        self.scratch.path()
    }

    /// Starts the daemon and waits until it answers.
    pub async fn start(&mut self) {
        let (stop, stopped) = oneshot::channel::<()>();
        let config = self.config.clone();
        let task = tokio::spawn(tur_networkd::run(config, async move {
            let _ = stopped.await;
        }));
        let control = self.config.control.clone();
        until("the daemon listens", || {
            task.is_finished() || Client::connect(&control).is_ok()
        })
        .await;
        if task.is_finished() {
            let result = task.await;
            panic!("the daemon ended at once: {result:?}");
        }
        self.running = Some(Running { stop, task });
        self.status();
    }

    /// Stops the daemon and waits until it has.
    pub async fn stop(&mut self) {
        let running = self.running.take().expect("it runs");
        let _ = running.stop.send(());
        timeout(PATIENCE, running.task)
            .await
            .expect("it stops in time")
            .expect("it does not panic")
            .expect("it stops cleanly");
    }

    /// Waits until the daemon has ended by itself.
    pub async fn ended(&mut self) {
        let running = self.running.take().expect("it runs");
        timeout(PATIENCE, running.task)
            .await
            .expect("it stops in time")
            .expect("it does not panic")
            .expect("it stops cleanly");
    }

    /// Asks the daemon something.
    pub fn call<T: DeserializeOwned>(&self, call: &Call) -> Result<T, Failure> {
        let mut client = Client::connect(&self.config.control).expect("the daemon listens");
        let value = client.call(call)?;
        Ok(serde_json::from_value(value).expect("the result has the form described"))
    }

    /// The status.
    pub fn status(&self) -> Status {
        self.call(&Call::Status(Nothing {})).expect("a status")
    }

    /// The part of the status about one other node, if it is there.
    pub fn status_of(&self, other: &TestNode) -> Option<PeerStatus> {
        self.status()
            .peers
            .into_iter()
            .find(|peer| peer.node == other.id)
    }

    /// Whether there is a connection with another node.
    pub fn is_connected(&self, other: &TestNode) -> bool {
        self.status_of(other)
            .is_some_and(|peer| peer.link == Link::Connected)
    }

    /// The nodes this one knows.
    pub fn peers(&self) -> Vec<Peer> {
        let peers: Peers = self.call(&Call::Peers(Nothing {})).expect("the peers");
        peers.peers
    }

    /// What this node knows of another one.
    pub fn peer(&self, other: &TestNode) -> Option<Peer> {
        self.peers().into_iter().find(|peer| peer.node == other.id)
    }

    /// Creates an invitation and returns the ticket.
    pub fn invite(&self) -> Result<String, Failure> {
        self.invite_as(Role::Peer, true)
    }

    /// Creates an invitation for a node of this role.
    pub fn invite_as(&self, role: Role, confirm: bool) -> Result<String, Failure> {
        let invitation: Invitation = self.call(&Call::Invite(Invite {
            role,
            label: None,
            minutes: None,
            confirm,
        }))?;
        Ok(invitation.ticket)
    }

    /// Uses a ticket.
    pub fn join(&self, ticket: &str) -> Result<NodeId, Failure> {
        self.join_as(Role::Peer, ticket)
    }

    /// Uses a ticket of a node of this role.
    pub fn join_as(&self, role: Role, ticket: &str) -> Result<NodeId, Failure> {
        let joining: Joining = self.call(&Call::Join(Join {
            ticket: ticket.to_owned(),
            role,
        }))?;
        Ok(joining.node)
    }

    /// The pairing with another node that waits for a person.
    pub fn pairing(&self, other: &TestNode) -> Option<Pairing> {
        let waiting: Pairings = self
            .call(&Call::Pairings(Nothing {}))
            .expect("the pairings");
        waiting
            .pairings
            .into_iter()
            .find(|pairing| pairing.node == other.id)
    }

    /// The person here says that the digits are the same.
    pub fn confirm(&self, other: &TestNode) -> Result<Nothing, Failure> {
        self.call(&Call::Confirm(Confirm {
            node: other.id.to_string(),
        }))
    }

    /// The person here says that they are not.
    pub fn reject(&self, other: &TestNode) -> Result<Nothing, Failure> {
        self.call(&Call::Reject(Confirm {
            node: other.id.to_string(),
        }))
    }

    /// Changes what another node may do here, and its failure domain. It may
    /// always connect and send messages.
    pub fn allow(&self, other: &TestNode, abilities: &[Ability], domain: Option<&str>) -> Peer {
        let mut all = vec![Ability::Connect, Ability::Message];
        all.extend_from_slice(abilities);
        self.call(&Call::PeerSet(PeerSet {
            node: other.id.to_string(),
            abilities: Some(all),
            domain: domain.map(str::to_owned),
        }))
        .expect("changed")
    }

    /// Begins to keep sites for others.
    pub fn host(&self) -> Hosting {
        self.call(&Call::HostingSet(HostingSet {
            enabled: Some(true),
            quota_bytes: Some(64 * 1024 * 1024),
            per_peer_bytes: Some(32 * 1024 * 1024),
        }))
        .expect("changed")
    }

    /// Creates a site.
    pub fn create_site(&self, name: &str) -> SiteId {
        let created: SiteCreated = self
            .call(&Call::SiteCreate(SiteCreate {
                name: name.to_owned(),
                title: Some(format!("The {name}")),
                sealed: false,
            }))
            .expect("created");
        created.site
    }

    /// Begins to publish a directory.
    pub fn begin_publish(&self, site: &str, directory: &Path) -> Operation {
        self.call(&Call::SitePublish(SitePublish {
            site: site.to_owned(),
            directory: directory.to_str().expect("UTF-8").to_owned(),
            title: None,
        }))
        .expect("begun")
    }

    /// Publishes a directory and returns the number of the version.
    pub async fn publish(&self, site: &str, directory: &Path) -> u64 {
        let operation = self.begin_publish(site, directory);
        self.done(&operation).await
    }

    /// Begins to fetch a site.
    pub fn begin_fetch(&self, site: SiteId, from: Option<&TestNode>) -> Operation {
        self.call(&Call::SiteFetch(SiteFetch {
            site: site.to_string(),
            from: from.map(|node| node.id.to_string()),
        }))
        .expect("begun")
    }

    /// Fetches a site and returns the number of the version.
    pub async fn fetch(&self, site: SiteId, from: Option<&TestNode>) -> u64 {
        let operation = self.begin_fetch(site, from);
        self.done(&operation).await
    }

    /// Waits until an operation is done.
    pub async fn done(&self, begun: &Operation) -> u64 {
        until("the operation has ended", || {
            self.operation(begun.id).state != Progress::Running
        })
        .await;
        let ended = self.operation(begun.id);
        assert_eq!(ended.state, Progress::Done, "{ended:?}");
        ended.version.expect("the number of a version")
    }

    /// An operation, as it is now.
    pub fn operation(&self, id: u64) -> Operation {
        let all: Operations = self
            .call(&Call::Operations(Nothing {}))
            .expect("the operations");
        all.operations
            .into_iter()
            .find(|operation| operation.id == id)
            .expect("it is remembered")
    }

    /// Everything about a site.
    pub fn site(&self, site: SiteId) -> Result<SiteStatus, Failure> {
        self.call(&Call::SiteStatus(SiteName {
            site: site.to_string(),
        }))
    }

    /// The number of the newest version of a site here.
    pub fn version_of(&self, site: SiteId) -> Option<u64> {
        self.site(site).ok().and_then(|status| status.site.version)
    }

    /// Asks for copies of a site.
    pub fn replicate(&self, site: SiteId, copies: u8) -> Replication {
        self.call(&Call::SiteReplicate(SiteReplicate {
            site: site.to_string(),
            copies,
        }))
        .expect("asked")
    }

    /// How many hosts answered an audit of a site of this node.
    pub fn answered(&self, site: SiteId) -> u8 {
        self.site(site)
            .expect("known")
            .replication
            .map_or(0, |replication| replication.answered)
    }

    /// The port of the gateway.
    pub fn port(&self) -> u16 {
        let address = self.status().gateway.expect("there is a gateway");
        let (_, port) = address.rsplit_once(':').expect("a port");
        port.parse().expect("a number")
    }

    /// What a browser here gets for a path in a site.
    pub async fn browse(&self, site: SiteId, path: &str) -> Page {
        let port = self.port();
        ask(port, "GET", &format!("{site}.localhost:{port}"), path).await
    }

    /// What a browser here gets for a path in the site a name shows.
    pub async fn browse_name(&self, name: &str, path: &str) -> Page {
        let port = self.port();
        ask(port, "GET", &format!("{name}.localhost:{port}"), path).await
    }

    /// From now on, listens on the address it has now, also after a restart.
    /// Returns it.
    pub fn keep_address(&mut self) -> String {
        let listening = self.status().listening;
        let address = listening.first().expect("it listens").clone();
        self.config.bind = Some(address.parse().expect("an address"));
        address
    }

    /// Whether the daemon was started and not stopped.
    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// Sends a message and returns its identifier.
    pub fn send(&self, other: &TestNode, body: &str) -> Result<String, Failure> {
        let sent: Sent = self.call(&Call::Send(Send {
            to: other.id.to_string(),
            body: body.to_owned(),
        }))?;
        Ok(sent.message_id)
    }

    /// The texts in the mailbox, the oldest first.
    pub fn mailbox(&self) -> Vec<String> {
        let messages: Messages = self
            .call(&Call::Mailbox(ReadMailbox::default()))
            .expect("the messages");
        messages
            .messages
            .into_iter()
            .map(|message| message.body)
            .collect()
    }

    /// Whether the address of another node is saved here.
    pub fn knows_address_of(&self, other: &TestNode) -> bool {
        let now = tur_networkd::log::now_ms() / 1000;
        NodeState::load(self.directory(), now)
            .is_ok_and(|state| state.address_book.get(&other.id).is_some())
    }

    /// Collects the events from now on.
    pub fn subscribe(&self) -> Events {
        let mut client = Client::connect(&self.config.control).expect("the daemon listens");
        client
            .call(&Call::Subscribe(Nothing {}))
            .expect("subscribed");
        let events = Events::default();
        let collected = Arc::clone(&events.lines);
        // Ends when the daemon does, or with the process.
        std::thread::spawn(move || {
            while let Ok(Some(event)) = client.next_event() {
                collected.lock().expect("not poisoned").push(event);
            }
        });
        events
    }
}

/// The events a subscriber got.
#[derive(Default)]
pub struct Events {
    lines: Arc<Mutex<Vec<EventLine>>>,
}

impl Events {
    /// The texts of the messages, in the order they came.
    pub fn messages(&self) -> Vec<String> {
        self.lines
            .lock()
            .expect("not poisoned")
            .iter()
            .filter(|event| event.event == "message")
            .filter_map(|event| event.data["body"].as_str().map(str::to_owned))
            .collect()
    }

    /// The data of the events with this name, in the order they came.
    pub fn named(&self, name: &str) -> Vec<Value> {
        self.lines
            .lock()
            .expect("not poisoned")
            .iter()
            .filter(|event| event.event == name)
            .map(|event| event.data.clone())
            .collect()
    }

    /// Whether a pairing with a node has failed, and with which code.
    pub fn pairing_failed(&self, node: &NodeId) -> Option<String> {
        self.named("pairing_failed")
            .into_iter()
            .find(|data| data["node"] == node.to_string())
            .and_then(|data| data["code"].as_str().map(str::to_owned))
    }

    /// Whether a node was refused with this code.
    pub fn refused(&self, node: &NodeId, code: &str) -> bool {
        self.lines
            .lock()
            .expect("not poisoned")
            .iter()
            .any(|event| {
                event.event == "refused"
                    && event.data["node"] == node.to_string()
                    && event.data["code"] == code
            })
    }
}

/// Settings of a node that takes part and listens.
pub fn taking_part() -> Settings {
    Settings {
        enabled: true,
        listen: true,
        ..Settings::default()
    }
}

/// An answer of the gateway.
pub struct Page {
    /// The number of the status.
    pub status: u16,
    /// The first part of the answer.
    pub head: String,
    /// The rest.
    pub body: Vec<u8>,
}

impl Page {
    /// The value of a header line.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.head
            .split("\r\n")
            .filter_map(|line| line.split_once(": "))
            .find(|(found, _)| found.eq_ignore_ascii_case(name))
            .map(|(_, value)| value)
    }
}

/// Sends a request to a gateway over a socket of its own and reads the answer
/// to its end.
pub async fn ask(port: u16, method: &str, host: &str, target: &str) -> Page {
    let exchange = async {
        let mut stream = TcpStream::connect(("127.0.0.1", port))
            .await
            .expect("connected");
        let request =
            format!("{method} {target} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
        stream.write_all(request.as_bytes()).await.expect("sent");
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).await.expect("read");
        answer
    };
    let mut answer = timeout(PATIENCE, exchange).await.expect("an answer");
    let end = answer
        .windows(4)
        .position(|bytes| bytes == b"\r\n\r\n")
        .expect("a head");
    let body = answer.split_off(end + 4);
    let head = String::from_utf8(answer).expect("text");
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|number| number.parse().ok())
        .expect("a status");
    Page { status, head, body }
}

/// Bytes that look random and are the same for the same seed.
pub fn pattern(seed: u64, length: usize) -> Vec<u8> {
    let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let mut bytes = Vec::with_capacity(length + 8);
    while bytes.len() < length {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        bytes.extend_from_slice(&state.to_le_bytes());
    }
    bytes.truncate(length);
    bytes
}

/// Pairs two nodes of different people.
pub async fn pair(inviter: &TestNode, joiner: &TestNode) {
    pair_as(Role::Peer, inviter, joiner).await;
}

/// Pairs two nodes, through a ticket and six digits like two people would.
pub async fn pair_as(role: Role, inviter: &TestNode, joiner: &TestNode) {
    let ticket = inviter.invite_as(role, true).expect("a ticket");
    assert_eq!(joiner.join_as(role, &ticket), Ok(inviter.id));
    until("both show the digits", || {
        inviter.pairing(joiner).is_some() && joiner.pairing(inviter).is_some()
    })
    .await;
    let here = inviter.pairing(joiner).expect("it waits");
    let there = joiner.pairing(inviter).expect("it waits");
    assert_eq!(here.short_code, there.short_code);
    assert!(here.confirm_here && !there.confirm_here);
    assert!(inviter.peer(joiner).is_none() && joiner.peer(inviter).is_none());
    assert_eq!(inviter.confirm(joiner), Ok(Nothing {}));
    until("both have paired", || {
        inviter.peer(joiner).is_some() && joiner.peer(inviter).is_some()
    })
    .await;
    assert!(inviter.pairing(joiner).is_none() && joiner.pairing(inviter).is_none());
    until("both know each other's address", || {
        inviter.knows_address_of(joiner) && joiner.knows_address_of(inviter)
    })
    .await;
}
