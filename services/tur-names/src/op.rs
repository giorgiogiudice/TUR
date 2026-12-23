// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Operations: signed changes to a name.
//!
//! ```json
//! {"v":1,"payload":"<JSON text>","signatures":[{"key":"o…","sig":"<128 hex>"}]}
//! ```
//!
//! The payload is an [`Operation`] as JSON. It is carried as a string and
//! signed as exactly that string, so there is no canonical form of JSON to
//! agree on. Every signature covers the bytes
//!
//! ```text
//! "tur-names/1" 00 "operation" 00 <payload>
//! ```
//!
//! Blocks and votes are signed with the container of the network core, whose
//! bytes begin with `tur-network/1` and a zero byte. No text begins with both,
//! so a signature on an operation is never one on a block, a vote or anything
//! else, not even if somebody used one key for everything.
//!
//! The identifier of an operation, [`OpId`], is the hash of the signed bytes
//! **without** the signatures. If two of three owners sign, or all three, it
//! is the same operation with the same identifier; whoever passes it on can
//! drop a surplus signature and gains nothing by it.
//!
//! An operation is made for one ledger, one name, one ownership epoch and one
//! version of its record, and for a limited time. Two kinds are different:
//!
//! * [`Action::RegisterCommit`] states no name, because the name is what it
//!   hides.
//! * What somebody has to be able to do against the will of somebody else who
//!   can change the record states version 0 ([`Action::states_no_version`]). It
//!   is bound to the ownership epoch and to the operation it is about: the
//!   offer, the recovery, the guarded change or the appointment. Otherwise
//!   whoever changes something in every block could keep it from ever being
//!   valid. A `recovery-start` is about no earlier operation; the ledger
//!   remembers it instead, so that it counts once.

use std::fmt;

use serde::{Deserialize, Serialize};
use tur_network::encoding::{hex_decode_array, hex_encode};
use tur_network::{ContentId, SiteId};

use crate::codes::{NamesCode, NamesError};
use crate::ids::{Commitment, Hasher, LedgerId, NoteHash, OpId, Salt, sha_256};
use crate::name::Name;
use crate::owner::{MAX_OWNER_KEYS, OwnerKey, OwnerSecret, OwnerSpec};

/// The version of the container.
pub const OPERATION_VERSION: u32 = 1;

/// The longest payload, in bytes.
pub const MAX_OPERATION: usize = 8 * 1024;

/// The most signatures on one operation: those of two owners, because new keys
/// sign together with the old ones.
pub const MAX_SIGNATURES: usize = 2 * MAX_OWNER_KEYS;

// An optional property has to be there, as `null`, because an operation has one
// way to say a thing. `deserialize_with = "Option::deserialize"` makes serde
// insist on it.

const DOMAIN: &[u8] = b"tur-names/1\0operation\0";

string_enum! {
    /// What an administrator may do.
    pub enum Permission {
        /// Change the target.
        Target => "target",
        /// Create names one label below.
        Subnames => "subnames",
    }
}

/// Who can recover a name, and how long that takes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recovery {
    /// Whose signatures start and finish a recovery.
    pub by: OwnerSpec,
    /// How long after its start it can be finished, in milliseconds.
    pub delay_ms: u64,
    /// Whether the owner alone can cancel a recovery. If not, it takes the
    /// recovery keys as well. That keeps a thief with the key of the owner from
    /// stopping it, and it leaves an honest owner helpless against recovery keys
    /// that turn against them.
    pub owner_can_cancel: bool,
    /// How long an offer, new keys of the owner and a change of these settings
    /// wait before they can take effect, in milliseconds. Meanwhile the recovery
    /// keys can veto them. Zero: they take effect at once.
    pub guard_ms: u64,
}

impl Recovery {
    /// A recovery that the owner can cancel, without a guard.
    pub fn new(by: OwnerSpec, delay_ms: u64) -> Recovery {
        Recovery {
            by,
            delay_ms,
            owner_can_cancel: true,
            guard_ms: 0,
        }
    }
}

/// One published version of a site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    /// The number of the version.
    pub seq: u64,
    /// The identifier of its signed record, which names the hash of
    /// everything in it.
    pub record_id: ContentId,
}

/// What a name shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    /// The site.
    pub site: SiteId,
    /// The version of it. Without one the name shows whatever the owner of the
    /// **site** publishes, who need not be the owner of the name.
    #[serde(deserialize_with = "Option::deserialize")]
    pub pin: Option<Pin>,
}

