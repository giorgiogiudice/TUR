// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The ledger of names: who owns which name, and what it shows.
//!
//! What is decided and why is in the crate `tur-names`. This module carries it:
//! real time, real connections and a real disk around its [`Follower`] and its
//! [`Witness`].
//!
//! # Only if asked for
//!
//! Without `--names-ledger` nothing in here runs. With it, this computer is a
//! **follower**: it dials the witnesses it has addresses of, takes nothing from
//! anybody else and lets nobody connect. The name of the protocol is not even
//! offered in the handshake. With `--names-witness` as well it is also a
//! **witness**, if its node is one in the genesis document. Then everybody may
//! connect, within the limits in [`link`].
//!
//! # Apart from the core
//!
//! One task ([`actor`]) owns both engines and is the only one that hands them
//! something. The core knows nothing of it and it asks the core for nothing:
//! being trusted there has no meaning here, and nothing that arrives here
//! reaches the core. Both share the socket, the limit for handshakes that go
//! on at the same time, and the disk.
//!
//! There is one thing the task does for the store of sites: the core keeps the
//! newest version of a site only, so a version that a name shows is held here
//! ([`Blobs::hold_version`]). It reads which sites are here, and changes nothing.
//!
//! The control socket and the gateway ask this task over a bounded queue. If
//! it is full, or there is no answer soon, that is said instead of waiting.
//!
//! # No key of an owner
//!
//! The daemon has the key of the node and no key of a person who owns a name.
//! Operations are signed elsewhere and handed in.
//!
//! [`Follower`]: tur_names::Follower
//! [`Witness`]: tur_names::Witness

use std::sync::Arc;

use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{Duration, timeout};
use tur_names::codes::NamesCode;
use tur_names::op::Target;
use tur_names::witness::Saved;
use tur_names::{Follower, Genesis, Name, SignedOperation, Witness};
use tur_network::{NetworkError, NodeSecret};

use crate::config::{Config, NamesConfig};
use crate::control_names::{
    AddContact, AskHistory, AskOffers, AskOperation, AskState, NameOnly, RemoveContact, SubmitName,
};
use crate::control_server::Reply;
use crate::errors::{Failure, ShellCode};
use crate::gateway::Browsable;
use crate::log::{Field, Level, Logger, now_ms};
use crate::store::Blobs;

pub mod actor;
mod answers;
pub mod contacts;
pub mod link;
pub mod store;

use actor::{Actor, Parts};
use contacts::{Contact, Contacts};
use link::LinkEvent;
use store::{Part, Store};

/// How many reports of connections may wait. Each can hold a message.
const EVENT_QUEUE: usize = 64;

/// How many questions of the control socket and the gateway may wait.
const QUESTION_QUEUE: usize = 64;

/// How long the gateway waits for an answer.
const LOOK_UP_TIMEOUT: Duration = Duration::from_secs(5);

/// Where a program that asked for something waits for the answer.
pub type Answer = oneshot::Sender<Result<Reply, Failure>>;

/// What a program can ask for.
#[derive(Debug)]
pub enum Ask {
    /// How the ledger is.
    Status,
    /// What a name shows.
    Resolve(NameOnly),
    /// Everything about a name but its history.
    Show(NameOnly),
    /// What happened to a name.
    History(AskHistory),
    /// Hand in an operation.
    Submit(SubmitName),
    /// What became of an operation, as far as it is known now.
    Wait(AskOperation),
    /// The operations that are not decided.
    Tracked,
    /// The names that are offered to somebody.
    Offers(AskOffers),
    /// The whole verified state.
    State(AskState),
    /// The addresses of witnesses.
    Contacts,
    /// Add the address of a witness.
    ContactAdd(AddContact),
    /// Forget the address of a witness.
    ContactRemove(RemoveContact),
}

/// A question to the actor.
#[derive(Debug)]
pub enum Question {
    /// From the control socket.
    Control(Ask, Answer),
    /// From the gateway: what a name shows.
    LookUp(Name, oneshot::Sender<LookUp>),
}

