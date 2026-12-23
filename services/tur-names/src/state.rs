// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The names, and what every operation does to them.
//!
//! [`State::apply`] is a pure function of the state, the operation and the
//! time and height of the block. It reads no clock, cannot panic on any input
//! and changes nothing if it refuses. So whoever applies the same blocks has
//! the same state and the same [`State::hash`].
//!
//! # Who may do what
//!
//! | Operation | Signed by |
//! |---|---|
//! | `register-commit` | anybody |
//! | `register` | the new owner |
//! | `set-target` | the owner, an administrator with `target`, the manager of a delegated name |
//! | `set-admin`, `remove-admin`, `set-recovery` | the owner |
//! | `rotate-owner` | the owner, and the new keys |
//! | `transfer-start`, `transfer-cancel` | the owner |
//! | `transfer-accept`, `transfer-decline` | the recipient |
//! | `recovery-start` | the recovery keys, and the new owner |
//! | `recovery-finish` | the recovery keys |
//! | `recovery-cancel` | the owner |
//! | `subname-create` | the owner; for a new delegated name also an administrator with `subnames` |
//! | `subname-remove`, `subname-release` | the owner |
//!
//! A signature by any other key makes the operation invalid, also if enough
//! of the right ones are there. Of everybody named here as many keys have to
//! sign as their number says. Nobody becomes the owner of a name that exists
//! without having signed for it, so a mistyped key cannot swallow a name. The
//! owner of a new independent name below another is the one exception.
//!
//! # Time
//!
//! All times are the time of the block that holds the operation. Every limit
//! includes its last moment: an operation with `valid_until` 1000 is valid at
//! 1000 and not at 1001. A recovery can be finished from `ready_at` on.
//!
//! # Registering a name
//!
//! A name is announced before it is registered: `register-commit` puts a hash
//! on the ledger that hides the name ([`crate::op::commitment`]), and
//! `register` is valid only if the hash of its name, owner and salt has been
//! there for at least the shortest and at most the longest age of the genesis
//! document. Without that, whoever sees a registration before it is final
//! could take the name first, and every witness sees it.
//!
//! A commitment is removed when it is used, or when it is too old and the next
//! commitment or registration comes. It counts for the owner it was made for,
//! no matter who signed it: if somebody copies it, that changes nothing. The
//! first one stays, so nobody can make it young again by repeating it. The
//! daily limit of a key counts its commitments.
//!
//! An applied commitment operation is remembered until its last valid moment
//! and refused until then, so nobody can use up the limit of somebody else by
//! sending it again. That moment is at most the longest age of a commitment and
//! [`COMMIT_MARGIN_MS`] after the block, which bounds what is remembered.
//!
//! # A pending transfer
//!
//! While a name is offered, everything is refused but the answer of the
//! recipient, the cancellation, and a recovery, no matter who asks for it.
//! This holds for the delegated names below and for everything the name could
//! do with them as well, because they are part of what is offered.
//!
//! An offer that is out of time counts as absent. The next operation on the
//! name, or on a delegated name below it, removes it, says so in the history
//! and **raises the version** of the name and of every delegated name below it,
//! before it does what it is for. So that operation has to state the raised
//! version ([`State::next_position`]). If an offer is cancelled or declined,
//! the versions of the delegated names rise as well. In this way nothing that
//! was refused because of an offer becomes valid when the offer is over: who
//! signed it has to sign again.
//!
//! The answers to an offer are valid for the offer and the ownership epoch they
//! name, whatever the version. A recovery that is started and cancelled again
//! changes the version, and a signed acceptance stays valid.
//!
//! # Names that were removed
//!
//! A delegated name that is removed is remembered. If the name is created
//! again, its epoch and version go on from where they were, and so does its
//! history. Otherwise what was signed for the old one would be valid for the
//! new one.
//!
//! # The state hash
//!
//! SHA-256 over, in the encoding of [`crate::ids`]: the text
//! `tur-names/state/1` and a zero byte; the ledger; the number of names, and
//! for each, **in the order of the bytes of its identifier**, the identifier
//! and [`NameRecord::digest`]; the same for the removed names; the number of
//! keys that announced something on the last day with an announcement, and for
//! each, in the order of the keys, the key, the day and the count; the number
//! of commitments, and for each, in the order of their bytes, the commitment,
//! the operation, the time and the height; the number of remembered commitment
//! operations, and for each, in the order of their identifiers, the
//! identifier, the last valid moment and the height.

use std::collections::BTreeMap;
use std::mem;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::block::Genesis;
use crate::codes::{NamesCode, NamesError};
use crate::ids::{Commitment, Hasher, HistoryHash, LedgerId, NameId, OpId, Salt, StateHash};
use crate::name::Name;
use crate::op::{
    Action, Operation, Permission, SubnameMode, Target, TargetChoice, VerifiedOperation, commitment,
};
use crate::owner::{OwnerKey, OwnerSpec};
use crate::record::{Admin, Change, HistoryEntry, Mode, NameRecord, PendingRecovery, Transfer};

/// The most administrators of one name.
pub const MAX_ADMINS: usize = 16;

/// One day of the ledger, in milliseconds.
pub const DAY_MS: u64 = 86_400_000;

/// How long after the longest age of a commitment its operation can still be
/// valid, in milliseconds. It allows for clocks that differ.
pub const COMMIT_MARGIN_MS: u64 = 3_600_000;

/// What the genesis document says about names.
#[derive(Debug, PartialEq, Eq)]
struct Rules {
    ledger: LedgerId,
    open_suffixes: Vec<String>,
    max_registrations: u32,
    min_recovery_delay_ms: u64,
    min_commit_age_ms: u64,
    max_commit_age_ms: u64,
}

/// A record and its hash.
#[derive(Debug, PartialEq, Eq)]
struct Kept {
    record: NameRecord,
    digest: [u8; 32],
}

impl Kept {
    fn new(record: NameRecord) -> Arc<Kept> {
        let digest = record.digest();
        Arc::new(Kept { record, digest })
    }
}