impl Target {
    /// A site in its newest version.
    pub fn newest(site: SiteId) -> Target {
        Target { site, pin: None }
    }

    /// Puts the site and the pin into a hash.
    pub(crate) fn put(&self, hasher: &mut Hasher) {
        hasher.fixed(self.site.as_bytes());
        match &self.pin {
            Some(pin) => {
                hasher.tag(1);
                hasher.number(pin.seq);
                hasher.content(&pin.record_id);
            }
            None => hasher.tag(0),
        }
    }
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.pin {
            Some(pin) => write!(
                f,
                "the site {} in version {} ({}) only",
                self.site, pin.seq, pin.record_id
            ),
            None => write!(f, "the site {} in its newest version", self.site),
        }
    }
}

/// The announcement of a registration: the hash, in the encoding of
/// [`crate::ids`], of `tur-names/commitment/1` and a zero byte, the ledger,
/// the name, the owner and the salt.
///
/// Nobody can tell from it which name it is, and it counts for no other
/// owner.
pub fn commitment(ledger: &LedgerId, name: &Name, owner: &OwnerSpec, salt: &Salt) -> Commitment {
    let mut hasher = Hasher::new("tur-names/commitment/1");
    hasher.fixed(ledger.as_bytes());
    hasher.text(name.as_str());
    owner.put(&mut hasher);
    hasher.fixed(salt.as_bytes());
    Commitment::from_bytes(hasher.finish())
}

/// What the recipient of a name does with its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TargetChoice {
    /// The name goes on showing the same target, pinned or not.
    ///
    /// If it is not pinned, the previous owner decides what is seen for as
    /// long as they have the key of the site.
    Keep,
    /// The name goes on showing the same site, but only this version of it.
    KeepPinned(Pin),
    /// The name shows no site.
    Clear,
    /// The name shows this.
    Set(Target),
}

/// What a name below another one is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum SubnameMode {
    /// It belongs to the owner of the name above.
    Delegated {
        /// A key that may change its target as well.
        #[serde(deserialize_with = "Option::deserialize")]
        manager: Option<OwnerKey>,
    },
    /// It has an owner of its own. The name above has no say in it any more.
    Independent {
        /// The owner.
        owner: OwnerSpec,
    },
}

/// What an operation does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Action {
    /// Announce the registration of a name without saying which. Signed by
    /// any key, which pays for it with its daily limit.
    RegisterCommit {
        /// The announcement ([`commitment`]).
        commitment: Commitment,
    },
    /// Register a name under an open suffix that was announced before. Signed
    /// by the new owner.
    Register {
        /// The owner.
        owner: OwnerSpec,
        /// What the name shows.
        #[serde(deserialize_with = "Option::deserialize")]
        target: Option<Target>,
        /// The random part of the announcement.
        salt: Salt,
    },
    /// Change or remove the target. The owner, an administrator who may, or
    /// the manager of a delegated name.
    SetTarget {
        /// What the name shows from now on.
        #[serde(deserialize_with = "Option::deserialize")]
        target: Option<Target>,
    },
    /// Keep the name for one lifetime more. The owner, in the last third of the
    /// lifetime or in the grace period after it.
    Renew,
    /// Appoint an administrator, or change an appointment. The owner.
    SetAdmin {
        /// The administrator.
        key: OwnerKey,
        /// What the administrator may do: at least one, in order.
        permissions: Vec<Permission>,
        /// The last moment of the appointment, in Unix milliseconds.
        until: u64,
    },
    /// Dismiss an administrator. The owner.
    RemoveAdmin {
        /// The administrator.
        key: OwnerKey,
        /// The operation that made the appointment that is to end.
        appointment: OpId,
    },
    /// Choose who can recover the name, or nobody. The owner. It ends a pending
    /// recovery if the owner alone can cancel that and there is no guard.
    SetRecovery {
        /// The recovery.
        #[serde(deserialize_with = "Option::deserialize")]
        recovery: Option<Recovery>,
    },
    /// Take other keys as the same owner. The owner. It is not a transfer:
    /// administrators, managers and the recovery stay.
    RotateOwner {
        /// The new keys.
        new_owner: OwnerSpec,
    },
    /// Offer the name to somebody. The owner.
    TransferStart {
        /// The recipient.
        to: OwnerSpec,
        /// Whether the recipient may keep the target.
        keep_target: bool,
        /// The last moment for accepting, in Unix milliseconds.
        expires_at: u64,
        /// The hash of an agreement about what goes along with the name.
        #[serde(deserialize_with = "Option::deserialize")]
        note_hash: Option<NoteHash>,
    },
    /// Take an offered name. The recipient.
    TransferAccept {
        /// The operation that offered it.
        transfer: OpId,
        /// What to do with the target.
        target: TargetChoice,
    },
    /// Withdraw an offer. The owner.
    TransferCancel {
        /// The operation that made the offer.
        transfer: OpId,
    },
    /// Decline an offer. The recipient.
    TransferDecline {
        /// The operation that made the offer.
        transfer: OpId,
    },
    /// Start a recovery. The recovery keys.
    RecoveryStart {
        /// Who is to own the name.
        new_owner: OwnerSpec,
    },
    /// Stop a recovery. The owner; together with the recovery keys if the
    /// settings say so.
    RecoveryCancel {
        /// The operation that started the recovery.
        recovery: OpId,
    },
    /// Finish a recovery when its delay is over. The recovery keys.
    RecoveryFinish {
        /// The operation that started the recovery.
        recovery: OpId,
    },
    /// Let a guarded change take effect when its guard time is over. The owner.
    GuardFinish {
        /// The operation that asked for the change.
        change: OpId,
    },
    /// Stop a guarded change. The recovery keys, or the owner.
    GuardVeto {
        /// The operation that asked for the change.
        change: OpId,
    },
    /// Create a name one label below. The owner, or for a delegated name an
    /// administrator who may. For a delegated name that exists, the owner
    /// replaces the manager.
    SubnameCreate {
        /// The whole new name.
        child: Name,
        /// What it is.
        mode: SubnameMode,
    },
    /// Remove a delegated name. The owner.
    SubnameRemove {
        /// The whole name below.
        child: Name,
    },
    /// Make a delegated name independent, for good. The owner.
    SubnameRelease {
        /// The whole name below.
        child: Name,
    },
}

