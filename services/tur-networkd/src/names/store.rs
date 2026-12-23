// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! What the ledger of names keeps on the disk.
//!
//! ```text
//! <state>/names/contacts.json                   the addresses of witnesses
//! <state>/names/<ledger>/genesis.json           the genesis document, as it was given
//! <state>/names/<ledger>/submitted.json         operations that are not decided
//! <state>/names/<ledger>/evidence/              proofs that a witness broke the rules
//! <state>/names/<ledger>/follower/finals.jsonl  the final blocks, one in each line
//! <state>/names/<ledger>/follower/open.json     the notarized blocks after them
//! <state>/names/<ledger>/witness/finals.jsonl   the same for the witness,
//! <state>/names/<ledger>/witness/open.json      which has its own copy
//! <state>/names/<ledger>/witness/votes.json     what the witness must not forget
//! ```
//!
//! The state directory is locked by the daemon, so nobody else writes here.
//! Every file is open to its owner only. `submitted.json` can have a
//! registration in it that nobody has seen yet, with its salt, and is as
//! secret as the name.
//!
//! A final block is **appended** and synchronised. Everything else is replaced
//! as a whole ([`write_atomic`]). Every function here returns after the disk has
//! confirmed the write, and the actor sends nothing that depends on it before.
//!
//! # Damage
//!
//! A last line without a line end was being written when the computer stopped.
//! Nothing that depends on it was sent, so it is cut off. Any other damage is
//! reported. A follower then begins anew and fetches everything again. A
//! witness with damaged blocks does not start.
//!
//! `votes.json` is what says that a witness goes on and does not begin. If it
//! is missing or cannot be read, the witness is one that lost its store, no
//! matter what else is there ([`tur_names::witness::Store`]). So nobody writes
//! it before the witness itself does, but for the command `names witness-init`,
//! with which a person says that the node has never voted.

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tur_names::block::CertifiedBlock;
use tur_names::witness::{Evidence, Saved, Stored, VoteRecord};
use tur_names::{Genesis, SignedOperation};
use tur_network::files::{create_private_directory, read_optional, write_atomic};
use tur_network::{NetworkCode, NetworkError};

/// The directory in the state directory.
pub const NAMES_DIRECTORY: &str = "names";

const GENESIS_FILE: &str = "genesis.json";
const SUBMITTED_FILE: &str = "submitted.json";
const FINALS_FILE: &str = "finals.jsonl";
const EVIDENCE_DIRECTORY: &str = "evidence";
const OPEN_FILE: &str = "open.json";
const VOTES_FILE: &str = "votes.json";

/// How many proofs are kept. The first ones stay.
pub const MAX_EVIDENCE: usize = 64;

/// The version of the files that are JSON documents.
const VERSION: u32 = 1;

/// Whose files are meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// Those of the follower.
    Follower,
    /// Those of the witness.
    Witness,
}

impl Part {
    /// The name of the directory.
    pub const fn as_str(self) -> &'static str {
        match self {
            Part::Follower => "follower",
            Part::Witness => "witness",
        }
    }
}

/// A file with a version and one value.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document<T> {
    v: u32,
    value: T,
}

/// The proofs that are on the disk.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EvidenceFiles {
    /// How many there are.
    pub count: usize,
    /// The one for the latest epoch.
    pub newest: Option<PathBuf>,
}

/// The files of one ledger.
#[derive(Debug, Clone)]
pub struct Store {
    directory: PathBuf,
}

impl Store {
    /// The files of this ledger. Creates the directory and keeps the genesis
    /// document there.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnwritable`] and [`NetworkCode::StateUnreadable`].
    pub fn open(state_dir: &Path, genesis: &Genesis) -> Result<Store, NetworkError> {
        let names = state_dir.join(NAMES_DIRECTORY);
        let directory = names.join(genesis.ledger().to_string());
        for part in [Part::Follower, Part::Witness] {
            create_private_directory(&directory.join(part.as_str()))?;
        }
        create_private_directory(&directory.join(EVIDENCE_DIRECTORY))?;
        // The entries of the new directories. Without this a file in one of
        // them could be safe and the directory lost.
        for parent in [state_dir, &names, &directory] {
            File::open(parent)
                .and_then(|open| open.sync_all())
                .map_err(|error| unwritable(parent, error))?;
        }
        let path = directory.join(GENESIS_FILE);
        if read_optional(&path)?.as_deref() != Some(genesis.text()) {
            write_atomic(&path, genesis.text())?;
        }
        Ok(Store { directory })
    }

