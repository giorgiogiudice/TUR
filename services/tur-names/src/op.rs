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
//! version of its record, and for a limited time.

use std::fmt;

use serde::{Deserialize, Serialize};
use tur_network::SiteId;
use tur_network::encoding::{hex_decode_array, hex_encode};

use crate::codes::{NamesCode, NamesError};
use crate::ids::{LedgerId, NoteHash, OpId, sha_256};
use crate::name::Name;
use crate::owner::{MAX_OWNER_KEYS, OwnerKey, OwnerSecret, OwnerSpec};

/// The version of the container.
pub const OPERATION_VERSION: u32 = 1;

/// The longest payload, in bytes.
pub const MAX_OPERATION: usize = 8 * 1024;

/// The most signatures on one operation.
pub const MAX_SIGNATURES: usize = MAX_OWNER_KEYS;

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
}

/// What the recipient of a name does with its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TargetChoice {
    /// The name goes on showing the same site.
    Keep,
    /// The name shows no site.
    Clear,
    /// The name shows this site.
    Set(SiteId),
}

/// What a name below another one is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum SubnameMode {
    /// It belongs to the owner of the name above.
    Delegated {
        /// A key that may change its target as well.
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
    /// Register a name under an open suffix. Signed by the new owner.
    Register {
        /// The owner.
        owner: OwnerSpec,
        /// The site the name shows.
        target: Option<SiteId>,
    },
    /// Change or remove the target. The owner, an administrator who may, or
    /// the manager of a delegated name.
    SetTarget {
        /// The site the name shows from now on.
        target: Option<SiteId>,
    },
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
    },
    /// Choose who can recover the name, or nobody. The owner.
    SetRecovery {
        /// The recovery.
        recovery: Option<Recovery>,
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
    /// Stop a recovery. The owner.
    RecoveryCancel,
    /// Finish a recovery when its delay is over. The recovery keys.
    RecoveryFinish,
    /// Create a name one label below. The owner, or an administrator who may.
    /// For a delegated name that exists, its owner replaces the manager.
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
    /// is the name above.
    pub name: Name,
    /// The ownership epoch of the record. Zero for a registration.
    pub epoch: u64,
    /// The version of the record. Zero for a registration.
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
                "it has eight signatures already",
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
            TargetChoice::Keep => "keep the site it shows".to_owned(),
            TargetChoice::Clear => "show no site".to_owned(),
            TargetChoice::Set(site) => format!("show the site {site}"),
        }
    }
}

fn target_text(target: Option<&SiteId>) -> String {
    target.map_or_else(|| "no site".to_owned(), |site| format!("the site {site}"))
}