/// One change to one name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Operation {
    /// The ledger.
    pub ledger: LedgerId,
    /// The name whose record changes. For the operations on a name below, it
    /// is the name above. `None` for an announcement and nothing else.
    #[serde(deserialize_with = "Option::deserialize")]
    pub name: Option<Name>,
    /// The ownership epoch of the record. Zero for an announcement and a
    /// registration.
    pub epoch: u64,
    /// The version of the record. Zero for an announcement, a registration
    /// and an answer to an offer.
    pub version: u64,
    /// The last moment at which it may be applied, in Unix milliseconds.
    pub valid_until: u64,
    /// What it does.
    pub action: Action,
}

/// One signature on an operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnerSignature {
    key: OwnerKey,
    sig: String,
}

/// An operation as it is sent and stored: one text, and signatures by
/// different keys in the order of their bytes.
///
/// Nothing in it may be relied on before [`SignedOperation::verify`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedOperation {
    v: u32,
    payload: String,
    signatures: Vec<OwnerSignature>,
}

/// An operation whose signatures were all checked.
///
/// Only [`SignedOperation::verify`] makes one. It says who signed, not that
/// they may do what it says; that is for [`crate::state::State`] to decide.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedOperation {
    id: OpId,
    operation: Operation,
    signers: Vec<OwnerKey>,
}

impl VerifiedOperation {
    /// The identifier.
    pub fn id(&self) -> OpId {
        self.id
    }

    /// The operation.
    pub fn operation(&self) -> &Operation {
        &self.operation
    }

    /// Who signed: at least one key, all different, in order.
    pub fn signers(&self) -> &[OwnerKey] {
        &self.signers
    }
}

fn malformed(detail: impl Into<String>) -> NamesError {
    NamesError::new(NamesCode::OpMalformed, detail)
}

fn signed_bytes(payload: &str) -> Vec<u8> {
    let mut bytes: Vec<u8> = Vec::with_capacity(DOMAIN.len() + payload.len());
    bytes.extend_from_slice(DOMAIN);
    bytes.extend_from_slice(payload.as_bytes());
    bytes
}

impl SignedOperation {
    /// Signs an operation with one or more keys.
    ///
    /// # Errors
    ///
    /// [`NamesCode::OpMalformed`] if there is no key or one is there twice;
    /// [`NamesCode::OpTooLarge`].
    pub fn sign(
        operation: &Operation,
        signers: &[&OwnerSecret],
    ) -> Result<SignedOperation, NamesError> {
        let payload = serde_json::to_string(operation)
            .map_err(|_| malformed("the operation is not expressible as JSON"))?;
        let mut signed = SignedOperation {
            v: OPERATION_VERSION,
            payload,
            signatures: Vec::new(),
        };
        if signers.is_empty() {
            return Err(malformed("nobody signs"));
        }
        for signer in signers {
            signed.add_signature(signer)?;
        }
        Ok(signed)
    }

