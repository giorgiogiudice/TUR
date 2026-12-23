// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! A verified state in a file, for the offline commands.
//!
//! The file says which ledger it is from, how far, and what the hash of the
//! state is; whoever reads it computes the hash again. That finds damage. It
//! is no proof that this is the state of the ledger: the file holds no votes,
//! and whoever wrote it could have written anything. Use one that your own
//! follower wrote.

use serde::{Deserialize, Serialize};

use crate::SCHEMA_VERSION;
use crate::block::Genesis;
use crate::chain::Chain;
use crate::codes::{NamesCode, NamesError};
use crate::ids::{BlockId, StateHash};
use crate::record::NameRecord;
use crate::state::{Committed, Registrations, Spent, State};

/// The `kind` of a snapshot.
pub const SNAPSHOT_KIND: &str = "tur-names-state";

/// The state of a ledger after a final block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    schema_version: u32,
    kind: String,
    /// The exact text of the genesis document.
    genesis: String,
    height: u64,
    block: BlockId,
    /// The time of the block, in Unix milliseconds.
    at: u64,
    state_hash: StateHash,
    names: Vec<NameRecord>,
    removed: Vec<NameRecord>,
    registrations: Vec<Registrations>,
    committed: Vec<Committed>,
    spent: Vec<Spent>,
}

/// A snapshot that was read and checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadSnapshot {
    /// The genesis document.
    pub genesis: Genesis,
    /// The height of the block.
    pub height: u64,
    /// The time of the block, in Unix milliseconds.
    pub at: u64,
    /// The names.
    pub state: State,
}

impl Snapshot {
    /// The state after the last final block of a chain.
    pub fn of(chain: &Chain) -> Snapshot {
        let state = chain.final_state();
        Snapshot {
            schema_version: SCHEMA_VERSION,
            kind: SNAPSHOT_KIND.to_owned(),
            genesis: chain.genesis().text().to_owned(),
            height: chain.final_height(),
            block: chain.final_id(),
            at: chain.final_time(),
            state_hash: state.hash(),
            names: state.records().cloned().collect(),
            removed: state.removed().cloned().collect(),
            registrations: state.registrations().copied().collect(),
            committed: state.committed().copied().collect(),
            spent: state.spent().copied().collect(),
        }
    }

    /// The text of the file.
    ///
    /// # Errors
    ///
    /// None in practice.
    pub fn to_text(&self) -> Result<String, NamesError> {
        let mut text = serde_json::to_string_pretty(self)
            .map_err(|_| invalid("it cannot be written as JSON"))?;
        text.push('\n');
        Ok(text)
    }

    /// Reads the text of a file and checks it.
    ///
    /// # Errors
    ///
    /// [`NamesCode::StateInvalid`]; [`NamesCode::GenesisInvalid`].
    pub fn read(text: &str) -> Result<ReadSnapshot, NamesError> {
        let snapshot: Snapshot = serde_json::from_str(text).map_err(|error| {
            invalid(&format!(
                "not of the expected form (line {}, column {})",
                error.line(),
                error.column()
            ))
        })?;
        if snapshot.schema_version != SCHEMA_VERSION || snapshot.kind != SNAPSHOT_KIND {
            return Err(invalid("another version or kind"));
        }
        let genesis = Genesis::parse(&snapshot.genesis)?;
        let state = State::restore(
            &genesis,
            snapshot.names,
            snapshot.removed,
            snapshot.registrations,
            snapshot.committed,
            snapshot.spent,
        )?;
        if state.hash() != snapshot.state_hash {
            return Err(invalid("the content does not have the hash it states"));
        }
        Ok(ReadSnapshot {
            genesis,
            height: snapshot.height,
            at: snapshot.at,
            state,
        })
    }
}

fn invalid(detail: &str) -> NamesError {
    NamesError::new(NamesCode::StateInvalid, detail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::genesis;

    #[test]
    fn a_snapshot_is_checked_when_it_is_read() {
        let chain = Chain::new(genesis(4));
        let text = Snapshot::of(&chain).to_text().expect("written");
        let read = Snapshot::read(&text).expect("read");
        assert_eq!(read.state, *chain.final_state());
        assert_eq!(read.genesis, **chain.genesis());
        assert_eq!((read.height, read.at), (0, 0));

        let hash = chain.final_state_hash().to_string();
        let wrong = text.replace(&hash, &"0".repeat(64));
        let error = Snapshot::read(&wrong).expect_err("a wrong hash");
        assert_eq!(error.code, NamesCode::StateInvalid);
        assert!(Snapshot::read("{}").is_err());
    }
}