impl Action {
    /// The word for it, as in its JSON form.
    pub fn word(&self) -> &'static str {
        match self {
            Action::Register { .. } => "register",
            Action::SetTarget { .. } => "set-target",
            Action::SetAdmin { .. } => "set-admin",
            Action::RemoveAdmin { .. } => "remove-admin",
            Action::SetRecovery { .. } => "set-recovery",
            Action::TransferStart { .. } => "transfer-start",
            Action::TransferAccept { .. } => "transfer-accept",
            Action::TransferCancel { .. } => "transfer-cancel",
            Action::TransferDecline { .. } => "transfer-decline",
            Action::RecoveryStart { .. } => "recovery-start",
            Action::RecoveryCancel => "recovery-cancel",
            Action::RecoveryFinish => "recovery-finish",
            Action::SubnameCreate { .. } => "subname-create",
            Action::SubnameRemove { .. } => "subname-remove",
            Action::SubnameRelease { .. } => "subname-release",
        }
    }

    /// What it does, in plain words, one statement each. Every key that gains
    /// something is there in full and with its fingerprint.
    pub fn describe(&self) -> Vec<String> {
        match self {
            Action::Register { owner, target } => vec![
                "register the name".to_owned(),
                format!("owner: {}", owner.describe()),
                format!("it shows {}", target_text(target.as_ref())),
            ],
            Action::SetTarget { target } => {
                vec![format!("the name shows {}", target_text(target.as_ref()))]
            }
            Action::SetAdmin {
                key,
                permissions,
                until,
            } => {
                let words: Vec<&str> = permissions.iter().map(|one| one.as_str()).collect();
                vec![
                    "appoint an administrator".to_owned(),
                    format!("administrator: {key} (fingerprint {})", key.fingerprint()),
                    format!("may change: {}", words.join(", ")),
                    format!("until {until} (Unix milliseconds)"),
                ]
            }
            Action::RemoveAdmin { key } => vec![format!(
                "dismiss the administrator {key} (fingerprint {})",
                key.fingerprint()
            )],
            Action::SetRecovery { recovery: None } => {
                vec!["nobody can recover the name any more".to_owned()]
            }
            Action::SetRecovery {
                recovery: Some(recovery),
            } => vec![
                "choose who can recover the name".to_owned(),
                format!("recovery by: {}", recovery.by.describe()),
                format!("after a delay of {} milliseconds", recovery.delay_ms),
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
            Action::RecoveryCancel => vec!["cancel the recovery".to_owned()],
            Action::RecoveryFinish => vec!["FINISH THE RECOVERY OF THE NAME".to_owned()],
            Action::SubnameCreate { child, mode } => match mode {
                SubnameMode::Delegated { manager } => vec![
                    format!("create {child}, which stays part of this name"),
                    manager.map_or_else(
                        || "manager: nobody".to_owned(),
                        |key| format!("manager: {key} (fingerprint {})", key.fingerprint()),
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
        writeln!(f, "name: {}", self.name)?;
        for line in self.action.describe() {
            writeln!(f, "{line}")?;
        }
        writeln!(
            f,
            "made for epoch {} and version {} of the name",
            self.epoch, self.version
        )?;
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
            name: name("example.tur"),
            epoch: 2,
            version: 7,
            valid_until: 1000,
            action: Action::SetTarget {
                target: Some(site(1)),
            },
        }
    }

    fn code_of(signed: &SignedOperation) -> NamesCode {
        signed.verify().expect_err("refused").code
    }

    #[test]
    fn an_operation_survives_the_journey() {
        let signed =
            SignedOperation::sign(&operation(), &[&owner(2), &owner(1)]).expect("signed");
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

        let secrets: Vec<OwnerSecret> = (1..=9).map(owner).collect();
        let all: Vec<&OwnerSecret> = secrets.iter().collect();
        assert!(SignedOperation::sign(&operation(), &all[..8]).is_ok());
        let error = SignedOperation::sign(&operation(), &all).expect_err("nine");
        assert_eq!(error.code, NamesCode::OpTooLarge);
    }

    #[test]
    fn every_action_has_its_word_in_json() {
        let spec = OwnerSpec::single(owner(1).key());
        let id = OpId::from_bytes([1; 32]);
        let child = name("a.example.tur");
        let actions = vec![
            Action::Register {
                owner: spec.clone(),
                target: None,
            },
            Action::SetTarget { target: None },
            Action::SetAdmin {
                key: owner(2).key(),
                permissions: Permission::all().to_vec(),
                until: 5,
            },
            Action::RemoveAdmin {
                key: owner(2).key(),
            },
            Action::SetRecovery {
                recovery: Some(Recovery {
                    by: spec.clone(),
                    delay_ms: 1,
                }),
            },
            Action::TransferStart {
                to: spec.clone(),
                keep_target: true,
                expires_at: 9,
                note_hash: Some(NoteHash::from_bytes([3; 32])),
            },
            Action::TransferAccept {
                transfer: id,
                target: TargetChoice::Set(site(1)),
            },
            Action::TransferCancel { transfer: id },
            Action::TransferDecline { transfer: id },
            Action::RecoveryStart {
                new_owner: spec.clone(),
            },
            Action::RecoveryCancel,
            Action::RecoveryFinish,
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
        assert!(text.contains("valid until 1000"), "{text}");
    }
}