/// How many names a key announced on a day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Registrations {
    /// The key that signed them.
    pub key: OwnerKey,
    /// The day, counted from 1 January 1970.
    pub day: u64,
    /// How many.
    pub count: u32,
}

/// A name that was announced and is not registered yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Committed {
    /// The announcement.
    pub commitment: Commitment,
    /// The operation that recorded it.
    pub operation: OpId,
    /// When it was recorded, in Unix milliseconds.
    pub at: u64,
    /// The height of the block.
    pub height: u64,
}

/// A commitment operation that was applied. It is remembered until its last
/// valid moment, so that it counts once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spent {
    /// The operation.
    pub operation: OpId,
    /// Its last valid moment, in Unix milliseconds.
    pub valid_until: u64,
    /// The height of its block.
    pub height: u64,
}

/// What an operation did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    /// The operation.
    pub operation: OpId,
    /// The name it was for, if it named one.
    pub name: Option<Name>,
    /// Every record it changed, the name's own first.
    pub changed: Vec<NameId>,
}

/// The names below a name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Below<'a> {
    /// The delegated names. They are part of the name, and whoever gets it
    /// gets them.
    pub included: Vec<&'a NameRecord>,
    /// All others, at any depth. They have owners of their own, and a transfer
    /// of the name does **not** include them. The owner of the name can neither
    /// change nor remove them.
    pub not_included: Vec<&'a NameRecord>,
}

/// Whether an operation is valid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// It can be applied now.
    Valid,
    /// It cannot be applied now, but may be later as it is.
    NotYet(NamesError),
    /// It can never be applied.
    Never(NamesError),
}

/// All names of a ledger after some block.
///
/// A copy is cheap: the records are shared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    rules: Arc<Rules>,
    records: BTreeMap<NameId, Arc<Kept>>,
    removed: BTreeMap<NameId, Arc<Kept>>,
    registrations: BTreeMap<OwnerKey, Registrations>,
    committed: BTreeMap<Commitment, Committed>,
    spent: BTreeMap<OpId, Spent>,
}

/// The changes of one operation, computed before any of them is made.
#[derive(Default)]
struct Plan {
    keep: Vec<NameRecord>,
    remove: Option<NameRecord>,
    commit: Option<Commitment>,
    reveal: Option<Commitment>,
}

/// What every history entry of one operation has in common.
struct Step<'a> {
    operation: OpId,
    signers: &'a [OwnerKey],
    at: u64,
    height: u64,
}

fn refuse<T>(code: NamesCode, detail: impl Into<String>) -> Result<T, NamesError> {
    Err(NamesError::new(code, detail))
}

fn raised(counter: u64) -> Result<u64, NamesError> {
    match counter.checked_add(1) {
        Some(next) => Ok(next),
        None => refuse(NamesCode::CounterExhausted, "the counter is at its end"),
    }
}

impl Step<'_> {
    fn write(&self, record: &mut NameRecord, change: Change) {
        record.write(HistoryEntry {
            at: self.at,
            height: self.height,
            operation: self.operation,
            signers: self.signers.to_vec(),
            epoch: record.epoch,
            version: record.version,
            change,
        });
    }

    /// Raises the version and writes the change into the history.
    fn change(&self, record: &mut NameRecord, change: Change) -> Result<(), NamesError> {
        record.version = raised(record.version)?;
        self.write(record, change);
        Ok(())
    }

    /// Whether the owner signed, or else one administrator with a permission.
    fn owner_or_admin(
        &self,
        record: &NameRecord,
        permission: Permission,
    ) -> Result<(), NamesError> {
        let Err(refusal) = record.owner.authorises(self.signers) else {
            return Ok(());
        };
        let [signer] = self.signers else {
            return Err(refusal);
        };
        let Some(admin) = record.admin(signer) else {
            return Err(refusal);
        };
        if !admin.permissions.contains(&permission) {
            return refuse(
                NamesCode::PermissionMissing,
                format!("{signer} lacks the permission {permission}"),
            );
        }
        if self.at > admin.until {
            return refuse(
                NamesCode::AdminExpired,
                format!("{signer} was appointed until {}", admin.until),
            );
        }
        Ok(())
    }

    /// Whether the owner signed. An administrator is told that this is not
    /// for administrators.
    fn owner_only(&self, record: &NameRecord) -> Result<(), NamesError> {
        let Err(refusal) = record.owner.authorises(self.signers) else {
            return Ok(());
        };
        if let [signer] = self.signers
            && record.admin(signer).is_some()
            && refusal.code == NamesCode::NotAuthorised
        {
            return refuse(NamesCode::PermissionMissing, "this is for the owner only");
        }
        Err(refusal)
    }

    /// The signers without those that are there for the new owner only.
    fn without(&self, new_owner: &OwnerSpec, present: &OwnerSpec) -> Vec<OwnerKey> {
        let counts = |key: &OwnerKey| present.contains(key) || !new_owner.contains(key);
        self.signers.iter().copied().filter(counts).collect()
    }

    /// Whether the new owner signed as well, which proves that somebody has
    /// the keys.
    fn proved(&self, new_owner: &OwnerSpec) -> Result<(), NamesError> {
        let signed = self.signers.iter().filter(|key| new_owner.contains(key));
        let (signed, needed) = (signed.count(), usize::from(new_owner.threshold()));
        if signed < needed {
            return refuse(
                NamesCode::NewOwnerUnproven,
                format!("{signed} of {needed} signatures of the new owner"),
            );
        }
        Ok(())
    }
}

/// Refuses while the name is offered to somebody.
fn not_offered(record: &NameRecord) -> Result<(), NamesError> {
    match &record.pending_transfer {
        Some(transfer) => refuse(
            NamesCode::TransferPending,
            format!("transfer {} waits for an answer", transfer.id),
        ),
        None => Ok(()),
    }
}

/// Refuses while a recovery is pending.
fn not_recovering(record: &NameRecord) -> Result<(), NamesError> {
    match &record.pending_recovery {
        Some(recovery) => refuse(
            NamesCode::RecoveryPending,
            format!("a recovery is ready at {}", recovery.ready_at),
        ),
        None => Ok(()),
    }
}

