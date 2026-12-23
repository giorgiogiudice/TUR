// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Helpers shared by the unit tests.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use tur_network::{NodeSecret, SiteId, SiteSecret};

use crate::block::{Block, CertifiedBlock, Genesis, GenesisBody, SignedBlock, SignedVote};
use crate::chain::Chain;
use crate::ids::{BlockId, Commitment, Salt};
use crate::name::Name;
use crate::op::{Action, Operation, SignedOperation, Target, VerifiedOperation, commitment};
use crate::owner::{OwnerSecret, OwnerSpec};
use crate::state::State;

/// The length of an epoch in the tests, in milliseconds.
pub(crate) const EPOCH_MS: u64 = 1000;

/// One day in milliseconds.
pub(crate) const DAY_MS: u64 = 86_400_000;

/// A time long after everything in a test.
pub(crate) const FOR_EVER: u64 = 1_000 * DAY_MS;

/// A scratch directory removed on drop.
pub(crate) struct Scratch {
    path: PathBuf,
}

impl Scratch {
    /// An empty directory of its own for one test.
    pub(crate) fn new(label: &str) -> Scratch {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let process = std::process::id();
        let path = std::env::temp_dir().join(format!("tur-names-{process}-{unique}-{label}"));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("the scratch directory is created");
        Scratch { path }
    }

    /// The directory.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// The owner key whose seed is `number`, 32 times.
pub(crate) fn owner(number: u8) -> OwnerSecret {
    OwnerSecret::from_seed([number; 32])
}

/// The site whose seed is `number`, 32 times.
pub(crate) fn site(number: u8) -> SiteId {
    SiteSecret::from_seed([number; 32]).site_id()
}

/// The newest version of the site `number`.
pub(crate) fn shows(number: u8) -> Target {
    Target::newest(site(number))
}

/// The random part of every announcement in the tests.
pub(crate) const SALT: Salt = Salt::from_bytes([77; 32]);

/// The announcement of a name for an owner of one key.
pub(crate) fn announce(state: &State, subject: &str, number: u8) -> Action {
    let owner = OwnerSpec::single(owner(number).key());
    Action::RegisterCommit {
        commitment: commitment(&state.ledger(), &name(subject), &owner, &SALT),
    }
}

/// The registration of a name for an owner of one key, showing the site with
/// the same number.
pub(crate) fn register(number: u8) -> Action {
    Action::Register {
        owner: OwnerSpec::single(owner(number).key()),
        target: Some(shows(number)),
        salt: SALT,
    }
}

/// An operation that is valid on every ledger that does not have it: the
/// announcement of something, by a key of its own.
pub(crate) fn note(state: &State, number: u8) -> SignedOperation {
    let action = Action::RegisterCommit {
        commitment: Commitment::from_bytes([number; 32]),
    };
    sign(state, "", action, &[&owner(number)])
}

/// The key of witness `number`.
pub(crate) fn witness(number: u8) -> NodeSecret {
    NodeSecret::from_seed([200 + number; 32])
}

/// A valid name.
pub(crate) fn name(text: &str) -> Name {
    Name::parse(text).expect("a name")
}

/// A genesis document with this many witnesses.
pub(crate) fn genesis(witnesses: u8) -> Arc<Genesis> {
    let body = GenesisBody {
        note: "unit test".to_owned(),
        witnesses: (0..witnesses)
            .map(|number| witness(number).node_id())
            .collect(),
        epoch_ms: EPOCH_MS,
        open_suffixes: vec!["ai".to_owned(), "tur".to_owned()],
        max_ops: 16,
        max_registrations_per_key_per_day: 5,
        min_recovery_delay_ms: DAY_MS,
        min_commit_age_ms: EPOCH_MS,
        max_commit_age_ms: DAY_MS,
        name_lifetime_ms: 30 * DAY_MS,
        grace_ms: 6 * DAY_MS,
    };
    Arc::new(Genesis::create(body).expect("a genesis document"))
}

/// The last moment of an operation in the tests: of an announcement such that
/// it is valid from the beginning to the end of the first day, of the start of a
/// recovery a day after this time, of everything else for ever.
pub(crate) fn last_moment(action: &Action, at: u64) -> u64 {
    match action {
        Action::RecoveryStart { .. } => at + DAY_MS,
        Action::RegisterCommit { .. } => DAY_MS + 3_600_000,
        _ => FOR_EVER,
    }
}

/// Signs an operation for the state a name has now. An announcement states no
/// name, and what is bound to another operation no version.
pub(crate) fn sign(
    state: &State,
    subject: &str,
    action: Action,
    signers: &[&OwnerSecret],
) -> SignedOperation {
    let last = last_moment(&action, 0);
    sign_at(state, 0, subject, action, last, signers)
}

/// As [`sign`], for the state at a time, and with a last moment.
pub(crate) fn sign_at(
    state: &State,
    at: u64,
    subject: &str,
    action: Action,
    valid_until: u64,
    signers: &[&OwnerSecret],
) -> SignedOperation {
    let subject = match &action {
        Action::RegisterCommit { .. } => None,
        _ => Some(name(subject)),
    };
    // A registration is for a name that nobody has, and says so.
    let existing = !matches!(action, Action::Register { .. });
    let (epoch, version) = subject
        .as_ref()
        .filter(|_| existing)
        .and_then(|subject| state.next_position(subject, at))
        .unwrap_or((0, 0));
    let version = if action.states_no_version() {
        0
    } else {
        version
    };
    let operation = Operation {
        ledger: state.ledger(),
        name: subject,
        epoch,
        version,
        valid_until,
        action,
    };
    SignedOperation::sign(&operation, signers).expect("signed")
}

/// As [`sign`], and verified.
pub(crate) fn signed(
    state: &State,
    subject: &str,
    action: Action,
    signers: &[&OwnerSecret],
) -> VerifiedOperation {
    sign(state, subject, action, signers)
        .verify()
        .expect("good signatures")
}

/// The number of the witness that leads an epoch.
pub(crate) fn leader(genesis: &Genesis, epoch: u64) -> u8 {
    let leader = genesis.leader(epoch);
    (0..genesis.witnesses().len() as u8)
        .find(|&number| witness(number).node_id() == leader)
        .expect("a witness")
}

/// A block of the right leader after a block the chain has, with operations
/// that are valid there.
pub(crate) fn block_after(
    chain: &Chain,
    parent: BlockId,
    height: u64,
    epoch: u64,
    ops: Vec<SignedOperation>,
) -> SignedBlock {
    let genesis = chain.genesis();
    let mut state = chain.state_after(&parent).expect("the parent").clone();
    for operation in &ops {
        let verified = operation.verify().expect("good signatures");
        state
            .apply(&verified, genesis.time_of(epoch), height)
            .expect("a valid operation");
    }
    let block = Block {
        v: 1,
        ledger: genesis.ledger(),
        parent,
        height,
        epoch,
        ops,
        state: state.hash(),
        proposer: genesis.leader(epoch),
    };
    SignedBlock::sign(&witness(leader(genesis, epoch)), &block).expect("signed")
}

/// The block with the votes of so many witnesses besides the leader.
pub(crate) fn certify(
    genesis: &Genesis,
    block: SignedBlock,
    epoch: u64,
    votes: u8,
) -> CertifiedBlock {
    let count = genesis.witnesses().len() as u8;
    let first = leader(genesis, epoch);
    let id = block.id();
    let votes = (1..=votes)
        .map(|offset| {
            let secret = witness((first + offset) % count);
            SignedVote::sign(&secret, genesis.ledger(), epoch, id).expect("signed")
        })
        .collect();
    CertifiedBlock { block, votes }
}