/// What the gateway is told about a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LookUp {
    /// It shows something.
    Shows {
        /// What it shows.
        target: Target,
        /// The ownership epoch of the name.
        epoch: u64,
        /// As of when that is confirmed, in Unix milliseconds.
        as_of: u64,
    },
    /// It is too long ago that the witnesses confirmed what is known here.
    /// `since` is when that was, if it ever was since the start.
    Stale {
        /// In Unix milliseconds.
        since: Option<u64>,
    },
    /// It shows nothing: it is not registered, does not count at the moment,
    /// or has no site.
    Nothing(Failure),
}

/// The way to the actor.
#[derive(Debug, Clone)]
pub struct Names {
    events: mpsc::Sender<LinkEvent>,
    questions: mpsc::Sender<Question>,
    /// Whether to accept connections of the protocol.
    accepts: bool,
}

impl Names {
    /// Where the transport and the connections report.
    pub fn events(&self) -> &mpsc::Sender<LinkEvent> {
        &self.events
    }

    /// Whether connections of the ledger protocol are accepted: only if this
    /// node was started as a witness.
    pub fn accepts(&self) -> bool {
        self.accepts
    }

    /// Hands a question of the control socket on. The answer goes to `answer`
    /// in any case.
    pub fn ask(&self, ask: Ask, answer: Answer) {
        if let Err(error) = self.questions.try_send(Question::Control(ask, answer))
            && let Question::Control(_, answer) = error.into_inner()
        {
            let _ = answer.send(Err(ShellCode::Busy.into()));
        }
    }

    /// What a name shows, for the gateway.
    ///
    /// # Errors
    ///
    /// [`ShellCode::Busy`] if there is no answer in time.
    pub async fn look_up(&self, name: Name) -> Result<LookUp, Failure> {
        let (answer, wait) = oneshot::channel();
        let ask = async {
            self.questions
                .send(Question::LookUp(name, answer))
                .await
                .ok()?;
            wait.await.ok()
        };
        match timeout(LOOK_UP_TIMEOUT, ask).await {
            Ok(Some(found)) => Ok(found),
            Ok(None) | Err(_) => Err(ShellCode::Busy.into()),
        }
    }

    /// Tells the actor that the socket is about to be closed, and waits a
    /// moment until its connections are.
    pub async fn close(&self, patience: Duration) {
        let (closed, wait) = oneshot::channel();
        let close = async {
            if self.events.send(LinkEvent::Closing(closed)).await.is_ok() {
                // Ends when the sender is dropped.
                let _ = wait.await;
            }
        };
        let _ = timeout(patience, close).await;
    }
}

/// Reads the genesis document and everything that was saved. Returns the way
/// to the actor, and the actor's work, which has to be spawned.
///
/// `secret` is the key of this node, for the witness. `sites` are the sites on
/// this computer and `blobs` their store. The state directory has to be locked,
/// and the node must not have deleted anything yet since the start.
///
/// # Errors
///
/// [`ShellCode::NamesLedgerUnusable`], [`ShellCode::NamesNotAWitness`],
/// [`ShellCode::NamesStateDamaged`], [`ShellCode::NamesContactInvalid`]; the
/// code of `tur-names` for a ledger that contradicts itself; those of the core
/// for the state directory.
pub fn start(
    config: &Config,
    names: &NamesConfig,
    secret: NodeSecret,
    sites: watch::Receiver<Arc<Browsable>>,
    blobs: Blobs,
    logger: Logger,
) -> Result<(Names, impl Future<Output = ()> + Send + 'static + use<>), Failure> {
    let unusable = |detail: String| {
        Failure::new(
            ShellCode::NamesLedgerUnusable,
            format!("{}: {detail}", names.ledger.display()),
        )
    };
    let text =
        std::fs::read_to_string(&names.ledger).map_err(|error| unusable(error.to_string()))?;
    let genesis = Genesis::parse(&text).map_err(|error| unusable(error.to_string()))?;
    let genesis = Arc::new(genesis);
    let me = secret.node_id();
    if names.witness && !genesis.is_witness(&me) {
        return Err(ShellCode::NamesNotAWitness.into());
    }

    let store = Store::open(&config.state_dir, &genesis)?;
    let mut contacts = open_contacts(config, logger);
    for text in &names.contacts {
        let contact: Contact = text.parse()?;
        check_witness(&genesis, &contact)?;
        contacts.add(contact)?;
    }
    let follower = open_follower(&store, &genesis, logger)?;
    let witness = if names.witness {
        Some(open_witness(&store, &genesis, secret)?)
    } else {
        None
    };
    let submitted = open_submitted(&store, logger);

    let (events, reports) = mpsc::channel(EVENT_QUEUE);
    let (questions, asked) = mpsc::channel(QUESTION_QUEUE);
    let way = Names {
        events: events.clone(),
        questions,
        accepts: names.witness,
    };
    let mut actor = Actor::new(Parts {
        genesis,
        me,
        store,
        contacts,
        follower,
        witness,
        max_stale_ms: names.max_stale.saturating_mul(1_000),
        events,
        sites,
        blobs,
        logger,
    });
    actor.keep_pinned();
    Ok((way, actor.run(submitted, reports, asked)))
}