    /// Adds the signature of one more key.
    ///
    /// # Errors
    ///
    /// [`NamesCode::OpMalformed`] if the key has signed already;
    /// [`NamesCode::OpTooLarge`] if the operation is too long or has
    /// [`MAX_SIGNATURES`] already.
    pub fn add_signature(&mut self, signer: &OwnerSecret) -> Result<(), NamesError> {
        self.check_size()?;
        let key = signer.key();
        let place = match self
            .signatures
            .binary_search_by(|signature| signature.key.cmp(&key))
        {
            Ok(_) => return Err(malformed(format!("{key} has signed already"))),
            Err(place) => place,
        };
        if self.signatures.len() >= MAX_SIGNATURES {
            return Err(NamesError::new(
                NamesCode::OpTooLarge,
                format!("it has {MAX_SIGNATURES} signatures already"),
            ));
        }
        let sig = hex_encode(&signer.sign(&signed_bytes(&self.payload)));
        self.signatures.insert(place, OwnerSignature { key, sig });
        Ok(())
    }

    fn check_size(&self) -> Result<(), NamesError> {
        if self.payload.len() > MAX_OPERATION {
            return Err(NamesError::new(
                NamesCode::OpTooLarge,
                format!("{} bytes, the limit is {MAX_OPERATION}", self.payload.len()),
            ));
        }
        if self.signatures.len() > MAX_SIGNATURES {
            return Err(NamesError::new(
                NamesCode::OpTooLarge,
                format!("{} signatures", self.signatures.len()),
            ));
        }
        Ok(())
    }

    /// The identifier of the operation. Not a sign that it is valid.
    pub fn id(&self) -> OpId {
        OpId::from_bytes(sha_256(&[DOMAIN, self.payload.as_bytes()]))
    }

    /// Checks the form and every signature, and parses the operation.
    ///
    /// # Errors
    ///
    /// In the order of the checks: [`NamesCode::OpMalformed`] for another
    /// version, [`NamesCode::OpTooLarge`], [`NamesCode::OpMalformed`] if there
    /// is no signature or they are not in order, [`NamesCode::OpSignature`] if
    /// any of them is wrong, and [`NamesCode::OpMalformed`] if the payload is
    /// not an operation.
    pub fn verify(&self) -> Result<VerifiedOperation, NamesError> {
        if self.v != OPERATION_VERSION {
            return Err(malformed(format!("version {} is not known", self.v)));
        }
        self.check_size()?;
        if self.signatures.is_empty() {
            return Err(malformed("there is no signature"));
        }
        let signers: Vec<OwnerKey> = self
            .signatures
            .iter()
            .map(|signature| signature.key)
            .collect();
        if !signers.is_sorted_by(|one, next| one < next) {
            return Err(malformed(
                "the signatures are not by different keys in their order",
            ));
        }
        let bytes = signed_bytes(&self.payload);
        for signature in &self.signatures {
            let good = hex_decode_array(&signature.sig)
                .is_some_and(|sig: [u8; 64]| signature.key.verifies(&bytes, &sig));
            if !good {
                return Err(NamesError::new(
                    NamesCode::OpSignature,
                    format!("the signature of {} is wrong", signature.key),
                ));
            }
        }
        let operation: Operation = serde_json::from_str(&self.payload).map_err(|error| {
            malformed(format!(
                "not an operation (line {}, column {})",
                error.line(),
                error.column()
            ))
        })?;
        Ok(VerifiedOperation {
            id: self.id(),
            operation,
            signers,
        })
    }
}

impl TargetChoice {
    fn describe(&self) -> String {
        match self {
            TargetChoice::Keep => "keep what it shows. IF THAT IS NOT PINNED, THE PREVIOUS OWNER \
                                   OF THE NAME CAN STILL CHANGE THE SITE"
                .to_owned(),
            TargetChoice::KeepPinned(pin) => format!(
                "keep the site it shows, in version {} ({}) only",
                pin.seq, pin.record_id
            ),
            TargetChoice::Clear => "show no site".to_owned(),
            TargetChoice::Set(target) => format!("show {target}"),
        }
    }
}

/// A target or the lack of one in words.
pub(crate) fn target_text(target: Option<&Target>) -> String {
    target.map_or_else(|| "no site".to_owned(), Target::to_string)
}

