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
//! | `renew`, `set-admin`, `remove-admin`, `set-recovery` | the owner |
//! | `rotate-owner` | the owner, and the new keys |
//! | `transfer-start`, `transfer-cancel` | the owner |
//! | `transfer-accept`, `transfer-decline` | the recipient |
//! | `recovery-start` | the recovery keys, and the new owner |
//! | `recovery-finish` | the recovery keys |
//! | `recovery-cancel` | the owner; also the recovery keys if [`crate::op::Recovery::owner_can_cancel`] is false |
//! | `guard-finish` | the owner |
//! | `guard-veto` | the recovery keys, or the owner |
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
//! A dismissal of an administrator is accepted as well, because it changes
//! nothing that is offered.
//!
//! # What nobody can delay
//!
//! Most operations state the version of the record, so whoever may change
//! anything, even only the target, can make them void by being first in every
//! block. Where the rules mean somebody to prevail against such a person, the
//! operation states no version ([`Action::states_no_version`]):
//!
//! | Operation | Bound to the epoch and to | Cannot be delayed by |
//! |---|---|---|
//! | `transfer-accept`, `transfer-decline`, `transfer-cancel` | the offer | anybody |
//! | `recovery-start` | nothing else | whoever has the keys of the owner |
//! | `recovery-finish`, `recovery-cancel` | the recovery | the same; administrators |
//! | `guard-finish`, `guard-veto` | the guarded change | the same; administrators |
//! | `remove-admin` | the appointment | the administrator who is dismissed |
//!
//! What such an operation is about ends when it is applied, so none of them
//! counts twice. A `recovery-start` is about nothing earlier. So it is
//! remembered from its block until its last valid moment and refused until
//! then, whether its recovery is pending, cancelled or finished. That moment is
//! at most [`MAX_RECOVERY_START_MS`] after the block, which bounds what is
//! remembered. A new `recovery-start` has another last moment and therefore
//! another identifier.
//!
//! The recovery keys could start a recovery again in the block that cancels the
//! one before, and so keep the owner from ever changing them. Therefore the
//! owner can use `set-recovery` while a recovery is pending, if the owner alone
//! could cancel that and there is no guard. It cancels the recovery. While one
//! is pending the recovery keys cannot change the version.
//!
//! # The guard
//!
//! With [`crate::op::Recovery::guard_ms`], `transfer-start`, `rotate-owner` and
//! `set-recovery` change nothing at first. The change waits in
//! [`NameRecord::pending_guarded`], and when the guard time is over the owner
//! lets it take effect with `guard-finish`. Until that is done the recovery
//! keys can veto it, also after the guard time; the owner can withdraw it in the
//! same way. While a recovery is pending it cannot take effect, and a finished
//! recovery ends it. One change waits at a time. Everything else can be changed
//! meanwhile. The guard that counts is the one before the change, so nobody can
//! shorten it at once. The first choice of recovery keys has no guard.
//!
//! # Lifetime
//!
//! A name is registered for one lifetime of the genesis document, and
//! `renew` adds another one to its end. The owner can do so in the last third
//! of the lifetime, for nothing.
//!
//! After [`NameRecord::expires_at`] comes the grace period. The name shows
//! nothing, and everything is refused but the renewal by the owner and a
//! recovery, so that whoever lost the keys can still save the name. After the
//! grace period everything is refused, and anybody can announce and register
//! the name. It keeps its identifier; its epoch and version go on, so nothing
//! that an earlier owner or administrator signed is valid; its history goes
//! on; and nothing else of the earlier owner is left.
//!
//! A delegated name has no lifetime of its own. It expires with the name above
//! and is removed when that is registered again. An independent name has one,
//! and what happens to the name above does not matter. If it is free, the owner
//! of the name above can create it again.
//!
//! What was refused because a name had expired can be valid after the renewal,
//! if it states no version.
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
//! the operation, the time and the height; the number of remembered operations
//! (`register-commit` and `recovery-start`), and for each, in the order of
//! their identifiers, the identifier, the last valid moment and the height.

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
use crate::record::{
    Admin, Change, Guarded, GuardedChange, HistoryEntry, Life, Mode, NameRecord, PendingRecovery,
    Transfer,
};

/// The most administrators of one name.
pub const MAX_ADMINS: usize = 16;

/// One day of the ledger, in milliseconds.
pub const DAY_MS: u64 = 86_400_000;