/// Refuses the address of a node that is not a witness of the ledger. It would
/// never be used.
fn check_witness(genesis: &Genesis, contact: &Contact) -> Result<(), Failure> {
    if genesis.is_witness(&contact.node) {
        return Ok(());
    }
    Err(Failure::new(
        ShellCode::NamesContactInvalid,
        "that node is not a witness of this ledger",
    ))
}

fn damaged(logger: Logger, file: &str, error: &NetworkError) {
    let fields = [
        ("file", Field::Text(file)),
        ("code", Field::Text(error.code.as_str())),
    ];
    logger.write(Level::Error, "names_damaged", &fields);
}

fn open_contacts(config: &Config, logger: Logger) -> Contacts {
    let (contacts, error) = Contacts::open(&config.state_dir);
    if let Some(error) = error {
        damaged(logger, "contacts", &error);
    }
    contacts
}

/// What was submitted and not decided. If the file is damaged, the person has
/// to submit it again, and is told in the log.
fn open_submitted(store: &Store, logger: Logger) -> Vec<SignedOperation> {
    store.load_submitted().unwrap_or_else(|error| {
        damaged(logger, "submitted", &error);
        Vec::new()
    })
}

/// The follower with what it had. All of it is verified again. What is damaged
/// is thrown away and fetched again.
fn open_follower(
    store: &Store,
    genesis: &Arc<Genesis>,
    logger: Logger,
) -> Result<Follower, Failure> {
    let build = |saved: &Saved| {
        let witnesses = genesis.witnesses().to_vec();
        Follower::new(Arc::clone(genesis), witnesses, saved)
    };
    let saved = match store.load(Part::Follower) {
        Ok(saved) => Some(saved),
        Err(error) => {
            damaged(logger, "follower", &error);
            None
        }
    };
    if let Some(saved) = saved {
        match build(&saved) {
            Ok(follower) => {
                let chain = follower.chain();
                if chain.finals().len() != saved.finals.len() {
                    // More of it turned out to be final. What is appended
                    // later has to follow on the last line.
                    store.rewrite(Part::Follower, chain.finals(), &chain.open_blocks())?;
                }
                return Ok(follower);
            }
            // Fetching it again would bring the contradiction back.
            Err(error) if error.code == NamesCode::LedgerHalted => return Err(error.into()),
            Err(error) => {
                let fields = [
                    ("file", Field::Text("follower")),
                    ("code", Field::Text(error.code.as_str())),
                ];
                logger.write(Level::Error, "names_damaged", &fields);
            }
        }
    }
    store.rewrite(Part::Follower, &[], &[])?;
    Ok(build(&Saved::default())?)
}