    fn path(&self, part: Part, file: &str) -> PathBuf {
        self.directory.join(part.as_str()).join(file)
    }

    /// Reads the blocks that were stored. That they are valid is checked by
    /// whoever uses them. The votes are those of a new witness: the real ones
    /// are read with [`Store::load_votes`].
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnreadable`] if a file is damaged.
    pub fn load(&self, part: Part) -> Result<Saved, NetworkError> {
        let finals = read_finals(&self.path(part, FINALS_FILE))?;
        let open: Option<Vec<CertifiedBlock>> = read_document(&self.path(part, OPEN_FILE))?;
        Ok(Saved {
            finals,
            open: open.unwrap_or_default(),
            votes: VoteRecord::default(),
        })
    }

    /// Reads what the witness must not forget. `None` means that there is no
    /// record, so that nobody knows whether it has voted.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnreadable`] if the file is damaged. Then nobody
    /// knows it either.
    pub fn load_votes(&self) -> Result<Option<VoteRecord>, NetworkError> {
        read_document(&self.path(Part::Witness, VOTES_FILE))
    }

    /// Something that a witness of this ledger has left here, if there is
    /// anything: votes, blocks, a proof against another one, or a part of a
    /// file.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnreadable`].
    pub fn trace_of_witness(&self) -> Result<Option<PathBuf>, NetworkError> {
        for name in [Part::Witness.as_str(), EVIDENCE_DIRECTORY] {
            let directory = self.directory.join(name);
            let mut entries =
                fs::read_dir(&directory).map_err(|error| unreadable(&directory, error))?;
            if let Some(entry) = entries.next() {
                let entry = entry.map_err(|error| unreadable(&directory, error))?;
                return Ok(Some(entry.path()));
            }
        }
        Ok(None)
    }

    /// Writes what has to be stored, and returns when the disk has it.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnwritable`]. A witness must then stop.
    pub fn keep(&self, part: Part, stored: &Stored) -> Result<(), NetworkError> {
        match stored {
            Stored::Final(blocks) => append(&self.path(part, FINALS_FILE), blocks),
            Stored::Open(blocks) => write_document(&self.path(part, OPEN_FILE), blocks),
            Stored::Votes(votes) => write_document(&self.path(part, VOTES_FILE), votes),
        }
    }

    /// Replaces all blocks.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnwritable`].
    pub fn rewrite(
        &self,
        part: Part,
        finals: &[CertifiedBlock],
        open: &[CertifiedBlock],
    ) -> Result<(), NetworkError> {
        let path = self.path(part, FINALS_FILE);
        write_atomic(&path, &lines(&path, finals)?)?;
        write_document(&self.path(part, OPEN_FILE), &open)
    }

    /// The operations that were not decided when the daemon stopped.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnreadable`].
    pub fn load_submitted(&self) -> Result<Vec<SignedOperation>, NetworkError> {
        let read = read_document(&self.directory.join(SUBMITTED_FILE))?;
        Ok(read.unwrap_or_default())
    }

    /// Replaces the operations that are not decided.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnwritable`].
    pub fn save_submitted(&self, operations: &[&SignedOperation]) -> Result<(), NetworkError> {
        write_document(&self.directory.join(SUBMITTED_FILE), &operations)
    }

    /// Keeps the proof that a witness signed two things for one epoch: both
    /// statements with their signatures. There is one file for each witness and
    /// epoch, which is never written again, and at most [`MAX_EVIDENCE`] files.
    /// What is beyond that is not kept.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnwritable`] and [`NetworkCode::StateUnreadable`].
    pub fn keep_evidence(&self, evidence: &Evidence) -> Result<(), NetworkError> {
        // The epoch first and always as long, so that the names are in its
        // order.
        let name = format!("{:020}-{}.json", evidence.epoch, evidence.witness);
        let path = self.directory.join(EVIDENCE_DIRECTORY).join(name);
        if path.exists() || self.evidence()?.count >= MAX_EVIDENCE {
            return Ok(());
        }
        write_document(&path, evidence)
    }

    /// Which proofs there are.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnreadable`].
    pub fn evidence(&self) -> Result<EvidenceFiles, NetworkError> {
        let directory = self.directory.join(EVIDENCE_DIRECTORY);
        let entries = fs::read_dir(&directory).map_err(|error| unreadable(&directory, error))?;
        let mut found = EvidenceFiles::default();
        for entry in entries {
            let path = entry.map_err(|error| unreadable(&directory, error))?.path();
            // Not what was left of a write that was interrupted.
            if path.extension().is_none_or(|extension| extension != "json") {
                continue;
            }
            found.count += 1;
            found.newest = found.newest.max(Some(path));
        }
        Ok(found)
    }
}