impl Action {
    /// Whether this is valid whatever the version of the record is, and states
    /// version 0. Such an operation is bound to the ownership epoch and to the
    /// operation it is about, so that nobody can delay it by changing something
    /// else.
    pub fn states_no_version(&self) -> bool {
        matches!(
            self,
            Action::TransferAccept { .. }
                | Action::TransferCancel { .. }
                | Action::TransferDecline { .. }
                | Action::RecoveryStart { .. }
                | Action::RecoveryCancel { .. }
                | Action::RecoveryFinish { .. }
                | Action::GuardFinish { .. }
                | Action::GuardVeto { .. }
                | Action::RemoveAdmin { .. }
        )
    }

    /// The word for it, as in its JSON form.
    pub fn word(&self) -> &'static str {
        match self {
            Action::RegisterCommit { .. } => "register-commit",
            Action::Register { .. } => "register",
            Action::SetTarget { .. } => "set-target",
            Action::Renew => "renew",
            Action::SetAdmin { .. } => "set-admin",
            Action::RemoveAdmin { .. } => "remove-admin",
            Action::SetRecovery { .. } => "set-recovery",
            Action::RotateOwner { .. } => "rotate-owner",
            Action::TransferStart { .. } => "transfer-start",
            Action::TransferAccept { .. } => "transfer-accept",
            Action::TransferCancel { .. } => "transfer-cancel",
            Action::TransferDecline { .. } => "transfer-decline",
            Action::RecoveryStart { .. } => "recovery-start",
            Action::RecoveryCancel { .. } => "recovery-cancel",
            Action::RecoveryFinish { .. } => "recovery-finish",
            Action::GuardFinish { .. } => "guard-finish",
            Action::GuardVeto { .. } => "guard-veto",
            Action::SubnameCreate { .. } => "subname-create",
            Action::SubnameRemove { .. } => "subname-remove",
            Action::SubnameRelease { .. } => "subname-release",
        }
    }

    /// What it does, in plain words, one statement each. Every key that gains
    /// something is there in full and with its fingerprint.
    pub fn describe(&self) -> Vec<String> {
        match self {
            Action::RegisterCommit { commitment } => vec![
                "announce the registration of a name, without saying which".to_owned(),
                format!("announcement: {commitment}"),
            ],
            Action::Register { owner, target, .. } => vec![
                "register the name".to_owned(),
                format!("owner: {}", owner.describe()),
                format!("it shows {}", target_text(target.as_ref())),
            ],
            Action::SetTarget { target } => {
                vec![format!("the name shows {}", target_text(target.as_ref()))]
            }
            Action::Renew => vec!["keep the name for one lifetime more".to_owned()],
            Action::SetAdmin {
                key,
                permissions,
                until,
            } => {
                let words: Vec<&str> = permissions.iter().map(|one| one.as_str()).collect();
                vec![
                    "appoint an administrator".to_owned(),
                    format!("administrator: {}", key.describe()),
                    format!("may change: {}", words.join(", ")),
                    format!("until {until} (Unix milliseconds)"),
                ]
            }
            Action::RemoveAdmin { key, appointment } => vec![
                format!("dismiss the administrator {}", key.describe()),
                format!("appointed by {appointment}"),
            ],
            Action::SetRecovery { recovery: None } => {
                vec!["nobody can recover the name any more".to_owned()]
            }
            Action::SetRecovery {
                recovery: Some(recovery),
            } => vec![
                "choose who can recover the name".to_owned(),
                format!("recovery by: {}", recovery.by.describe()),
                format!("after a delay of {} milliseconds", recovery.delay_ms),
                if recovery.owner_can_cancel {
                    "the owner alone can cancel a recovery".to_owned()
                } else {
                    "THE OWNER ALONE CANNOT CANCEL A RECOVERY: THESE KEYS CAN TAKE THE NAME"
                        .to_owned()
                },
                if recovery.guard_ms == 0 {
                    "no guard: who has the keys of the owner can give the name away at once"
                        .to_owned()
                } else {
                    format!(
                        "guard: offers, new keys and changes of this wait {} milliseconds, and \
                         these keys can veto them",
                        recovery.guard_ms
                    )
                },
            ],
            Action::RotateOwner { new_owner } => vec![
                "CHANGE THE KEYS OF THE OWNER".to_owned(),
                format!("new keys: {}", new_owner.describe()),
            ],
            Action::TransferStart {
                to,
                keep_target,
                expires_at,
                note_hash,
            } => {
                let mut lines = vec![
                    "OFFER THE NAME TO A NEW OWNER".to_owned(),
                    format!("recipient: {}", to.describe()),
                    if *keep_target {
                        "the recipient may keep the site it shows".to_owned()
                    } else {
                        "the site it shows does not go along".to_owned()
                    },
                    format!("to be accepted until {expires_at} (Unix milliseconds)"),
                ];
                if let Some(hash) = note_hash {
                    lines.push(format!("agreement about other things: {hash}"));
                }
                lines
            }
            Action::TransferAccept { transfer, target } => vec![
                "ACCEPT THE NAME AND BECOME ITS OWNER".to_owned(),
                format!("transfer: {transfer}"),
                format!("target: {}", target.describe()),
            ],
            Action::TransferCancel { transfer } => {
                vec![format!("cancel the transfer {transfer}")]
            }
            Action::TransferDecline { transfer } => {
                vec![format!("decline the transfer {transfer}")]
            }
            Action::RecoveryStart { new_owner } => vec![
                "START A RECOVERY OF THE NAME".to_owned(),
                format!("new owner: {}", new_owner.describe()),
            ],
            Action::RecoveryCancel { recovery } => vec![format!("cancel the recovery {recovery}")],
            Action::RecoveryFinish { recovery } => vec![
                "FINISH THE RECOVERY OF THE NAME".to_owned(),
                format!("recovery: {recovery}"),
            ],
            Action::GuardFinish { change } => {
                vec![format!("let the waiting change {change} take effect")]
            }
            Action::GuardVeto { change } => vec![format!("stop the waiting change {change}")],
            Action::SubnameCreate { child, mode } => match mode {
                SubnameMode::Delegated { manager } => vec![
                    format!("create {child}, which stays part of this name"),
                    manager.map_or_else(
                        || "manager: nobody".to_owned(),
                        |key| format!("manager: {}", key.describe()),
                    ),
                ],
                SubnameMode::Independent { owner } => vec![
                    format!("CREATE {child} AND GIVE IT AWAY FOR GOOD"),
                    format!("owner: {}", owner.describe()),
                ],
            },
            Action::SubnameRemove { child } => vec![format!("remove {child}")],
            Action::SubnameRelease { child } => vec![format!(
                "make {child} independent for good; it gets the owner of this name"
            )],
        }
    }
}

