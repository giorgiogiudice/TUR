// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The record of one name, and its history.
//!
//! Every operation that was applied to a name leaves a [`HistoryEntry`] with
//! its time, height, identifier and signers. The history is never cut.
//!
//! The ledger agrees on one hash of the history, [`NameRecord::history_hash`].
//! The list of the entries is what a computer collects while it applies the
//! blocks, and it can be checked against that hash.
//!
//! [`NameRecord::digest`] is the hash of a record. The state hash is made of
//! these ([`crate::state`]).

use serde::{Deserialize, Serialize};

use crate::ids::{Hasher, HistoryHash, NameId, NoteHash, OpId};
use crate::name::Name;
use crate::op::{Permission, Recovery, SubnameMode, Target, target_text};
use crate::owner::{OwnerKey, OwnerSpec};

string_enum! {
    /// Whose name it is.
    pub enum Mode {
        /// Registered under an open suffix.
        TopLevel => "top-level",
        /// Below another name and part of it.
        Delegated => "delegated",
        /// Below another name, with an owner of its own.
        Independent => "independent",
    }
}

string_enum! {
    /// Whether the lifetime of a name is over.
    pub enum Life {
        /// The name counts.
        Active => "active",
        /// Its lifetime is over. It shows nothing, and only its owner can renew
        /// it.
        Grace => "grace",
        /// The grace period is over as well. Anybody can register it.
        Free => "free",
    }
}

/// Somebody who may do some things with a name until a certain time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Admin {
    /// The key.
    pub key: OwnerKey,
    /// What it may do, in order.
    pub permissions: Vec<Permission>,
    /// The last moment of the appointment, in Unix milliseconds.
    pub until: u64,
    /// The operation that made the appointment. A dismissal names it.
    pub appointed_by: OpId,
}

/// An offer of a name that was not answered yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transfer {
    /// The operation that made it.
    pub id: OpId,
    /// Who may accept.
    pub to: OwnerSpec,
    /// Whether the recipient may keep the target.
    pub keep_target: bool,
    /// The last moment for accepting, in Unix milliseconds.
    pub expires_at: u64,
    /// The hash of an agreement about what goes along with the name.
    pub note_hash: Option<NoteHash>,
    /// When it was made, in Unix milliseconds.
    pub started_at: u64,
}

/// A recovery that waits for its delay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PendingRecovery {
    /// The operation that started it.
    pub id: OpId,
    /// Who is to own the name.
    pub new_owner: OwnerSpec,
    /// The first moment at which it can be finished, in Unix milliseconds.
    pub ready_at: u64,
    /// When it was started, in Unix milliseconds.
    pub started_at: u64,
}

/// A change that has to wait for the guard time of a name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum GuardedChange {
    /// Offer the name to somebody.
    TransferStart {
        /// The offer.
        transfer: Transfer,
    },
    /// Take other keys.
    RotateOwner {
        /// The new keys. They have signed.
        new_owner: OwnerSpec,
    },
    /// Choose other recovery keys or settings, or none.
    SetRecovery {
        /// The recovery.
        recovery: Option<Recovery>,
    },
}

/// A guarded change that waits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Guarded {
    /// The operation that asked for it.
    pub id: OpId,
    /// The change.
    pub change: GuardedChange,
    /// The first moment at which it can take effect, in Unix milliseconds.
    pub ready_at: u64,
    /// When it was asked for, in Unix milliseconds.
    pub started_at: u64,
}

impl GuardedChange {
    /// The change in plain words.
    pub fn describe(&self) -> String {
        match self {
            GuardedChange::TransferStart { transfer } => {
                format!("offer the name to {}", transfer.to.describe())
            }
            GuardedChange::RotateOwner { new_owner } => {
                format!("take the keys {}", new_owner.describe())
            }
            GuardedChange::SetRecovery { recovery: None } => "remove the recovery".to_owned(),
            GuardedChange::SetRecovery {
                recovery: Some(recovery),
            } => format!("set the recovery to {}", recovery.by.describe()),
        }
    }
}