/// The offer an answer is about.
fn offer(record: &NameRecord, id: &OpId) -> Result<Transfer, NamesError> {
    if let Some(transfer) = &record.pending_transfer
        && transfer.id == *id
    {
        return Ok(transfer.clone());
    }
    let ran_out = |entry: &HistoryEntry| entry.change == Change::TransferExpired { transfer: *id };
    if record.history.iter().any(ran_out) {
        return refuse(
            NamesCode::TransferExpired,
            format!("{id} was not accepted in time"),
        );
    }
    // The answer can be here before the offer is. Which of these codes it is
    // decides only whether somebody keeps the answer, not whether it is valid.
    if record.history.iter().any(|entry| entry.operation == *id) {
        refuse(NamesCode::TransferNone, format!("{id} is not pending"))
    } else {
        refuse(NamesCode::OpAhead, format!("{id} is not recorded"))
    }
}

impl State {
    /// A ledger without names.
    pub fn new(genesis: &Genesis) -> State {
        State {
            rules: Arc::new(Rules {
                ledger: genesis.ledger(),
                open_suffixes: genesis.body().open_suffixes.clone(),
                max_registrations: genesis.body().max_registrations_per_key_per_day,
                min_recovery_delay_ms: genesis.body().min_recovery_delay_ms,
                min_commit_age_ms: genesis.body().min_commit_age_ms,
                max_commit_age_ms: genesis.body().max_commit_age_ms,
            }),
            records: BTreeMap::new(),
            removed: BTreeMap::new(),
            registrations: BTreeMap::new(),
            committed: BTreeMap::new(),
            spent: BTreeMap::new(),
        }
    }

    /// The state with these records, as [`State::records`],
    /// [`State::removed`], [`State::registrations`], [`State::committed`] and
    /// [`State::spent`] gave them.
    ///
    /// # Errors
    ///
    /// [`NamesCode::StateInvalid`] if something is there twice, or a record has
    /// the identifier of another name or a history that does not go with its
    /// hash. The caller compares the hash of the state.
    pub fn restore(
        genesis: &Genesis,
        records: Vec<NameRecord>,
        removed: Vec<NameRecord>,
        registrations: Vec<Registrations>,
        committed: Vec<Committed>,
        spent: Vec<Spent>,
    ) -> Result<State, NamesError> {
        let mut state = State::new(genesis);
        for (list, map) in [(records, &mut state.records), (removed, &mut state.removed)] {
            for record in list {
                let id = record.id;
                if record.name.id(&state.rules.ledger) != id {
                    return refuse(
                        NamesCode::StateInvalid,
                        format!("{} has a wrong identifier", record.name),
                    );
                }
                if !record.history_is_whole() {
                    return refuse(
                        NamesCode::StateInvalid,
                        format!("the history of {} is not whole", record.name),
                    );
                }
                if map.insert(id, Kept::new(record)).is_some() {
                    return refuse(NamesCode::StateInvalid, format!("{id} is there twice"));
                }
            }
        }
        for one in registrations {
            if state.registrations.insert(one.key, one).is_some() {
                return refuse(NamesCode::StateInvalid, "a count is there twice");
            }
        }
        for one in committed {
            if state.committed.insert(one.commitment, one).is_some() {
                return refuse(NamesCode::StateInvalid, "a commitment is there twice");
            }
        }
        for one in spent {
            if state.spent.insert(one.operation, one).is_some() {
                return refuse(NamesCode::StateInvalid, "an operation is there twice");
            }
        }
        Ok(state)
    }

    /// The ledger.
    pub fn ledger(&self) -> LedgerId {
        self.rules.ledger
    }

    /// The record of a name that exists.
    pub fn record(&self, name: &Name) -> Option<&NameRecord> {
        self.record_by_id(&name.id(&self.rules.ledger))
    }

    /// The record with this identifier, if the name exists.
    pub fn record_by_id(&self, id: &NameId) -> Option<&NameRecord> {
        self.records.get(id).map(|kept| &kept.record)
    }

    /// What happened to a name, oldest first. Also for a name that was removed.
    pub fn history(&self, name: &Name) -> Option<&[HistoryEntry]> {
        let id = name.id(&self.rules.ledger);
        self.records
            .get(&id)
            .or_else(|| self.removed.get(&id))
            .map(|kept| kept.record.history.as_slice())
    }

    /// The height of the block that applied an operation to a name.
    pub fn applied_at(&self, name: &Name, operation: &OpId) -> Option<u64> {
        self.history(name)?
            .iter()
            .find(|entry| entry.operation == *operation)
            .map(|entry| entry.height)
    }

    /// The names that exist, in the order of their identifiers.
    pub fn records(&self) -> impl Iterator<Item = &NameRecord> {
        self.records.values().map(|kept| &kept.record)
    }

    /// The names that were removed, in the order of their identifiers.
    pub fn removed(&self) -> impl Iterator<Item = &NameRecord> {
        self.removed.values().map(|kept| &kept.record)
    }

    /// How many names the keys announced on the last day with an announcement,
    /// in the order of the keys.
    pub fn registrations(&self) -> impl Iterator<Item = &Registrations> {
        self.registrations.values()
    }

    /// The commitments that wait for their registration, in the order of their
    /// bytes. Some may be too old by now.
    pub fn committed(&self) -> impl Iterator<Item = &Committed> {
        self.committed.values()
    }

    /// The record of a commitment.
    pub fn commitment(&self, commitment: &Commitment) -> Option<&Committed> {
        self.committed.get(commitment)
    }

    /// The commitment operations that were applied and could still be valid,
    /// in the order of their identifiers.
    pub fn spent(&self) -> impl Iterator<Item = &Spent> {
        self.spent.values()
    }

    /// The height of the block that applied a commitment operation, for as
    /// long as it is remembered.
    pub fn spent_at(&self, operation: &OpId) -> Option<u64> {
        self.spent.get(operation).map(|one| one.height)
    }