fn unreadable(path: &Path, detail: impl std::fmt::Display) -> NetworkError {
    NetworkError::new(
        NetworkCode::StateUnreadable,
        format!("{}: {detail}", path.display()),
    )
}

fn unwritable(path: &Path, detail: impl std::fmt::Display) -> NetworkError {
    NetworkError::new(
        NetworkCode::StateUnwritable,
        format!("{}: {detail}", path.display()),
    )
}

/// The value in a file, or `None` if there is no such file.
pub(super) fn read_document<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, NetworkError> {
    let Some(text) = read_optional(path)? else {
        return Ok(None);
    };
    let document: Document<T> =
        serde_json::from_str(&text).map_err(|error| unreadable(path, error))?;
    if document.v != VERSION {
        return Err(unreadable(path, "it is of another version"));
    }
    Ok(Some(document.value))
}

/// Replaces a file by one with this value.
pub(super) fn write_document<T: Serialize>(path: &Path, value: &T) -> Result<(), NetworkError> {
    let document = Document { v: VERSION, value };
    let mut text = serde_json::to_string(&document).map_err(|error| unwritable(path, error))?;
    text.push('\n');
    write_atomic(path, &text)
}

fn lines(path: &Path, blocks: &[CertifiedBlock]) -> Result<String, NetworkError> {
    let mut text = String::new();
    for block in blocks {
        text += &serde_json::to_string(block).map_err(|error| unwritable(path, error))?;
        text.push('\n');
    }
    Ok(text)
}

fn append(path: &Path, blocks: &[CertifiedBlock]) -> Result<(), NetworkError> {
    let text = lines(path, blocks)?;
    if !path.exists() {
        // This also makes the entry in the directory last.
        return write_atomic(path, &text);
    }
    let write = || {
        let mut file = OpenOptions::new().append(true).open(path)?;
        file.write_all(text.as_bytes())?;
        file.sync_data()
    };
    write().map_err(|error| unwritable(path, error))
}

fn read_finals(path: &Path) -> Result<Vec<CertifiedBlock>, NetworkError> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(unreadable(path, error)),
    };
    let whole = bytes
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |end| end + 1);
    if whole < bytes.len() {
        let cut = || {
            let file = OpenOptions::new().write(true).open(path)?;
            file.set_len(whole as u64)?;
            file.sync_all()
        };
        cut().map_err(|error| unwritable(path, error))?;
    }
    bytes[..whole]
        .split_inclusive(|byte| *byte == b'\n')
        .map(|line| serde_json::from_slice(line).map_err(|error| unreadable(path, error)))
        .collect()
}

#[cfg(test)]
mod tests {
    use tur_names::block::{Block, GenesisBody, SignedBlock};
    use tur_names::witness::Statement;
    use tur_names::{BlockId, StateHash};
    use tur_network::NodeSecret;
    use tur_network::files::FILE_MODE;