/// What one step in the history of a name changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Change {
    /// The name was registered, for the first time or again after its lifetime
    /// and the grace period. Nothing of an earlier owner is left then.
    Registered {
        /// The owner.
        owner: OwnerSpec,
        /// The target.
        target: Option<Target>,
    },
    /// The target changed.
    TargetSet {
        /// The old one.
        before: Option<Target>,
        /// The new one.
        after: Option<Target>,
    },
    /// The owner keeps the name for longer.
    Renewed {
        /// The last moment of its lifetime now.
        expires_at: u64,
    },
    /// An administrator was appointed.
    AdminSet {
        /// The appointment.
        admin: Admin,
    },
    /// An administrator was dismissed.
    AdminRemoved {
        /// The administrator.
        key: OwnerKey,
    },
    /// The recovery keys were chosen or removed.
    RecoverySet {
        /// The recovery.
        recovery: Option<Recovery>,
    },
    /// The owner asked for a change that has to wait.
    GuardStarted {
        /// The change.
        guarded: Box<Guarded>,
    },
    /// The recovery keys or the owner stopped a change that waited.
    GuardVetoed {
        /// The operation that asked for it.
        change: OpId,
    },
    /// The name was offered to somebody.
    TransferStarted {
        /// The offer.
        transfer: Transfer,
    },
    /// An offer was found to be out of time and removed. That happens with
    /// the next operation on the name.
    TransferExpired {
        /// The offer.
        transfer: OpId,
    },
    /// The offer of the name above ended and nobody took it. What was signed
    /// for this delegated name before is void.
    OfferEnded {
        /// The offer.
        transfer: OpId,
    },
    /// The owner withdrew the offer.
    TransferCancelled {
        /// The offer.
        transfer: OpId,
    },
    /// The recipient declined the offer.
    TransferDeclined {
        /// The offer.
        transfer: OpId,
    },
    /// The recipient accepted, and the name changed hands.
    Transferred {
        /// The offer with all its settings.
        transfer: Box<Transfer>,
        /// Who owned the name before.
        previous: OwnerSpec,
        /// The administrators that lost their appointment.
        admins_removed: Vec<Admin>,
        /// The recovery that was removed.
        recovery_removed: Option<Recovery>,
        /// The target before.
        target_before: Option<Target>,
        /// The target after.
        target_after: Option<Target>,
    },
    /// A recovery was started.
    RecoveryStarted {
        /// The recovery.
        recovery: PendingRecovery,
    },
    /// The owner stopped the recovery.
    RecoveryCancelled {
        /// The recovery.
        recovery: OpId,
    },
    /// The recovery was finished, and the name changed hands.
    Recovered {
        /// The recovery.
        recovery: PendingRecovery,
        /// Who owned the name before.
        previous: OwnerSpec,
        /// The administrators that lost their appointment.
        admins_removed: Vec<Admin>,
        /// The offer that ended with it.
        transfer_removed: Option<OpId>,
        /// The waiting change that ended with it.
        guarded_removed: Option<OpId>,
    },
    /// This name created one below it, or replaced its manager.
    ChildCreated {
        /// The name below.
        child: Name,
        /// What it is.
        mode: SubnameMode,
    },
    /// This name removed one below it.
    ChildRemoved {
        /// The name below.
        child: Name,
    },
    /// This name made one below it independent.
    ChildReleased {
        /// The name below.
        child: Name,
    },
    /// This name was created by the one above it.
    Created {
        /// What it is.
        mode: Mode,
        /// The owner.
        owner: OwnerSpec,
        /// The manager, for a delegated name.
        manager: Option<OwnerKey>,
    },
    /// The manager of this delegated name was replaced.
    ManagerSet {
        /// The new one.
        manager: Option<OwnerKey>,
    },
    /// This name was removed by the one above it, or because that has expired
    /// and was registered or created again.
    Removed,
    /// This name became independent.
    Released {
        /// Its owner.
        owner: OwnerSpec,
    },
    /// The owner took other keys.
    Rotated {
        /// The old keys.
        previous: OwnerSpec,
        /// The new keys.
        owner: OwnerSpec,
    },
    /// The name above got another owner or other keys, and this delegated name
    /// with it.
    Followed {
        /// Who owned it before.
        previous: OwnerSpec,
        /// Who owns it now.
        owner: OwnerSpec,
        /// The manager that lost its rights.
        manager_removed: Option<OwnerKey>,
    },
}