impl fmt::Display for Operation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.name {
            Some(name) => writeln!(f, "name: {name}")?,
            None => writeln!(f, "name: not stated")?,
        }
        for line in self.action.describe() {
            writeln!(f, "{line}")?;
        }
        if self.action.states_no_version() {
            writeln!(
                f,
                "made for epoch {} of the name, whatever its version",
                self.epoch
            )?;
        } else {
            writeln!(
                f,
                "made for epoch {} and version {} of the name",
                self.epoch, self.version
            )?;
        }
        writeln!(f, "valid until {} (Unix milliseconds)", self.valid_until)?;
        write!(f, "ledger: {}", self.ledger)
    }
}

#[cfg(test)]
mod tests {
    use tur_network::envelope::Envelope;
    use tur_network::identity::NodeSecret;

    use super::*;
    use crate::testing::{name, owner, site};

    fn operation() -> Operation {
        Operation {
            ledger: LedgerId::from_bytes([1; 32]),
            name: Some(name("example.tur")),
            epoch: 2,
            version: 7,
            valid_until: 1000,
            action: Action::SetTarget {
                target: Some(Target::newest(site(1))),
            },
        }
    }

    fn code_of(signed: &SignedOperation) -> NamesCode {
        signed.verify().expect_err("refused").code
    }

    #[test]
    fn an_operation_survives_the_journey() {
        let signed = SignedOperation::sign(&operation(), &[&owner(2), &owner(1)]).expect("signed");
        let text = serde_json::to_string(&signed).expect("written");
        let read: SignedOperation = serde_json::from_str(&text).expect("read");
        let verified = read.verify().expect("good");
        assert_eq!(*verified.operation(), operation());
        assert_eq!(verified.id(), signed.id());
        let mut signers = vec![owner(1).key(), owner(2).key()];
        signers.sort_unstable();
        assert_eq!(verified.signers(), signers);
    }

    #[test]
    fn who_signs_does_not_change_the_identifier() {
        let one = SignedOperation::sign(&operation(), &[&owner(1)]).expect("signed");
        let mut two = one.clone();
        two.add_signature(&owner(2)).expect("added");
        assert_ne!(one, two);
        assert_eq!(one.id(), two.id());
        let mut other = operation();
        other.version = 8;
        let other = SignedOperation::sign(&other, &[&owner(1)]).expect("signed");
        assert_ne!(one.id(), other.id());
    }