    use super::*;
    use crate::testing::Scratch;

    fn secret() -> NodeSecret {
        NodeSecret::from_seed([1; 32])
    }

    fn genesis() -> Genesis {
        Genesis::create(GenesisBody {
            note: "a test".to_owned(),
            witnesses: vec![secret().node_id()],
            epoch_ms: 1_000,
            open_suffixes: vec!["alt".to_owned()],
            max_ops: 4,
            max_registrations_per_key_per_day: 4,
            min_recovery_delay_ms: 1_000,
            min_commit_age_ms: 1_000,
            max_commit_age_ms: 100_000,
            name_lifetime_ms: 1_000_000,
            grace_ms: 1_000,
        })
        .expect("a genesis document")
    }

    /// Blocks of the right form. Nothing here looks at what is in them.
    fn block(height: u64) -> CertifiedBlock {
        let zero = "0".repeat(64);
        let block = Block {
            v: 1,
            ledger: genesis().ledger(),
            height,
            epoch: height,
            parent: zero.parse::<BlockId>().expect("an identifier"),
            state: zero.parse::<StateHash>().expect("a hash"),
            proposer: secret().node_id(),
            ops: Vec::new(),
        };
        CertifiedBlock {
            block: SignedBlock::sign(&secret(), &block).expect("signed"),
            votes: Vec::new(),
        }
    }

    fn votes(epoch: u64) -> VoteRecord {
        VoteRecord {
            epoch,
            notarized_height: 3,
            halted: false,
            silent: false,
        }
    }

    /// Everything of the witness.
    fn witness(store: &Store) -> Saved {
        let mut saved = store.load(Part::Witness).expect("read");
        saved.votes = store.load_votes().expect("read").unwrap_or_default();
        saved
    }

    #[test]
    fn what_a_witness_saved_comes_back() {
        let scratch = Scratch::new("names-store");
        let store = Store::open(scratch.path(), &genesis()).expect("opened");
        assert_eq!(witness(&store), Saved::default());
        assert_eq!(store.load_votes(), Ok(None));
        assert_eq!(store.trace_of_witness(), Ok(None));
        let mut saved = Saved::default();
        for stored in [
            Stored::Votes(votes(4)),
            Stored::Final(vec![block(1), block(2)]),
            Stored::Open(vec![block(3), block(4)]),
            Stored::Final(vec![block(3)]),
            Stored::Open(vec![block(4)]),
            Stored::Votes(votes(5)),
        ] {
            store.keep(Part::Witness, &stored).expect("kept");
            saved.store(stored);
            let again = Store::open(scratch.path(), &genesis()).expect("opened");
            assert_eq!(witness(&again), saved);
            assert!(again.trace_of_witness().expect("read").is_some());
        }
        // The follower has files of its own.
        assert_eq!(store.load(Part::Follower), Ok(Saved::default()));
        store
            .rewrite(Part::Witness, &[block(1)], &[])
            .expect("written");
        let read = witness(&store);
        assert_eq!(read.finals, vec![block(1)]);
        assert_eq!(read.open, Vec::new());
        assert_eq!(read.votes, votes(5));
    }

    #[test]
    fn proofs_are_kept_once_and_not_without_end() {
        let scratch = Scratch::new("names-evidence");
        let store = Store::open(scratch.path(), &genesis()).expect("opened");
        assert_eq!(store.evidence(), Ok(EvidenceFiles::default()));
        let evidence = |epoch: u64, second: u64| Evidence {
            witness: secret().node_id(),
            epoch,
            first: Statement::Proposal {
                block: block(1).block,
            },
            second: Statement::Proposal {
                block: block(second).block,
            },
        };
        store.keep_evidence(&evidence(100, 2)).expect("kept");
        store.keep_evidence(&evidence(9, 2)).expect("kept");
        // The same witness and epoch: the first proof stays.
        store.keep_evidence(&evidence(100, 3)).expect("no failure");
        let found = store.evidence().expect("listed");
        assert_eq!(found.count, 2);
        let newest = found.newest.expect("a file");
        let read = read_document::<Evidence>(&newest).expect("read");
        assert_eq!(read, Some(evidence(100, 2)));
        for epoch in 0..200 {
            store.keep_evidence(&evidence(epoch, 2)).expect("kept");
        }
        let again = Store::open(scratch.path(), &genesis()).expect("opened");
        let found = again.evidence().expect("listed");
        assert_eq!(found.count, MAX_EVIDENCE);
        assert_eq!(found.newest, Some(newest));
    }