/// One step in the history of a name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryEntry {
    /// The time of the block, in Unix milliseconds.
    pub at: u64,
    /// The height of the block.
    pub height: u64,
    /// The operation.
    pub operation: OpId,
    /// Who signed it.
    pub signers: Vec<OwnerKey>,
    /// The ownership epoch after it.
    pub epoch: u64,
    /// The version of the record after it.
    pub version: u64,
    /// What changed.
    pub change: Change,
}

/// Everything the ledger knows about a name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NameRecord {
    /// The identifier, which never changes.
    pub id: NameId,
    /// The name.
    pub name: Name,
    /// The owner. For a delegated name, always the owner of the name above.
    pub owner: OwnerSpec,
    /// The ownership epoch. Every transfer, recovery and change of the owner's
    /// keys raises it, and what was signed before is void.
    pub epoch: u64,
    /// The version: raised by every operation on the record.
    pub version: u64,
    /// What the name shows.
    pub target: Option<Target>,
    /// The administrators, in the order of their keys.
    pub admins: Vec<Admin>,
    /// Who can recover the name.
    pub recovery: Option<Recovery>,
    /// The offer that waits for an answer. It may be out of time.
    pub pending_transfer: Option<Transfer>,
    /// The recovery that waits for its delay.
    pub pending_recovery: Option<PendingRecovery>,
    /// The change that waits for the guard time.
    pub pending_guarded: Option<Guarded>,
    /// The name above, for a name that is not registered under a suffix.
    pub parent: Option<NameId>,
    /// Whose name it is.
    pub mode: Mode,
    /// The key that may change the target of a delegated name.
    pub manager: Option<OwnerKey>,
    /// When it was created, in Unix milliseconds. After its lifetime and the
    /// grace period a name can be registered again, and this is new then.
    pub created_at: u64,
    /// The last moment of its lifetime, in Unix milliseconds. `None` for a
    /// delegated name, which lives as long as the name above.
    pub expires_at: Option<u64>,
    /// The hash of the whole history.
    pub history_hash: HistoryHash,
    /// What happened to it, oldest first.
    pub history: Vec<HistoryEntry>,
}

impl HistoryEntry {
    /// The hash of a history that ends with this entry. The hash of a history
    /// without entries is 32 zero bytes.
    pub fn after(&self, previous: &HistoryHash) -> HistoryHash {
        let mut hasher = Hasher::new("tur-names/history/1");
        hasher.fixed(previous.as_bytes());
        put_entry(&mut hasher, self);
        HistoryHash::from_bytes(hasher.finish())
    }
}

impl NameRecord {
    /// The offer that can still be accepted at a time.
    pub fn open_transfer(&self, now_ms: u64) -> Option<&Transfer> {
        self.pending_transfer
            .as_ref()
            .filter(|transfer| now_ms <= transfer.expires_at)
    }

    /// The administrator with this key.
    pub fn admin(&self, key: &OwnerKey) -> Option<&Admin> {
        self.admins.iter().find(|admin| admin.key == *key)
    }

    /// The hash of everything in the record. Of the history it covers the
    /// hash and not the list.
    ///
    /// The fields are in the order of this type, in the encoding of
    /// [`crate::ids`].
    pub fn digest(&self) -> [u8; 32] {
        let mut hasher = Hasher::new("tur-names/record/1");
        hasher.fixed(self.id.as_bytes());
        hasher.text(self.name.as_str());
        self.owner.put(&mut hasher);
        hasher.number(self.epoch);
        hasher.number(self.version);
        put_target(&mut hasher, self.target.as_ref());
        put_admins(&mut hasher, &self.admins);
        put_recovery(&mut hasher, self.recovery.as_ref());
        match &self.pending_transfer {
            Some(transfer) => {
                hasher.tag(1);
                put_transfer(&mut hasher, transfer);
            }
            None => hasher.tag(0),
        }
        match &self.pending_recovery {
            Some(recovery) => {
                hasher.tag(1);
                put_pending_recovery(&mut hasher, recovery);
            }
            None => hasher.tag(0),
        }
        match &self.pending_guarded {
            Some(guarded) => {
                hasher.tag(1);
                put_guarded(&mut hasher, guarded);
            }
            None => hasher.tag(0),
        }
        hasher.optional(self.parent.as_ref().map(NameId::as_bytes));
        put_mode(&mut hasher, self.mode);
        put_key(&mut hasher, self.manager.as_ref());
        hasher.number(self.created_at);
        match self.expires_at {
            Some(time) => {
                hasher.tag(1);
                hasher.number(time);
            }
            None => hasher.tag(0),
        }
        hasher.fixed(self.history_hash.as_bytes());
        hasher.finish()
    }