/// How long after the longest age of a commitment its operation can still be
/// valid, in milliseconds. It allows for clocks that differ.
pub const COMMIT_MARGIN_MS: u64 = 3_600_000;

/// How long after its block a `recovery-start` can still be valid at most, in
/// milliseconds. It is remembered for that long.
pub const MAX_RECOVERY_START_MS: u64 = 7 * DAY_MS;

/// What the genesis document says about names.
#[derive(Debug, PartialEq, Eq)]
struct Rules {
    ledger: LedgerId,
    open_suffixes: Vec<String>,
    max_registrations: u32,
    min_recovery_delay_ms: u64,
    min_commit_age_ms: u64,
    max_commit_age_ms: u64,
    name_lifetime_ms: u64,
    grace_ms: u64,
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

/// A `register-commit` or `recovery-start` that was applied. It is remembered
/// until its last valid moment, so that it counts once.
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
    remove: Vec<NameRecord>,
    commit: Option<Commitment>,
    reveal: Option<Commitment>,
    /// Whether the operation is remembered until its last valid moment.
    once: bool,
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

    /// The signers without those that are there for somebody else only.
    fn without(&self, other: &OwnerSpec, present: &OwnerSpec) -> Vec<OwnerKey> {
        let counts = |key: &OwnerKey| present.contains(key) || !other.contains(key);
        self.signers.iter().copied().filter(counts).collect()
    }

    /// Whether the owner signed, where somebody else signs as well.
    fn owner_with(&self, record: &NameRecord, other: &OwnerSpec) -> Result<(), NamesError> {
        let present = self.without(other, &record.owner);
        if present.is_empty() {
            return self.owner_only(record);
        }
        let by_present = Step {
            operation: self.operation,
            signers: &present,
            at: self.at,
            height: self.height,
        };
        by_present.owner_only(record)
    }