    /// From when on the announcement of a registration is old enough. `None`
    /// if no announcement for it counts at this time, or if the operation is no
    /// registration.
    pub fn ready_at(&self, operation: &VerifiedOperation, at: u64) -> Option<u64> {
        let operation = operation.operation();
        let (Some(name), Action::Register { owner, salt, .. }) =
            (&operation.name, &operation.action)
        else {
            return None;
        };
        let reveal = commitment(&self.rules.ledger, name, owner, salt);
        self.committed
            .get(&reveal)
            .filter(|one| self.counts(one, at))
            .map(|one| one.at.saturating_add(self.rules.min_commit_age_ms))
    }

    /// The names below a name, by what a transfer of it includes, each list in
    /// the order of the names.
    pub fn below(&self, name: &Name) -> Below<'_> {
        let id = name.id(&self.rules.ledger);
        let mut below = Below::default();
        for record in self.records().filter(|record| record.name.is_below(name)) {
            if record.mode == Mode::Delegated && record.parent == Some(id) {
                below.included.push(record);
            } else {
                below.not_included.push(record);
            }
        }
        for list in [&mut below.included, &mut below.not_included] {
            list.sort_unstable_by(|one, other| one.name.as_str().cmp(other.name.as_str()));
        }
        below
    }

    /// The hash of the whole state. The documentation of this module defines
    /// it.
    pub fn hash(&self) -> StateHash {
        let mut hasher = Hasher::new("tur-names/state/1");
        hasher.fixed(self.rules.ledger.as_bytes());
        for map in [&self.records, &self.removed] {
            hasher.length(map.len());
            for (id, kept) in map {
                hasher.fixed(id.as_bytes());
                hasher.fixed(&kept.digest);
            }
        }
        hasher.length(self.registrations.len());
        for (key, one) in &self.registrations {
            key.put(&mut hasher);
            hasher.number(one.day);
            hasher.number(u64::from(one.count));
        }
        hasher.length(self.committed.len());
        for (commitment, one) in &self.committed {
            hasher.fixed(commitment.as_bytes());
            hasher.fixed(one.operation.as_bytes());
            hasher.number(one.at);
            hasher.number(one.height);
        }
        hasher.length(self.spent.len());
        for (operation, one) in &self.spent {
            hasher.fixed(operation.as_bytes());
            hasher.number(one.valid_until);
            hasher.number(one.height);
        }
        StateHash::from_bytes(hasher.finish())
    }

    /// Whether an operation could be applied at a time.
    ///
    /// # Errors
    ///
    /// Those of [`State::apply`].
    pub fn check(&self, operation: &VerifiedOperation, at: u64) -> Result<(), NamesError> {
        self.plan(operation, at, 0).map(|_| ())
    }

    /// As [`State::check`], and whether a refusal is for good.
    ///
    /// "For good" is true as long as `at` is not later than the block that
    /// would hold the operation.
    pub fn judge(&self, operation: &VerifiedOperation, at: u64) -> Verdict {
        match self.check(operation, at) {
            Ok(()) => Verdict::Valid,
            Err(error) if error.code.may_pass() => Verdict::NotYet(error),
            Err(error) => Verdict::Never(error),
        }
    }

    /// Applies an operation as part of the block with this time and height.
    ///
    /// # Errors
    ///
    /// The code says which rule it breaks; nothing has changed then.
    pub fn apply(
        &mut self,
        operation: &VerifiedOperation,
        at: u64,
        height: u64,
    ) -> Result<Applied, NamesError> {
        let plan = self.plan(operation, at, height)?;
        let mut changed: Vec<NameId> = Vec::new();
        for record in plan.keep {
            changed.push(record.id);
            self.removed.remove(&record.id);
            self.records.insert(record.id, Kept::new(record));
        }
        if let Some(record) = plan.remove {
            changed.push(record.id);
            self.records.remove(&record.id);
            self.removed.insert(record.id, Kept::new(record));
        }
        if plan.commit.is_some() || plan.reveal.is_some() {
            let longest = self.rules.max_commit_age_ms;
            self.committed
                .retain(|_, one| at.saturating_sub(one.at) <= longest);
        }
        if let Some(used) = plan.reveal {
            self.committed.remove(&used);
        }
        if let Some(commitment) = plan.commit {
            self.committed.insert(
                commitment,
                Committed {
                    commitment,
                    operation: operation.id(),
                    at,
                    height,
                },
            );
            self.spent.retain(|_, one| at <= one.valid_until);
            self.spent.insert(
                operation.id(),
                Spent {
                    operation: operation.id(),
                    valid_until: operation.operation().valid_until,
                    height,
                },
            );
            let day = at / DAY_MS;
            self.registrations.retain(|_, one| one.day == day);
            for &key in operation.signers() {
                let one =
                    self.registrations
                        .entry(key)
                        .or_insert(Registrations { key, day, count: 0 });
                one.count = one.count.saturating_add(1);
            }
        }
        Ok(Applied {
            operation: operation.id(),
            name: operation.operation().name.clone(),
            changed,
        })
    }

    /// The record an operation is for, if the operation was made for the
    /// epoch and version it has.
    fn position(&self, name: &Name, operation: &Operation) -> Result<&NameRecord, NamesError> {
        let id = name.id(&self.rules.ledger);
        let Some(kept) = self.records.get(&id) else {
            if let Some(old) = self.removed.get(&id)
                && operation.epoch <= old.record.epoch
            {
                return refuse(NamesCode::OpWrongEpoch, format!("{name} was removed"));
            }
            return refuse(NamesCode::NameUnknown, format!("{name} is not registered"));
        };
        let record = &kept.record;
        let ahead = |what: &str, made_for: u64, current: u64| {
            refuse(
                NamesCode::OpAhead,
                format!("made for {what} {made_for}, and it is {current}"),
            )
        };
        if operation.epoch < record.epoch {
            return refuse(
                NamesCode::OpWrongEpoch,
                format!(
                    "made for epoch {}, and it is {}",
                    operation.epoch, record.epoch
                ),
            );
        }
        if operation.epoch > record.epoch {
            return ahead("epoch", operation.epoch, record.epoch);
        }
        if operation.action.answers_offer() {
            // It is bound to the offer. That there is one way to say so keeps
            // the identifier of an answer the same for everybody.
            if operation.version != 0 {
                return refuse(
                    NamesCode::OpMalformed,
                    "an answer to an offer is for version 0",
                );
            }
            return Ok(record);
        }
        if operation.version < record.version {
            return refuse(
                NamesCode::OpWrongVersion,
                format!(
                    "made for version {}, and it is {}",
                    operation.version, record.version
                ),
            );
        }
        if operation.version > record.version {
            return ahead("version", operation.version, record.version);
        }
        Ok(record)
    }

    fn plan(&self, verified: &VerifiedOperation, at: u64, height: u64) -> Result<Plan, NamesError> {
        let operation = verified.operation();
        if operation.ledger != self.rules.ledger {
            return refuse(
                NamesCode::OpWrongLedger,
                format!("it is for ledger {}", operation.ledger),
            );
        }
        if at > operation.valid_until {
            return refuse(
                NamesCode::OpExpired,
                format!("valid until {}, and it is {at}", operation.valid_until),
            );
        }
        let step = Step {
            operation: verified.id(),
            signers: verified.signers(),
            at,
            height,
        };
        let name = match (&operation.name, &operation.action) {
            (None, Action::RegisterCommit { commitment }) => {
                return self.plan_commitment(operation, &step, *commitment);
            }
            (None, _) => return refuse(NamesCode::OpMalformed, "it states no name"),
            (Some(_), Action::RegisterCommit { .. }) => {
                return refuse(NamesCode::OpMalformed, "an announcement states no name");
            }
            (Some(name), _) => name,
        };
        if let Action::Register {
            owner,
            target,
            salt,
        } = &operation.action
        {
            return self.plan_registration(name, operation, &step, owner, *target, salt);
        }

        let settled = self.settled(name, &step)?;
        if settled.is_empty() {
            return self.plan_change(name, operation, &step);
        }
        let mut state = self.clone();
        for record in &settled {
            state.records.insert(record.id, Kept::new(record.clone()));
        }
        let mut plan = state.plan_change(name, operation, &step)?;
        for record in settled {
            let changed = |other: &NameRecord| other.id == record.id;
            if !plan.keep.iter().chain(&plan.remove).any(changed) {
                plan.keep.push(record);
            }
        }
        Ok(plan)
    }

    /// The name whose offer covers a name: the name above for a delegated one,
    /// and the name itself for every other.
    fn offered_with<'a>(&'a self, record: &'a NameRecord) -> &'a NameRecord {
        if record.mode != Mode::Delegated {
            return record;
        }
        let above = record.parent.and_then(|id| self.records.get(&id));
        above.map_or(record, |above| &above.record)
    }

    /// The epoch and version that the next operation on a name has to state at
    /// a time, or `None` if the name does not exist.
    ///
    /// The version is the one of the record, or one more if an offer has run
    /// out of time and nobody has touched the name since.
    pub fn next_position(&self, name: &Name, at: u64) -> Option<(u64, u64)> {
        let record = self.record(name)?;
        let offer = &self.offered_with(record).pending_transfer;
        let overdue = offer.as_ref().is_some_and(|offer| at > offer.expires_at);
        let version = record.version.saturating_add(u64::from(overdue));
        Some((record.epoch, version))
    }

    /// The records that time alone has changed when an operation touches a
    /// name: those that belong to an offer that ran out of time.
    fn settled(&self, name: &Name, step: &Step<'_>) -> Result<Vec<NameRecord>, NamesError> {
        let Some(record) = self.record(name) else {
            return Ok(Vec::new());
        };
        let mut above = self.offered_with(record).clone();
        let overdue = above
            .pending_transfer
            .take_if(|transfer| step.at > transfer.expires_at);
        let Some(late) = overdue else {
            return Ok(Vec::new());
        };
        let transfer = late.id;
        step.change(&mut above, Change::TransferExpired { transfer })?;
        let mut settled = self.offer_ended(&above, transfer, step)?;
        settled.insert(0, above);
        Ok(settled)
    }

    /// The delegated names below a name whose offer ended without a new owner,
    /// with a raised version.
    fn offer_ended(
        &self,
        above: &NameRecord,
        transfer: OpId,
        step: &Step<'_>,
    ) -> Result<Vec<NameRecord>, NamesError> {
        let mut changed: Vec<NameRecord> = Vec::new();
        for below in self.part_of(above) {
            let mut below = below.clone();
            step.change(&mut below, Change::OfferEnded { transfer })?;
            changed.push(below);
        }
        Ok(changed)
    }

    /// The delegated names below a name.
    fn part_of<'a>(&'a self, above: &NameRecord) -> impl Iterator<Item = &'a NameRecord> + use<'a> {
        let id = above.id;
        self.records()
            .filter(move |record| record.mode == Mode::Delegated && record.parent == Some(id))
    }

    /// What an operation changes at a name that exists.
    fn plan_change(
        &self,
        name: &Name,
        operation: &Operation,
        step: &Step<'_>,
    ) -> Result<Plan, NamesError> {
        let at = step.at;
        let mut record = self.position(name, operation)?.clone();
        let mut plan = Plan::default();
        if record.mode == Mode::Delegated && !matches!(operation.action, Action::SetTarget { .. }) {
            return refuse(
                NamesCode::DelegatedOnly,
                format!("{} belongs to the name above it", record.name),
            );
        }

        match &operation.action {
            // Handled above. The name exists, so it is taken.
            Action::RegisterCommit { .. } | Action::Register { .. } => {
                return refuse(NamesCode::NameTaken, format!("{} is taken", record.name));
            }
            Action::SetTarget { target } => {
                self.may_set_target(&record, step)?;
                let before = mem::replace(&mut record.target, *target);
                let after = *target;
                step.change(&mut record, Change::TargetSet { before, after })?;
            }
            Action::SetAdmin {
                key,
                permissions,
                until,
            } => {
                step.owner_only(&record)?;
                not_offered(&record)?;
                let admin = Admin {
                    key: *key,
                    permissions: permissions.clone(),
                    until: *until,
                };
                appoint(&mut record, &admin, at)?;
                step.change(&mut record, Change::AdminSet { admin })?;
            }
            Action::RemoveAdmin { key } => {
                step.owner_only(&record)?;
                not_offered(&record)?;
                if record.admin(key).is_none() {
                    return refuse(NamesCode::AdminUnknown, format!("{key} is not one"));
                }
                record.admins.retain(|admin| admin.key != *key);
                step.change(&mut record, Change::AdminRemoved { key: *key })?;
            }
            Action::SetRecovery { recovery } => {
                step.owner_only(&record)?;
                not_offered(&record)?;
                not_recovering(&record)?;
                let least = self.rules.min_recovery_delay_ms;
                if let Some(chosen) = recovery
                    && chosen.delay_ms < least
                {
                    return refuse(
                        NamesCode::RecoveryDelayTooShort,
                        format!("{} ms, the least is {least} ms", chosen.delay_ms),
                    );
                }
                record.recovery = recovery.clone();
                let recovery = recovery.clone();
                step.change(&mut record, Change::RecoverySet { recovery })?;
            }
            Action::RotateOwner { new_owner } => {
                let present = step.without(new_owner, &record.owner);
                if present.is_empty() {
                    step.owner_only(&record)?;
                }
                let by_present = Step {
                    operation: step.operation,
                    signers: &present,
                    at: step.at,
                    height: step.height,
                };
                by_present.owner_only(&record)?;
                not_offered(&record)?;
                not_recovering(&record)?;
                step.proved(new_owner)?;
                if *new_owner == record.owner {
                    return refuse(NamesCode::OwnerSpecInvalid, "these are the keys it has");
                }
                let previous = mem::replace(&mut record.owner, new_owner.clone());
                plan.keep = self.followers(&record, step, true)?;
                record.epoch = raised(record.epoch)?;
                let owner = new_owner.clone();
                step.change(&mut record, Change::Rotated { previous, owner })?;
            }
            Action::TransferStart {
                to,
                keep_target,
                expires_at,
                note_hash,
            } => {
                step.owner_only(&record)?;
                not_offered(&record)?;
                not_recovering(&record)?;
                if *to == record.owner {
                    return refuse(NamesCode::TransferInvalid, "the recipient is the owner");
                }
                if *expires_at <= at {
                    return refuse(
                        NamesCode::TransferInvalid,
                        format!("it ends at {expires_at}, and it is {at}"),
                    );
                }
                let transfer = Transfer {
                    id: step.operation,
                    to: to.clone(),
                    keep_target: *keep_target,
                    expires_at: *expires_at,
                    note_hash: *note_hash,
                    started_at: at,
                };
                record.pending_transfer = Some(transfer.clone());
                step.change(&mut record, Change::TransferStarted { transfer })?;
            }
            Action::TransferAccept { transfer, target } => {
                let transfer = offer(&record, transfer)?;
                transfer.to.authorises(step.signers)?;
                if record.pending_recovery.is_some() {
                    return refuse(
                        NamesCode::TransferDuringRecovery,
                        "a recovery of the name is pending",
                    );
                }
                let before = record.target;
                let after = match target {
                    TargetChoice::Keep | TargetChoice::KeepPinned(_)
                        if !transfer.keep_target && before.is_some() =>
                    {
                        return refuse(
                            NamesCode::TransferTargetExcluded,
                            "the owner excluded the target",
                        );
                    }
                    TargetChoice::Keep => before,
                    TargetChoice::Clear => None,
                    TargetChoice::KeepPinned(pin) => {
                        let Some(kept) = before else {
                            return refuse(
                                NamesCode::TransferInvalid,
                                "there is no target to keep",
                            );
                        };
                        Some(Target {
                            site: kept.site,
                            pin: Some(*pin),
                        })
                    }
                    TargetChoice::Set(target) => Some(*target),
                };
                let previous = mem::replace(&mut record.owner, transfer.to.clone());
                plan.keep = self.followers(&record, step, false)?;
                record.epoch = raised(record.epoch)?;
                record.pending_transfer = None;
                record.target = after;
                let change = Change::Transferred {
                    transfer: Box::new(transfer),
                    previous,
                    admins_removed: mem::take(&mut record.admins),
                    recovery_removed: record.recovery.take(),
                    target_before: before,
                    target_after: after,
                };
                step.change(&mut record, change)?;
            }
            Action::TransferCancel { transfer } => {
                step.owner_only(&record)?;
                let transfer = offer(&record, transfer)?.id;
                record.pending_transfer = None;
                plan.keep = self.offer_ended(&record, transfer, step)?;
                step.change(&mut record, Change::TransferCancelled { transfer })?;
            }
            Action::TransferDecline { transfer } => {
                let transfer = offer(&record, transfer)?;
                transfer.to.authorises(step.signers)?;
                record.pending_transfer = None;
                let transfer = transfer.id;
                plan.keep = self.offer_ended(&record, transfer, step)?;
                step.change(&mut record, Change::TransferDeclined { transfer })?;
            }
            Action::RecoveryStart { new_owner } => {
                let Some(recovery) = &record.recovery else {
                    return refuse(NamesCode::RecoveryNotConfigured, "there are no keys for it");
                };
                let present = step.without(new_owner, &recovery.by);
                recovery.by.authorises(&present)?;
                not_recovering(&record)?;
                step.proved(new_owner)?;
                let pending = PendingRecovery {
                    id: step.operation,
                    new_owner: new_owner.clone(),
                    ready_at: at.saturating_add(recovery.delay_ms),
                    started_at: at,
                };
                record.pending_recovery = Some(pending.clone());
                step.change(&mut record, Change::RecoveryStarted { recovery: pending })?;
            }
            Action::RecoveryCancel => {
                step.owner_only(&record)?;
                let Some(pending) = record.pending_recovery.take() else {
                    return refuse(NamesCode::RecoveryNotPending, "there is none to cancel");
                };
                let recovery = pending.id;
                step.change(&mut record, Change::RecoveryCancelled { recovery })?;
            }
            Action::RecoveryFinish => {
                let Some(keys) = record.recovery.take() else {
                    return refuse(NamesCode::RecoveryNotConfigured, "there are no keys for it");
                };
                keys.by.authorises(step.signers)?;
                let Some(recovery) = record.pending_recovery.take() else {
                    return refuse(NamesCode::RecoveryNotPending, "there is none to finish");
                };
                if at < recovery.ready_at {
                    return refuse(
                        NamesCode::RecoveryTooEarly,
                        format!("ready at {}, and it is {at}", recovery.ready_at),
                    );
                }
                let previous = mem::replace(&mut record.owner, recovery.new_owner.clone());
                plan.keep = self.followers(&record, step, false)?;
                record.epoch = raised(record.epoch)?;
                let change = Change::Recovered {
                    recovery,
                    previous,
                    admins_removed: mem::take(&mut record.admins),
                    transfer_removed: record.pending_transfer.take().map(|offer| offer.id),
                };
                step.change(&mut record, change)?;
            }
            Action::SubnameCreate { child, mode } => {
                // What cannot be undone is for the owner alone.
                match mode {
                    SubnameMode::Delegated { .. } => {
                        step.owner_or_admin(&record, Permission::Subnames)?;
                    }
                    SubnameMode::Independent { .. } => step.owner_only(&record)?,
                }
                not_offered(&record)?;
                plan.keep.push(self.created(&record, step, child, mode)?);
                let (child, mode) = (child.clone(), mode.clone());
                step.change(&mut record, Change::ChildCreated { child, mode })?;
            }
            Action::SubnameRemove { child } => {
                step.owner_only(&record)?;
                not_offered(&record)?;
                let mut below = self.delegated(&record, child)?.clone();
                step.change(&mut below, Change::Removed)?;
                plan.remove = Some(below);
                let child = child.clone();
                step.change(&mut record, Change::ChildRemoved { child })?;
            }
            Action::SubnameRelease { child } => {
                step.owner_only(&record)?;
                not_offered(&record)?;
                let mut below = self.delegated(&record, child)?.clone();
                below.mode = Mode::Independent;
                below.manager = None;
                below.epoch = raised(below.epoch)?;
                let owner = below.owner.clone();
                step.change(&mut below, Change::Released { owner })?;
                plan.keep.push(below);
                let child = child.clone();
                step.change(&mut record, Change::ChildReleased { child })?;
            }
        }
        plan.keep.insert(0, record);
        Ok(plan)
    }

    /// Whether a name can be announced, by how many the signers announced
    /// today.
    fn plan_commitment(
        &self,
        operation: &Operation,
        step: &Step<'_>,
        commitment: Commitment,
    ) -> Result<Plan, NamesError> {
        if operation.epoch != 0 || operation.version != 0 {
            return refuse(
                NamesCode::OpMalformed,
                "an announcement is for epoch 0 and version 0",
            );
        }
        if let Some(known) = self.spent.get(&step.operation) {
            return refuse(
                NamesCode::CommitmentUsed,
                format!("recorded in block {}", known.height),
            );
        }
        let longest = self.rules.max_commit_age_ms.saturating_add(COMMIT_MARGIN_MS);
        if operation.valid_until > step.at.saturating_add(longest) {
            return refuse(
                NamesCode::CommitmentLasting,
                format!("until {}, and it is {}", operation.valid_until, step.at),
            );
        }
        if let Some(known) = self.committed.get(&commitment)
            && self.counts(known, step.at)
        {
            return refuse(
                NamesCode::CommitmentExists,
                format!("recorded at {}", known.at),
            );
        }
        let day = step.at / DAY_MS;
        for key in step.signers {
            let full = self
                .registrations
                .get(key)
                .is_some_and(|one| one.day == day && one.count >= self.rules.max_registrations);
            if full {
                return refuse(
                    NamesCode::RegistrationLimit,
                    format!("{key} announced {} today", self.rules.max_registrations),
                );
            }
        }
        Ok(Plan {
            commit: Some(commitment),
            ..Plan::default()
        })
    }

    /// Whether a commitment is not too old.
    fn counts(&self, one: &Committed, at: u64) -> bool {
        at.saturating_sub(one.at) <= self.rules.max_commit_age_ms
    }

    fn plan_registration(
        &self,
        name: &Name,
        operation: &Operation,
        step: &Step<'_>,
        owner: &OwnerSpec,
        target: Option<Target>,
        salt: &Salt,
    ) -> Result<Plan, NamesError> {
        if operation.epoch != 0 || operation.version != 0 {
            return refuse(
                NamesCode::OpMalformed,
                "a registration is for epoch 0 and version 0",
            );
        }
        let suffix = name.after_first_label();
        if !self.rules.open_suffixes.iter().any(|open| open == suffix) {
            return refuse(
                NamesCode::SuffixClosed,
                format!("{name} is not directly under an open suffix"),
            );
        }
        let id = name.id(&self.rules.ledger);
        if self.records.contains_key(&id) {
            return refuse(NamesCode::NameTaken, format!("{name} is taken"));
        }
        owner.authorises(step.signers)?;
        let reveal = commitment(&self.rules.ledger, name, owner, salt);
        let known = self
            .committed
            .get(&reveal)
            .filter(|one| self.counts(one, step.at));
        let Some(known) = known else {
            return refuse(
                NamesCode::CommitmentMissing,
                format!("{reveal} is not recorded, or too old"),
            );
        };
        let ready_at = known.at.saturating_add(self.rules.min_commit_age_ms);
        if step.at < ready_at {
            return refuse(
                NamesCode::CommitmentTooYoung,
                format!("ready at {ready_at}, and it is {}", step.at),
            );
        }
        let mut record = NameRecord {
            id,
            name: name.clone(),
            owner: owner.clone(),
            epoch: 1,
            version: 0,
            target,
            admins: Vec::new(),
            recovery: None,
            pending_transfer: None,
            pending_recovery: None,
            parent: None,
            mode: Mode::TopLevel,
            manager: None,
            created_at: step.at,
            history_hash: HistoryHash::from_bytes([0; 32]),
            history: Vec::new(),
        };
        let change = Change::Registered {
            owner: owner.clone(),
            target,
        };
        step.change(&mut record, change)?;
        Ok(Plan {
            keep: vec![record],
            reveal: Some(reveal),
            ..Plan::default()
        })
    }

    fn may_set_target(&self, record: &NameRecord, step: &Step<'_>) -> Result<(), NamesError> {
        if record.mode != Mode::Delegated {
            step.owner_or_admin(record, Permission::Target)?;
            return not_offered(record);
        }
        if let Err(refusal) = record.owner.authorises(step.signers) {
            let by_manager =
                matches!((step.signers, &record.manager), ([signer], Some(key)) if signer == key);
            if !by_manager {
                return Err(refusal);
            }
        }
        // It is part of the name above, and so part of what is offered.
        not_offered(self.offered_with(record))
    }

    /// The delegated names below a name that has a new owner or other keys,
    /// changed so that they follow it.
    ///
    /// Their epoch and version rise, so that nothing the old owner or manager
    /// signed for them is valid any more, even if the old owner gets the name
    /// back one day.
    fn followers(
        &self,
        above: &NameRecord,
        step: &Step<'_>,
        keep_managers: bool,
    ) -> Result<Vec<NameRecord>, NamesError> {
        let mut changed: Vec<NameRecord> = Vec::new();
        for below in self.part_of(above) {
            let mut below = below.clone();
            let previous = mem::replace(&mut below.owner, above.owner.clone());
            below.epoch = raised(below.epoch)?;
            let manager_removed = if keep_managers {
                None
            } else {
                below.manager.take()
            };
            let change = Change::Followed {
                previous,
                owner: above.owner.clone(),
                manager_removed,
            };
            step.change(&mut below, change)?;
            changed.push(below);
        }
        Ok(changed)
    }

    /// The delegated name one label below another.
    fn delegated(&self, above: &NameRecord, child: &Name) -> Result<&NameRecord, NamesError> {
        if !child.is_child_of(&above.name) {
            return refuse(
                NamesCode::ChildInvalid,
                format!("{child} is not directly below {}", above.name),
            );
        }
        let Some(below) = self.record(child) else {
            return refuse(NamesCode::NameUnknown, format!("{child} does not exist"));
        };
        if below.mode != Mode::Delegated {
            return refuse(
                NamesCode::ChildIndependent,
                format!("{child} has an owner of its own"),
            );
        }
        Ok(below)
    }

    /// The record of a name that `subname-create` creates, or whose manager it
    /// replaces.
    fn created(
        &self,
        above: &NameRecord,
        step: &Step<'_>,
        child: &Name,
        mode: &SubnameMode,
    ) -> Result<NameRecord, NamesError> {
        if !child.is_child_of(&above.name) {
            return refuse(
                NamesCode::ChildInvalid,
                format!("{child} is not directly below {}", above.name),
            );
        }
        if let Some(existing) = self.record(child) {
            let by_owner = above.owner.authorises(step.signers).is_ok();
            if let SubnameMode::Delegated { manager } = mode
                && existing.mode == Mode::Delegated
                && by_owner
            {
                let mut below = existing.clone();
                below.manager = *manager;
                step.change(&mut below, Change::ManagerSet { manager: *manager })?;
                return Ok(below);
            }
            return refuse(NamesCode::ChildExists, format!("{child} exists"));
        }
        let id = child.id(&self.rules.ledger);
        // A name that was there before goes on with its counters.
        let (epoch, version) = match self.removed.get(&id) {
            Some(old) => (raised(old.record.epoch)?, old.record.version),
            None => (1, 0),
        };
        let (history_hash, history) = match self.removed.get(&id) {
            Some(old) => (old.record.history_hash, old.record.history.clone()),
            None => (HistoryHash::from_bytes([0; 32]), Vec::new()),
        };
        let (mode, owner, manager) = match mode {
            SubnameMode::Delegated { manager } => (Mode::Delegated, above.owner.clone(), *manager),
            SubnameMode::Independent { owner } => (Mode::Independent, owner.clone(), None),
        };
        let mut record = NameRecord {
            id,
            name: child.clone(),
            owner: owner.clone(),
            epoch,
            version,
            target: None,
            admins: Vec::new(),
            recovery: None,
            pending_transfer: None,
            pending_recovery: None,
            parent: Some(above.id),
            mode,
            manager,
            created_at: step.at,
            history_hash,
            history,
        };
        let change = Change::Created {
            mode,
            owner,
            manager,
        };
        step.change(&mut record, change)?;
        Ok(record)
    }
}

/// Puts an administrator into the list, in place of an older appointment.
fn appoint(record: &mut NameRecord, admin: &Admin, at: u64) -> Result<(), NamesError> {
    if admin.permissions.is_empty() || !admin.permissions.is_sorted_by(|one, next| one < next) {
        return refuse(
            NamesCode::AdminInvalid,
            "the permissions are empty or not in order",
        );
    }
    if admin.until <= at {
        return refuse(
            NamesCode::AdminInvalid,
            format!("until {}, and it is {at}", admin.until),
        );
    }
    match record
        .admins
        .binary_search_by(|other| other.key.cmp(&admin.key))
    {
        Ok(place) => record.admins[place] = admin.clone(),
        Err(_) if record.admins.len() >= MAX_ADMINS => {
            return refuse(NamesCode::AdminInvalid, "there are sixteen already");
        }
        Err(place) => record.admins.insert(place, admin.clone()),
    }
    Ok(())
}

#[cfg(test)]
mod tests;