    /// Adds an entry to the history and to its hash.
    pub(crate) fn write(&mut self, entry: HistoryEntry) {
        self.history_hash = entry.after(&self.history_hash);
        self.history.push(entry);
    }

    /// Whether [`NameRecord::history`] is the whole history that
    /// [`NameRecord::history_hash`] stands for.
    pub fn history_is_whole(&self) -> bool {
        let start = HistoryHash::from_bytes([0; 32]);
        let end = self
            .history
            .iter()
            .fold(start, |hash, entry| entry.after(&hash));
        end == self.history_hash
    }
}

fn put_target(hasher: &mut Hasher, target: Option<&Target>) {
    match target {
        Some(target) => {
            hasher.tag(1);
            target.put(hasher);
        }
        None => hasher.tag(0),
    }
}

fn put_key(hasher: &mut Hasher, key: Option<&OwnerKey>) {
    match key {
        Some(key) => {
            hasher.tag(1);
            key.put(hasher);
        }
        None => hasher.tag(0),
    }
}

fn put_mode(hasher: &mut Hasher, mode: Mode) {
    hasher.tag(match mode {
        Mode::TopLevel => 0,
        Mode::Delegated => 1,
        Mode::Independent => 2,
    });
}

fn put_admin(hasher: &mut Hasher, admin: &Admin) {
    admin.key.put(hasher);
    hasher.length(admin.permissions.len());
    for permission in &admin.permissions {
        hasher.tag(match permission {
            Permission::Target => 0,
            Permission::Subnames => 1,
        });
    }
    hasher.number(admin.until);
    hasher.fixed(admin.appointed_by.as_bytes());
}

fn put_admins(hasher: &mut Hasher, admins: &[Admin]) {
    hasher.length(admins.len());
    for admin in admins {
        put_admin(hasher, admin);
    }
}

fn put_recovery(hasher: &mut Hasher, recovery: Option<&Recovery>) {
    match recovery {
        Some(recovery) => {
            hasher.tag(1);
            recovery.by.put(hasher);
            hasher.number(recovery.delay_ms);
            hasher.tag(u8::from(recovery.owner_can_cancel));
            hasher.number(recovery.guard_ms);
        }
        None => hasher.tag(0),
    }
}

fn put_transfer(hasher: &mut Hasher, transfer: &Transfer) {
    hasher.fixed(transfer.id.as_bytes());
    transfer.to.put(hasher);
    hasher.tag(u8::from(transfer.keep_target));
    hasher.number(transfer.expires_at);
    hasher.optional(transfer.note_hash.as_ref().map(NoteHash::as_bytes));
    hasher.number(transfer.started_at);
}

fn put_pending_recovery(hasher: &mut Hasher, recovery: &PendingRecovery) {
    hasher.fixed(recovery.id.as_bytes());
    recovery.new_owner.put(hasher);
    hasher.number(recovery.ready_at);
    hasher.number(recovery.started_at);
}

fn put_guarded(hasher: &mut Hasher, guarded: &Guarded) {
    hasher.fixed(guarded.id.as_bytes());
    match &guarded.change {
        GuardedChange::TransferStart { transfer } => {
            hasher.tag(0);
            put_transfer(hasher, transfer);
        }
        GuardedChange::RotateOwner { new_owner } => {
            hasher.tag(1);
            new_owner.put(hasher);
        }
        GuardedChange::SetRecovery { recovery } => {
            hasher.tag(2);
            put_recovery(hasher, recovery.as_ref());
        }
    }
    hasher.number(guarded.ready_at);
    hasher.number(guarded.started_at);
}