    /// Whether the owner signed, or else the recovery keys.
    fn owner_or_recovery(&self, record: &NameRecord) -> Result<(), NamesError> {
        let by_recovery = match &record.recovery {
            Some(recovery) => recovery.by.authorises(self.signers),
            None => refuse(NamesCode::RecoveryNotConfigured, "there are no keys for it"),
        };
        by_recovery.or_else(|_| self.owner_only(record))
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

/// Refuses while a guarded change waits.
fn not_guarded(record: &NameRecord) -> Result<(), NamesError> {
    match &record.pending_guarded {
        Some(guarded) => refuse(
            NamesCode::GuardPending,
            format!("{} waits until {}", guarded.id, guarded.ready_at),
        ),
        None => Ok(()),
    }
}

/// Refuses an operation about another one that is not pending: with this code
/// if that is over, and otherwise as too early, because the other one may not
/// be here yet. Which of the two it is decides only whether somebody keeps the
/// operation, not whether it is valid.
fn not_pending<T>(record: &NameRecord, id: &OpId, over: NamesCode) -> Result<T, NamesError> {
    if record.history.iter().any(|entry| entry.operation == *id) {
        refuse(over, format!("{id} is not pending"))
    } else {
        refuse(NamesCode::OpAhead, format!("{id} is not recorded"))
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
    // An offer that waits for the guard time can be answered later.
    let waits = |guarded: &Guarded| guarded.id == *id;
    if record.pending_guarded.as_ref().is_some_and(waits) {
        return refuse(NamesCode::OpAhead, format!("{id} has not taken effect"));
    }
    not_pending(record, id, NamesCode::TransferNone)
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
                name_lifetime_ms: genesis.body().name_lifetime_ms,
                grace_ms: genesis.body().grace_ms,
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

    /// The operations that are remembered so that they count once, in the order
    /// of their identifiers. Some may be out of time by now.
    pub fn spent(&self) -> impl Iterator<Item = &Spent> {
        self.spent.values()
    }

    /// The height of the block that applied a `register-commit` or
    /// `recovery-start`, for as long as it is remembered.
    pub fn spent_at(&self, operation: &OpId) -> Option<u64> {
        self.spent.get(operation).map(|one| one.height)
    }

    /// Whether the lifetime of a name is over at a time. A delegated name lives
    /// as long as the name above. `None` if the name does not exist.
    pub fn life(&self, name: &Name, at: u64) -> Option<Life> {
        self.record(name).map(|record| self.life_of(record, at))
    }

    fn life_of(&self, record: &NameRecord, at: u64) -> Life {
        let Some(end) = self.whole(record).expires_at else {
            return Life::Active;
        };
        if at <= end {
            Life::Active
        } else if at <= end.saturating_add(self.rules.grace_ms) {
            Life::Grace
        } else {
            Life::Free
        }
    }

    /// What a name shows at a time: nothing if its lifetime is over.
    pub fn resolve(&self, name: &Name, at: u64) -> Option<Target> {
        let record = self.record(name)?;
        match self.life_of(record, at) {
            Life::Active => record.target,
            Life::Grace | Life::Free => None,
        }
    }

    /// Whether a name can be renewed at a time.
    pub fn is_renewable(&self, record: &NameRecord, at: u64) -> bool {
        let last_third = self.rules.name_lifetime_ms / 3;
        self.life_of(record, at) != Life::Free
            && record
                .expires_at
                .is_some_and(|end| at.saturating_add(last_third) >= end)
    }

    /// The last moment of a lifetime that begins at a time.
    fn lifetime_from(&self, at: u64) -> u64 {
        at.saturating_add(self.rules.name_lifetime_ms)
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
            Err(error) if self.may_change(operation.operation(), &error) => Verdict::NotYet(error),
            Err(error) => Verdict::Never(error),
        }
    }

    /// Whether an operation was refused for a reason that is final for most
    /// operations and not for this one.
    ///
    /// A name that is taken can be free before the operation is out of time.
    /// Where nothing happens, the last block is old, and by its time the name
    /// is not free yet. And what states no version stays valid when a recovery
    /// ends or the owner chooses other recovery keys.
    fn may_change(&self, operation: &Operation, refusal: &NamesError) -> bool {
        let name = match (&operation.action, refusal.code) {
            (
                Action::RecoveryStart { .. },
                NamesCode::RecoveryPending
                | NamesCode::RecoveryNotConfigured
                | NamesCode::NotAuthorised
                | NamesCode::ThresholdNotMet,
            )
            | (Action::GuardFinish { .. }, NamesCode::RecoveryPending) => return true,
            (Action::Register { .. }, NamesCode::NameTaken) => operation.name.as_ref(),
            (Action::SubnameCreate { child, .. }, NamesCode::ChildExists) => Some(child),
            _ => None,
        };
        name.and_then(|name| self.record(name))
            .and_then(|record| record.expires_at)
            .is_some_and(|end| end.saturating_add(self.rules.grace_ms) < operation.valid_until)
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
        for record in plan.remove {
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
        if plan.once {
            self.spent.retain(|_, one| at <= one.valid_until);
            self.spent.insert(
                operation.id(),
                Spent {
                    operation: operation.id(),
                    valid_until: operation.operation().valid_until,
                    height,
                },
            );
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
        if operation.action.states_no_version() {
            // It is bound to what it is about. That there is one way to say so
            // keeps the identifier the same for everybody.
            if operation.version != 0 {
                return refuse(
                    NamesCode::OpMalformed,
                    "this operation states version 0",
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

    /// The name whose offer and lifetime cover a name: the name above for a
    /// delegated one, and the name itself for every other.
    fn whole<'a>(&'a self, record: &'a NameRecord) -> &'a NameRecord {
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
        let offer = &self.whole(record).pending_transfer;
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
        let mut above = self.whole(record).clone();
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
        for below in self.part_of(above.id) {
            let mut below = below.clone();
            step.change(&mut below, Change::OfferEnded { transfer })?;
            changed.push(below);
        }
        Ok(changed)
    }

    /// The delegated names below a name.
    fn part_of(&self, id: NameId) -> impl Iterator<Item = &NameRecord> {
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
        // Whoever recovers a name in the grace period can renew it then.
        let life = self.life_of(&record, at);
        let goes_on = matches!(
            operation.action,
            Action::Renew
                | Action::RecoveryStart { .. }
                | Action::RecoveryCancel { .. }
                | Action::RecoveryFinish { .. }
                | Action::GuardVeto { .. }
        );
        if life == Life::Free || (life == Life::Grace && !goes_on) {
            return refuse(
                NamesCode::NameExpired,
                format!("the lifetime of {} is over ({life})", record.name),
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
            Action::Renew => {
                step.owner_only(&record)?;
                if !self.is_renewable(&record, at) {
                    return refuse(
                        NamesCode::RenewalTooEarly,
                        format!("it lives until {:?}, and it is {at}", record.expires_at),
                    );
                }
                // From the old end on: nobody loses time by renewing early, or
                // gains any by renewing late.
                let end = record.expires_at.unwrap_or(at);
                let expires_at = self.lifetime_from(end);
                record.expires_at = Some(expires_at);
                step.change(&mut record, Change::Renewed { expires_at })?;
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
                    appointed_by: step.operation,
                };
                appoint(&mut record, &admin, at)?;
                step.change(&mut record, Change::AdminSet { admin })?;
            }
            Action::RemoveAdmin { key, appointment } => {
                step.owner_only(&record)?;
                let meant = |admin: &Admin| admin.appointed_by == *appointment;
                if !record.admin(key).is_some_and(meant) {
                    return not_pending(&record, appointment, NamesCode::AdminUnknown);
                }
                record.admins.retain(|admin| admin.key != *key);
                step.change(&mut record, Change::AdminRemoved { key: *key })?;
            }
            Action::SetRecovery { recovery } => {
                step.owner_only(&record)?;
                not_offered(&record)?;
                // Who could cancel the recovery and then choose other keys can
                // do both at once, or else the old keys are in between.
                let at_once = record
                    .recovery
                    .as_ref()
                    .is_some_and(|keys| keys.owner_can_cancel && keys.guard_ms == 0);
                if !at_once {
                    not_recovering(&record)?;
                }
                let least = self.rules.min_recovery_delay_ms;
                if let Some(chosen) = recovery
                    && chosen.delay_ms < least
                {
                    return refuse(
                        NamesCode::RecoveryDelayTooShort,
                        format!("{} ms, the least is {least} ms", chosen.delay_ms),
                    );
                }
                if let Some(pending) = record.pending_recovery.take() {
                    let recovery = pending.id;
                    step.change(&mut record, Change::RecoveryCancelled { recovery })?;
                }
                let recovery = recovery.clone();
                let change = GuardedChange::SetRecovery { recovery };
                plan.keep = self.guarded(&mut record, step, change)?;
            }
            Action::RotateOwner { new_owner } => {
                step.owner_with(&record, new_owner)?;
                not_offered(&record)?;
                not_recovering(&record)?;
                step.proved(new_owner)?;
                if *new_owner == record.owner {
                    return refuse(NamesCode::OwnerSpecInvalid, "these are the keys it has");
                }
                let new_owner = new_owner.clone();
                let change = GuardedChange::RotateOwner { new_owner };
                plan.keep = self.guarded(&mut record, step, change)?;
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
                let change = GuardedChange::TransferStart { transfer };
                plan.keep = self.guarded(&mut record, step, change)?;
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
                record.pending_guarded = None;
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
                if let Some(known) = self.spent.get(&step.operation) {
                    return refuse(
                        NamesCode::RecoveryUsed,
                        format!("recorded in block {}", known.height),
                    );
                }
                if operation.valid_until > at.saturating_add(MAX_RECOVERY_START_MS) {
                    return refuse(
                        NamesCode::RecoveryLasting,
                        format!("until {}, and it is {at}", operation.valid_until),
                    );
                }
                plan.once = true;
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
            Action::RecoveryCancel { recovery } => {
                let meant = |pending: &PendingRecovery| pending.id == *recovery;
                if !record.pending_recovery.as_ref().is_some_and(meant) {
                    return not_pending(&record, recovery, NamesCode::RecoveryNotPending);
                }
                match &record.recovery {
                    Some(keys) if !keys.owner_can_cancel => {
                        step.owner_with(&record, &keys.by)?;
                        let signed = step.signers.iter().filter(|key| keys.by.contains(key));
                        if signed.count() < usize::from(keys.by.threshold()) {
                            return refuse(
                                NamesCode::RecoveryNotCancellable,
                                "the recovery keys have to sign as well",
                            );
                        }
                    }
                    _ => step.owner_only(&record)?,
                }
                record.pending_recovery = None;
                let recovery = *recovery;
                step.change(&mut record, Change::RecoveryCancelled { recovery })?;
            }
            Action::RecoveryFinish { recovery } => {
                let pending = record
                    .pending_recovery
                    .take_if(|pending| pending.id == *recovery);
                let Some(pending) = pending else {
                    return not_pending(&record, recovery, NamesCode::RecoveryNotPending);
                };
                let Some(keys) = record.recovery.take() else {
                    return refuse(NamesCode::RecoveryNotConfigured, "there are no keys for it");
                };
                keys.by.authorises(step.signers)?;
                if at < pending.ready_at {
                    return refuse(
                        NamesCode::RecoveryTooEarly,
                        format!("ready at {}, and it is {at}", pending.ready_at),
                    );
                }
                let previous = mem::replace(&mut record.owner, pending.new_owner.clone());
                plan.keep = self.followers(&record, step, false)?;
                record.epoch = raised(record.epoch)?;
                let change = Change::Recovered {
                    recovery: pending,
                    previous,
                    admins_removed: mem::take(&mut record.admins),
                    transfer_removed: record.pending_transfer.take().map(|offer| offer.id),
                    guarded_removed: record.pending_guarded.take().map(|guarded| guarded.id),
                };
                step.change(&mut record, change)?;
            }
            Action::GuardFinish { change } => {
                step.owner_only(&record)?;
                let guarded = record
                    .pending_guarded
                    .take_if(|guarded| guarded.id == *change);
                let Some(guarded) = guarded else {
                    return not_pending(&record, change, NamesCode::GuardNotPending);
                };
                not_recovering(&record)?;
                if at < guarded.ready_at {
                    return refuse(
                        NamesCode::GuardTooEarly,
                        format!("ready at {}, and it is {at}", guarded.ready_at),
                    );
                }
                plan.keep = self.take_effect(&mut record, step, guarded.change)?;
            }
            Action::GuardVeto { change } => {
                let waits = |guarded: &Guarded| guarded.id == *change;
                if !record.pending_guarded.as_ref().is_some_and(waits) {
                    return not_pending(&record, change, NamesCode::GuardNotPending);
                }
                step.owner_or_recovery(&record)?;
                record.pending_guarded = None;
                let change = *change;
                step.change(&mut record, Change::GuardVetoed { change })?;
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
                let created = self.created(&record, step, child, mode)?;
                if self.is_free(created.id, at) {
                    plan.remove = self.cleared(created.id, step)?;
                }
                plan.keep.push(created);
                let (child, mode) = (child.clone(), mode.clone());
                step.change(&mut record, Change::ChildCreated { child, mode })?;
            }
            Action::SubnameRemove { child } => {
                step.owner_only(&record)?;
                not_offered(&record)?;
                let mut below = self.delegated(&record, child)?.clone();
                step.change(&mut below, Change::Removed)?;
                plan.remove.push(below);
                let child = child.clone();
                step.change(&mut record, Change::ChildRemoved { child })?;
            }
            Action::SubnameRelease { child } => {
                step.owner_only(&record)?;
                not_offered(&record)?;
                let mut below = self.delegated(&record, child)?.clone();
                below.mode = Mode::Independent;
                below.manager = None;
                below.expires_at = Some(self.lifetime_from(at));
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

    /// Makes a change that the guard of a name covers, or lets it wait. Returns
    /// the other records that it changes.
    fn guarded(
        &self,
        record: &mut NameRecord,
        step: &Step<'_>,
        change: GuardedChange,
    ) -> Result<Vec<NameRecord>, NamesError> {
        not_guarded(record)?;
        let guard_ms = record.recovery.as_ref().map_or(0, |keys| keys.guard_ms);
        if guard_ms == 0 {
            return self.take_effect(record, step, change);
        }
        let ready_at = step.at.saturating_add(guard_ms);
        if let GuardedChange::TransferStart { transfer } = &change
            && transfer.expires_at <= ready_at
        {
            return refuse(
                NamesCode::TransferInvalid,
                format!("it ends before it can take effect at {ready_at}"),
            );
        }
        let guarded = Guarded {
            id: step.operation,
            change,
            ready_at,
            started_at: step.at,
        };
        record.pending_guarded = Some(guarded.clone());
        let guarded = Box::new(guarded);
        step.change(record, Change::GuardStarted { guarded })?;
        Ok(Vec::new())
    }

    /// Makes a change that the guard of a name covers. Returns the other
    /// records that it changes.
    fn take_effect(
        &self,
        record: &mut NameRecord,
        step: &Step<'_>,
        change: GuardedChange,
    ) -> Result<Vec<NameRecord>, NamesError> {
        let mut others: Vec<NameRecord> = Vec::new();
        match change {
            GuardedChange::SetRecovery { recovery } => {
                record.recovery.clone_from(&recovery);
                step.change(record, Change::RecoverySet { recovery })?;
            }
            GuardedChange::RotateOwner { new_owner } => {
                let owner = new_owner.clone();
                let previous = mem::replace(&mut record.owner, new_owner);
                others = self.followers(record, step, true)?;
                record.epoch = raised(record.epoch)?;
                step.change(record, Change::Rotated { previous, owner })?;
            }
            GuardedChange::TransferStart { mut transfer } => {
                if transfer.expires_at <= step.at {
                    return refuse(
                        NamesCode::TransferInvalid,
                        format!("it ended at {}", transfer.expires_at),
                    );
                }
                transfer.started_at = step.at;
                record.pending_transfer = Some(transfer.clone());
                step.change(record, Change::TransferStarted { transfer })?;
            }
        }
        Ok(others)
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
        let longest = self
            .rules
            .max_commit_age_ms
            .saturating_add(COMMIT_MARGIN_MS);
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
            once: true,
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
        let before = self.record_by_id(&id);
        if before.is_some() && !self.is_free(id, step.at) {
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
        // A name that had an owner before goes on with its counters and its
        // history, so that nothing signed for the old one is valid again.
        let (epoch, version) = match before {
            Some(old) => (raised(old.epoch)?, old.version),
            None => (1, 0),
        };
        let (history_hash, history) = match before {
            Some(old) => (old.history_hash, old.history.clone()),
            None => (HistoryHash::from_bytes([0; 32]), Vec::new()),
        };
        let mut record = NameRecord {
            id,
            name: name.clone(),
            owner: owner.clone(),
            epoch,
            version,
            target,
            admins: Vec::new(),
            recovery: None,
            pending_transfer: None,
            pending_recovery: None,
            pending_guarded: None,
            parent: None,
            mode: Mode::TopLevel,
            manager: None,
            created_at: step.at,
            expires_at: Some(self.lifetime_from(step.at)),
            history_hash,
            history,
        };
        let change = Change::Registered {
            owner: owner.clone(),
            target,
        };
        step.change(&mut record, change)?;
        Ok(Plan {
            keep: vec![record],
            remove: self.cleared(id, step)?,
            reveal: Some(reveal),
            ..Plan::default()
        })
    }

    /// Whether a name exists and its lifetime and grace period are over.
    fn is_free(&self, id: NameId, at: u64) -> bool {
        self.record_by_id(&id)
            .is_some_and(|record| self.life_of(record, at) == Life::Free)
    }

    /// The delegated names below a name that begins anew, to be removed. They
    /// were part of the old one.
    fn cleared(&self, id: NameId, step: &Step<'_>) -> Result<Vec<NameRecord>, NamesError> {
        let mut removed: Vec<NameRecord> = Vec::new();
        for below in self.part_of(id) {
            let mut below = below.clone();
            step.change(&mut below, Change::Removed)?;
            removed.push(below);
        }
        Ok(removed)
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
        not_offered(self.whole(record))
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
        for below in self.part_of(above.id) {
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
        let id = child.id(&self.rules.ledger);
        // An independent name that nobody renewed can be created again.
        if let Some(existing) = self.record(child)
            && !self.is_free(id, step.at)
        {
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
        // A name that was there before goes on with its counters.
        let before = self.records.get(&id).or_else(|| self.removed.get(&id));
        let (epoch, version) = match before {
            Some(old) => (raised(old.record.epoch)?, old.record.version),
            None => (1, 0),
        };
        let (history_hash, history) = match before {
            Some(old) => (old.record.history_hash, old.record.history.clone()),
            None => (HistoryHash::from_bytes([0; 32]), Vec::new()),
        };
        let (mode, owner, manager) = match mode {
            SubnameMode::Delegated { manager } => (Mode::Delegated, above.owner.clone(), *manager),
            SubnameMode::Independent { owner } => (Mode::Independent, owner.clone(), None),
        };
        let expires_at = match mode {
            Mode::Independent => Some(self.lifetime_from(step.at)),
            Mode::Delegated | Mode::TopLevel => None,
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
            pending_guarded: None,
            parent: Some(above.id),
            mode,
            manager,
            created_at: step.at,
            expires_at,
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