/// The witness with what it had, or a new one.
///
/// It never votes in the epoch in which it is started. Before the restart it
/// may have voted in it, and if what it wrote down about that was lost with a
/// disk that did not keep its word, this is what still keeps it from voting
/// twice.
fn open_witness(
    store: &Store,
    genesis: &Arc<Genesis>,
    secret: NodeSecret,
) -> Result<Witness, Failure> {
    let damaged = |detail: String| Failure::new(ShellCode::NamesStateDamaged, detail);
    let mut saved = store
        .load(Part::Witness)
        .map_err(|error| damaged(error.to_string()))?;
    saved.votes.epoch = saved.votes.epoch.max(genesis.epoch_at(now_ms()));
    let votes = tur_names::witness::Stored::Votes(saved.votes);
    store.keep(Part::Witness, &votes)?;
    let witness = Witness::new(secret, Arc::clone(genesis), &saved)
        .map_err(|error| damaged(error.to_string()))?;
    let chain = witness.chain();
    if chain.finals().len() != saved.finals.len() {
        store.rewrite(Part::Witness, chain.finals(), &chain.open_blocks())?;
    }
    Ok(witness)
}

#[cfg(test)]
mod tests {
    use tur_names::block::GenesisBody;
    use tur_names::witness::{Stored, VoteRecord};

    use super::*;
    use crate::testing::Scratch;

    fn secret(number: u8) -> NodeSecret {
        NodeSecret::from_seed([number; 32])
    }

    fn genesis() -> Arc<Genesis> {
        let body = GenesisBody {
            note: "a test".to_owned(),
            witnesses: vec![secret(1).node_id(), secret(2).node_id()],
            epoch_ms: 1_000,
            open_suffixes: vec!["alt".to_owned()],
            max_ops: 4,
            max_registrations_per_key_per_day: 4,
            min_recovery_delay_ms: 1_000,
            min_commit_age_ms: 1_000,
            max_commit_age_ms: 100_000,
            name_lifetime_ms: 1_000_000,
            grace_ms: 1_000,
        };
        Arc::new(Genesis::create(body).expect("a genesis document"))
    }

    #[test]
    fn a_witness_never_votes_in_the_epoch_it_starts_in() {
        let scratch = Scratch::new("names-witness");
        let genesis = genesis();
        let store = Store::open(scratch.path(), &genesis).expect("opened");
        let before = genesis.epoch_at(now_ms());
        let witness = open_witness(&store, &genesis, secret(1)).expect("started");
        assert!(witness.votes().epoch >= before);
        let kept = store.load(Part::Witness).expect("read");
        assert_eq!(kept.votes, witness.votes());

        // A record that is further on is never set back.
        let later = VoteRecord {
            epoch: u64::MAX / 2,
            notarized_height: 7,
            halted: false,
        };
        store
            .keep(Part::Witness, &Stored::Votes(later))
            .expect("kept");
        let witness = open_witness(&store, &genesis, secret(1)).expect("started");
        assert_eq!(witness.votes(), later);
    }

    #[test]
    fn a_damaged_witness_does_not_start_and_a_damaged_follower_begins_anew() {
        let scratch = Scratch::new("names-damage");
        let genesis = genesis();
        let store = Store::open(scratch.path(), &genesis).expect("opened");
        let directory = scratch
            .path()
            .join(store::NAMES_DIRECTORY)
            .join(genesis.ledger().to_string());
        let logger = Logger::new(false);
        for part in ["witness", "follower"] {
            let file = directory.join(part).join("finals.jsonl");
            std::fs::write(file, "nonsense\n").expect("written");
        }
        let Err(failure) = open_witness(&store, &genesis, secret(1)) else {
            panic!("a damaged store of a witness was opened");
        };
        assert_eq!(failure.code, ShellCode::NamesStateDamaged.as_str());
        let follower = open_follower(&store, &genesis, logger).expect("started");
        assert_eq!(follower.chain().final_height(), 0);
        assert_eq!(store.load(Part::Follower), Ok(Saved::default()));
    }

    #[test]
    fn only_witnesses_are_contacts() {
        let genesis = genesis();
        for (number, fine) in [(1, true), (3, false)] {
            let contact = format!("{}@192.0.2.7:1", secret(number).node_id());
            let contact = contact.parse().expect("a contact");
            assert_eq!(check_witness(&genesis, &contact).is_ok(), fine);
        }
    }
}