    #[test]
    fn a_line_that_was_not_finished_is_cut_off() {
        let scratch = Scratch::new("names-unfinished");
        let store = Store::open(scratch.path(), &genesis()).expect("opened");
        let kept = Stored::Final(vec![block(1)]);
        store.keep(Part::Follower, &kept).expect("kept");
        let path = store.path(Part::Follower, FINALS_FILE);
        let mut text = fs::read_to_string(&path).expect("read");
        text += "{\"block\":";
        fs::write(&path, text).expect("written");
        let read = store.load(Part::Follower).expect("read");
        assert_eq!(read.finals, vec![block(1)]);
        // The next one begins in a line of its own.
        let next = Stored::Final(vec![block(2)]);
        store.keep(Part::Follower, &next).expect("kept");
        let read = store.load(Part::Follower).expect("read");
        assert_eq!(read.finals, vec![block(1), block(2)]);
    }

    #[test]
    fn damage_is_reported() {
        let scratch = Scratch::new("names-damaged");
        let store = Store::open(scratch.path(), &genesis()).expect("opened");
        for stored in [
            Stored::Final(vec![block(1)]),
            Stored::Open(vec![block(2)]),
            Stored::Votes(votes(2)),
        ] {
            store.keep(Part::Witness, &stored).expect("kept");
        }
        for file in [FINALS_FILE, OPEN_FILE] {
            let path = store.path(Part::Witness, file);
            let good = fs::read(&path).expect("read");
            for bad in [&b"nonsense\n"[..], &b"{}\n"[..], &b"\xff\xfe\n"[..]] {
                fs::write(&path, bad).expect("written");
                let error = store.load(Part::Witness).expect_err("damaged");
                assert_eq!(error.code, NetworkCode::StateUnreadable, "{file}");
            }
            fs::write(&path, good).expect("written");
        }
        assert!(store.load(Part::Witness).is_ok());
        // The votes on their own, because without them the blocks are still
        // good.
        assert_eq!(store.load_votes(), Ok(Some(votes(2))));
        let path = store.path(Part::Witness, VOTES_FILE);
        fs::write(&path, "nonsense\n").expect("written");
        let error = store.load_votes().expect_err("damaged");
        assert_eq!(error.code, NetworkCode::StateUnreadable);
        fs::remove_file(&path).expect("removed");
        assert_eq!(store.load_votes(), Ok(None));
        let blocks = store.load(Part::Witness).expect("read");
        assert_eq!(blocks.finals, vec![block(1)]);
    }

    #[test]
    fn everything_is_open_to_its_owner_only() {
        use std::os::unix::fs::PermissionsExt;

        let scratch = Scratch::new("names-modes");
        let store = Store::open(scratch.path(), &genesis()).expect("opened");
        store.save_submitted(&[]).expect("saved");
        assert_eq!(store.load_submitted(), Ok(Vec::new()));
        let kept = Stored::Final(vec![block(1)]);
        store.keep(Part::Follower, &kept).expect("kept");
        for path in [
            store.directory.join(SUBMITTED_FILE),
            store.directory.join(GENESIS_FILE),
            store.path(Part::Follower, FINALS_FILE),
        ] {
            let mode = fs::metadata(&path).expect("there").permissions().mode();
            assert_eq!(mode & 0o777, FILE_MODE, "{}", path.display());
        }
    }
}