    #[test]
    fn a_key_signs_once() {
        let mut signed = SignedOperation::sign(&operation(), &[&owner(1)]).expect("signed");
        let error = signed.add_signature(&owner(1)).expect_err("twice");
        assert_eq!(error.code, NamesCode::OpMalformed);
        // Nor does a copy of the signature count.
        signed.signatures.push(signed.signatures[0].clone());
        assert_eq!(code_of(&signed), NamesCode::OpMalformed);
        assert!(SignedOperation::sign(&operation(), &[]).is_err());
    }

    #[test]
    fn signatures_out_of_order_are_refused() {
        let mut signed =
            SignedOperation::sign(&operation(), &[&owner(1), &owner(2)]).expect("signed");
        signed.signatures.reverse();
        assert_eq!(code_of(&signed), NamesCode::OpMalformed);
        signed.signatures.clear();
        assert_eq!(code_of(&signed), NamesCode::OpMalformed);
    }

    #[test]
    fn one_wrong_signature_spoils_the_operation() {
        let good = SignedOperation::sign(&operation(), &[&owner(1), &owner(2)]).expect("signed");
        let mut changed = good.clone();
        changed.payload = changed.payload.replace(":7,", ":8,");
        assert_ne!(changed, good);
        assert_eq!(code_of(&changed), NamesCode::OpSignature);

        // A signature under another key.
        let mut swapped = good.clone();
        let sig = swapped.signatures[0].sig.clone();
        swapped.signatures[1].sig = sig;
        assert_eq!(code_of(&swapped), NamesCode::OpSignature);

        let mut short = good;
        short.signatures[1].sig.pop();
        assert_eq!(code_of(&short), NamesCode::OpSignature);
    }

    #[test]
    fn a_signature_on_an_operation_is_one_on_nothing_else() {
        // The worst case: one seed for an owner and for a witness.
        let seed = [9; 32];
        let node = NodeSecret::from_seed(seed);
        let secret = OwnerSecret::from_seed(seed);
        let signed = SignedOperation::sign(&operation(), &[&secret]).expect("signed");
        for kind in ["names-block", "names-vote", "names-head", "operation"] {
            // The same payload in the container of blocks and votes.
            let envelope = Envelope::seal(&node, kind, &operation()).expect("sealed");
            let text = serde_json::to_string(&envelope).expect("written");
            let value: serde_json::Value = serde_json::from_str(&text).expect("read");
            let sig = value["sig"].as_str().expect("a signature");
            assert_ne!(sig, signed.signatures[0].sig);

            let mut forged = signed.clone();
            forged.signatures[0].sig = sig.to_owned();
            assert_eq!(code_of(&forged), NamesCode::OpSignature);

            let forged = text.replace(sig, &signed.signatures[0].sig);
            let forged: Envelope = serde_json::from_str(&forged).expect("read");
            assert!(forged.open::<Operation>(kind).is_err());
        }
    }

    #[test]
    fn a_signed_text_that_is_no_operation_is_refused() {
        let good = SignedOperation::sign(&operation(), &[&owner(1)]).expect("signed");
        for (from, to) in [
            ("\"epoch\":2", "\"epoch\":2,\"epoch\":2"),
            ("\"epoch\":2", "\"epoch\":2,\"more\":2"),
            ("\"epoch\":2", "\"epoch\":-2"),
            ("\"epoch\":2", "\"epoch\":2.0"),
            ("\"epoch\":2,", ""),
            // What may be absent has to say so.
            ("\"name\":\"example.tur\",", ""),
            (",\"pin\":null", ""),
            ("example.tur", "Example.tur"),
            ("set-target", "set-owner"),
        ] {
            let payload = good.payload.replace(from, to);
            assert_ne!(payload, good.payload, "{from}");
            let mut signed = SignedOperation {
                v: OPERATION_VERSION,
                payload,
                signatures: Vec::new(),
            };
            signed.add_signature(&owner(1)).expect("signed");
            assert_eq!(code_of(&signed), NamesCode::OpMalformed, "{to}");
        }
    }

