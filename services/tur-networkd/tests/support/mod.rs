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
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};
use tur_network::files::create_private_directory;
use tur_network::identity::{self, KEY_FILE};
use tur_network::settings::{SETTINGS_FILE, Settings};
use tur_network::trust::Role;
use tur_network::{NodeId, NodeSecret, NodeState};
use tur_networkd::client::Client;
use tur_networkd::control::{
    Call, EventLine, Invitation, Invite, Join, Joining, Link, Messages, Nothing, Peer, PeerStatus,
    Peers, ReadMailbox, Send, Sent, Status,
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
        assert!(!task.is_finished(), "the daemon ended at once");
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
        let invitation: Invitation = self.call(&Call::Invite(Invite {
            role: Role::Peer,
            label: None,
            minutes: None,
        }))?;
        Ok(invitation.ticket)
    }

    /// Uses a ticket.
    pub fn join(&self, ticket: &str) -> Result<NodeId, Failure> {
        let joining: Joining = self.call(&Call::Join(Join {
            ticket: ticket.to_owned(),
            role: Role::Peer,
        }))?;
        Ok(joining.node)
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

/// Pairs two nodes, through a ticket like two people would.
pub async fn pair(inviter: &TestNode, joiner: &TestNode) {
    let ticket = inviter.invite().expect("a ticket");
    assert_eq!(joiner.join(&ticket), Ok(inviter.id));
    until("both have paired", || {
        inviter.peer(joiner).is_some() && joiner.peer(inviter).is_some()
    })
    .await;
    until("both know each other's address", || {
        inviter.knows_address_of(joiner) && joiner.knows_address_of(inviter)
    })
    .await;
}