fn put_entry(hasher: &mut Hasher, entry: &HistoryEntry) {
    hasher.number(entry.at);
    hasher.number(entry.height);
    hasher.fixed(entry.operation.as_bytes());
    hasher.length(entry.signers.len());
    for signer in &entry.signers {
        signer.put(hasher);
    }
    hasher.number(entry.epoch);
    hasher.number(entry.version);
    put_change(hasher, &entry.change);
}

/// Each kind of change begins with its own number. The numbers never change.
fn put_change(hasher: &mut Hasher, change: &Change) {
    match change {
        Change::Registered { owner, target } => {
            hasher.tag(0);
            owner.put(hasher);
            put_target(hasher, target.as_ref());
        }
        Change::TargetSet { before, after } => {
            hasher.tag(1);
            put_target(hasher, before.as_ref());
            put_target(hasher, after.as_ref());
        }
        Change::Renewed { expires_at } => {
            hasher.tag(23);
            hasher.number(*expires_at);
        }
        Change::AdminSet { admin } => {
            hasher.tag(2);
            put_admin(hasher, admin);
        }
        Change::AdminRemoved { key } => {
            hasher.tag(3);
            key.put(hasher);
        }
        Change::RecoverySet { recovery } => {
            hasher.tag(4);
            put_recovery(hasher, recovery.as_ref());
        }
        Change::GuardStarted { guarded } => {
            hasher.tag(24);
            put_guarded(hasher, guarded);
        }
        Change::GuardVetoed { change } => {
            hasher.tag(25);
            hasher.fixed(change.as_bytes());
        }
        Change::TransferStarted { transfer } => {
            hasher.tag(5);
            put_transfer(hasher, transfer);
        }
        Change::TransferExpired { transfer } => {
            hasher.tag(6);
            hasher.fixed(transfer.as_bytes());
        }
        Change::OfferEnded { transfer } => {
            hasher.tag(22);
            hasher.fixed(transfer.as_bytes());
        }
        Change::TransferCancelled { transfer } => {
            hasher.tag(7);
            hasher.fixed(transfer.as_bytes());
        }
        Change::TransferDeclined { transfer } => {
            hasher.tag(8);
            hasher.fixed(transfer.as_bytes());
        }
        Change::Transferred {
            transfer,
            previous,
            admins_removed,
            recovery_removed,
            target_before,
            target_after,
        } => {
            hasher.tag(9);
            put_transfer(hasher, transfer);
            previous.put(hasher);
            put_admins(hasher, admins_removed);
            put_recovery(hasher, recovery_removed.as_ref());
            put_target(hasher, target_before.as_ref());
            put_target(hasher, target_after.as_ref());
        }
        Change::RecoveryStarted { recovery } => {
            hasher.tag(10);
            put_pending_recovery(hasher, recovery);
        }
        Change::RecoveryCancelled { recovery } => {
            hasher.tag(11);
            hasher.fixed(recovery.as_bytes());
        }
        Change::Recovered {
            recovery,
            previous,
            admins_removed,
            transfer_removed,
            guarded_removed,
        } => {
            hasher.tag(12);
            put_pending_recovery(hasher, recovery);
            previous.put(hasher);
            put_admins(hasher, admins_removed);
            hasher.optional(transfer_removed.as_ref().map(OpId::as_bytes));
            hasher.optional(guarded_removed.as_ref().map(OpId::as_bytes));
        }
        Change::ChildCreated { child, mode } => {
            hasher.tag(13);
            hasher.text(child.as_str());
            match mode {
                SubnameMode::Delegated { manager } => {
                    hasher.tag(1);
                    put_key(hasher, manager.as_ref());
                }
                SubnameMode::Independent { owner } => {
                    hasher.tag(2);
                    owner.put(hasher);
                }
            }
        }
        Change::ChildRemoved { child } => {
            hasher.tag(14);
            hasher.text(child.as_str());
        }
        Change::ChildReleased { child } => {
            hasher.tag(15);
            hasher.text(child.as_str());
        }
        Change::Created {
            mode,
            owner,
            manager,
        } => {
            hasher.tag(16);
            put_mode(hasher, *mode);
            owner.put(hasher);
            put_key(hasher, manager.as_ref());
        }
        Change::ManagerSet { manager } => {
            hasher.tag(17);
            put_key(hasher, manager.as_ref());
        }
        Change::Removed => hasher.tag(18),
        Change::Released { owner } => {
            hasher.tag(19);
            owner.put(hasher);
        }
        Change::Rotated { previous, owner } => {
            hasher.tag(21);
            previous.put(hasher);
            owner.put(hasher);
        }
        Change::Followed {
            previous,
            owner,
            manager_removed,
        } => {
            hasher.tag(20);
            previous.put(hasher);
            owner.put(hasher);
            put_key(hasher, manager_removed.as_ref());
        }
    }
}