    #[test]
    fn size_and_version_have_limits() {
        let mut signed = SignedOperation::sign(&operation(), &[&owner(1)]).expect("signed");
        signed.v = 2;
        assert_eq!(code_of(&signed), NamesCode::OpMalformed);
        signed.v = 1;
        signed.payload = " ".repeat(MAX_OPERATION + 1);
        assert_eq!(code_of(&signed), NamesCode::OpTooLarge);

        let secrets: Vec<OwnerSecret> = (1..=17).map(owner).collect();
        let all: Vec<&OwnerSecret> = secrets.iter().collect();
        assert!(SignedOperation::sign(&operation(), &all[..MAX_SIGNATURES]).is_ok());
        let error = SignedOperation::sign(&operation(), &all).expect_err("one more");
        assert_eq!(error.code, NamesCode::OpTooLarge);
    }

    #[test]
    fn every_action_has_its_word_in_json() {
        let spec = OwnerSpec::single(owner(1).key());
        let id = OpId::from_bytes([1; 32]);
        let child = name("a.example.tur");
        let pinned = Target {
            site: site(1),
            pin: Some(Pin {
                seq: 3,
                record_id: ContentId::of(b"record"),
            }),
        };
        let actions = vec![
            Action::RegisterCommit {
                commitment: Commitment::from_bytes([4; 32]),
            },
            Action::Register {
                owner: spec.clone(),
                target: None,
                salt: Salt::from_bytes([5; 32]),
            },
            Action::RotateOwner {
                new_owner: spec.clone(),
            },
            Action::SetTarget { target: None },
            Action::Renew,
            Action::SetAdmin {
                key: owner(2).key(),
                permissions: Permission::all().to_vec(),
                until: 5,
            },
            Action::RemoveAdmin {
                key: owner(2).key(),
                appointment: id,
            },
            Action::SetRecovery {
                recovery: Some(Recovery::new(spec.clone(), 1)),
            },
            Action::TransferStart {
                to: spec.clone(),
                keep_target: true,
                expires_at: 9,
                note_hash: Some(NoteHash::from_bytes([3; 32])),
            },
            Action::TransferAccept {
                transfer: id,
                target: TargetChoice::Set(pinned),
            },
            Action::TransferCancel { transfer: id },
            Action::TransferDecline { transfer: id },
            Action::RecoveryStart {
                new_owner: spec.clone(),
            },
            Action::RecoveryCancel { recovery: id },
            Action::RecoveryFinish { recovery: id },
            Action::GuardFinish { change: id },
            Action::GuardVeto { change: id },
            Action::SubnameCreate {
                child: child.clone(),
                mode: SubnameMode::Independent { owner: spec },
            },
            Action::SubnameRemove {
                child: child.clone(),
            },
            Action::SubnameRelease { child },
        ];
        for action in actions {
            let text = serde_json::to_string(&action).expect("written");
            assert!(text.contains(&format!("\"{}\"", action.word())), "{text}");
            assert_eq!(serde_json::from_str::<Action>(&text).expect("read"), action);
            assert!(!action.describe().is_empty());
        }
    }

    #[test]
    fn an_announcement_is_for_one_name_owner_and_ledger() {
        let ledger = LedgerId::from_bytes([1; 32]);
        let spec = OwnerSpec::single(owner(1).key());
        let salt = Salt::from_bytes([5; 32]);
        let first = commitment(&ledger, &name("a.tur"), &spec, &salt);
        assert_eq!(first, commitment(&ledger, &name("a.tur"), &spec, &salt));
        let other = OwnerSpec::single(owner(2).key());
        for changed in [
            commitment(&LedgerId::from_bytes([2; 32]), &name("a.tur"), &spec, &salt),
            commitment(&ledger, &name("b.tur"), &spec, &salt),
            commitment(&ledger, &name("a.tur"), &other, &salt),
            commitment(&ledger, &name("a.tur"), &spec, &Salt::from_bytes([6; 32])),
        ] {
            assert_ne!(changed, first);
        }
        // And what is signed does not show the name.
        let action = Action::RegisterCommit { commitment: first };
        assert!(!action.describe().concat().contains("a.tur"));
    }

    #[test]
    fn the_recipient_is_shown_in_full() {
        let to = owner(3).key();
        let mut offer = operation();
        offer.action = Action::TransferStart {
            to: OwnerSpec::single(to),
            keep_target: true,
            expires_at: 9,
            note_hash: None,
        };
        let text = offer.to_string();
        assert!(text.contains("name: example.tur"), "{text}");
        assert!(text.contains(&to.to_string()), "{text}");
        assert!(text.contains(&to.fingerprint()), "{text}");
        assert!(text.contains(&to.spoken()), "{text}");
        assert!(text.contains("valid until 1000"), "{text}");
    }
}