impl Change {
    /// The change in one line of plain words.
    pub fn describe(&self) -> String {
        match self {
            Change::Registered { owner, target } => format!(
                "registered by {}, showing {}",
                owner.describe(),
                target_text(target.as_ref())
            ),
            Change::TargetSet { before, after } => format!(
                "target changed from {} to {}",
                target_text(before.as_ref()),
                target_text(after.as_ref())
            ),
            Change::Renewed { expires_at } => format!("renewed until {expires_at}"),
            Change::AdminSet { admin } => format!("administrator {} appointed", admin.key),
            Change::AdminRemoved { key } => format!("administrator {key} dismissed"),
            Change::RecoverySet { recovery: None } => "recovery removed".to_owned(),
            Change::RecoverySet {
                recovery: Some(recovery),
            } => format!("recovery set to {}", recovery.by.describe()),
            Change::GuardStarted { guarded } => format!(
                "asked to {}; that waits until {}",
                guarded.change.describe(),
                guarded.ready_at
            ),
            Change::GuardVetoed { change } => format!("the waiting change {change} was stopped"),
            Change::TransferStarted { transfer } => {
                format!("offered to {}", transfer.to.describe())
            }
            Change::TransferExpired { transfer } => format!("transfer {transfer} ran out of time"),
            Change::OfferEnded { transfer } => {
                format!("transfer {transfer} of the name above ended")
            }
            Change::TransferCancelled { transfer } => format!("transfer {transfer} cancelled"),
            Change::TransferDeclined { transfer } => format!("transfer {transfer} declined"),
            Change::Transferred {
                transfer,
                previous,
                admins_removed,
                target_after,
                ..
            } => format!(
                "transferred from {} to {} (offer {}); {} administrators removed; showing {}",
                previous.describe(),
                transfer.to.describe(),
                transfer.id,
                admins_removed.len(),
                target_text(target_after.as_ref())
            ),
            Change::RecoveryStarted { recovery } => format!(
                "recovery started for {}, ready at {}",
                recovery.new_owner.describe(),
                recovery.ready_at
            ),
            Change::RecoveryCancelled { .. } => "recovery cancelled".to_owned(),
            Change::Recovered {
                recovery, previous, ..
            } => format!(
                "recovered from {} by {}",
                previous.describe(),
                recovery.new_owner.describe()
            ),
            Change::ChildCreated { child, .. } => format!("created {child}"),
            Change::ChildRemoved { child } => format!("removed {child}"),
            Change::ChildReleased { child } => format!("released {child}"),
            Change::Created { mode, owner, .. } => {
                format!("created as {mode} name of {}", owner.describe())
            }
            Change::ManagerSet { manager } => manager.map_or_else(
                || "manager removed".to_owned(),
                |key| format!("manager set to {key}"),
            ),
            Change::Removed => "removed with or by the name above".to_owned(),
            Change::Released { owner } => {
                format!(
                    "released, now independent and owned by {}",
                    owner.describe()
                )
            }
            Change::Rotated { owner, .. } => {
                format!("the owner took new keys: {}", owner.describe())
            }
            Change::Followed { owner, .. } => {
                format!("went along with the name above to {}", owner.describe())
            }
        }
    }
}
