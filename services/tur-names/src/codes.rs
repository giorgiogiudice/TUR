// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The error-code registry of the TUR Naming System (specification §29.3),
//! and the error type of this crate.
//!
//! Every code has one registry entry with a title, severity, detection
//! criteria, user message, technical explanation and recovery action.
//! [`NamesCode::entry`] is an exhaustive `match`, so a code without an entry
//! does not compile. The meaning of a released code never changes.
//!
//! The topics: `NAME` for the text of names and their registration; `OP` for
//! operations; `OWNER` for keys and who may do what; `TRANSFER`, `RECOVERY`
//! and `SUB` for those rules; `LEDGER` for the genesis document and saved
//! data; `BLOCK` and `VOTE` for what witnesses say; `SYNC` for fetching the
//! ledger.
//!
//! The family `NAMES` is not registered in `tur-core` yet, so
//! [`NamesCode::error_code`] gives `None` until it is.
//!
//! No text in this registry tells a user to bypass a check; a test scans the
//! registry for such wording.

use std::fmt;

use serde::Serialize;
use tur_core::ErrorCode;
use tur_network::NetworkError;

string_enum! {
    /// How serious the condition behind a code is.
    pub enum Severity {
        /// Nothing is wrong; the code records a normal outcome.
        Info => "info",
        /// The user did not get what was asked for, by design, and nothing is wrong.
        Notice => "notice",
        /// Something needs the user's attention.
        Warning => "warning",
        /// The operation could not be carried out.
        Error => "error",
    }
}

string_enum! {
    /// A stable error code of the TUR Naming System.
    pub enum NamesCode {
        /// A text is not a name.
        NameInvalid => "TUR-NAMES-NAME-001",
        /// The name is not one that anybody may register.
        SuffixClosed => "TUR-NAMES-NAME-002",
        /// The name is registered already.
        NameTaken => "TUR-NAMES-NAME-003",
        /// The name is not registered.
        NameUnknown => "TUR-NAMES-NAME-004",
        /// No commitment for this registration.
        CommitmentMissing => "TUR-NAMES-NAME-005",
        /// The commitment is too recent.
        CommitmentTooYoung => "TUR-NAMES-NAME-006",
        /// The commitment is recorded already.
        CommitmentExists => "TUR-NAMES-NAME-007",
        /// The announcement was recorded before.
        CommitmentUsed => "TUR-NAMES-NAME-008",
        /// The announcement is valid for too long.
        CommitmentLasting => "TUR-NAMES-NAME-009",
        /// The registration of the name is over.
        NameExpired => "TUR-NAMES-NAME-010",
        /// It is too early to renew the name.
        RenewalTooEarly => "TUR-NAMES-NAME-011",
        /// Something is not a signed operation.
        OpMalformed => "TUR-NAMES-OP-001",
        /// The operation is for another ledger.
        OpWrongLedger => "TUR-NAMES-OP-002",
        /// The ownership has changed since the operation was signed.
        OpWrongEpoch => "TUR-NAMES-OP-003",
        /// The record has changed since the operation was signed.
        OpWrongVersion => "TUR-NAMES-OP-004",
        /// The operation is for a later state of the record.
        OpAhead => "TUR-NAMES-OP-005",
        /// The operation is no longer valid.
        OpExpired => "TUR-NAMES-OP-006",
        /// A signature of the operation is wrong.
        OpSignature => "TUR-NAMES-OP-007",
        /// The operation is too large.
        OpTooLarge => "TUR-NAMES-OP-008",
        /// A counter of a record cannot be raised.
        CounterExhausted => "TUR-NAMES-OP-009",
        /// A text is not an owner key.
        OwnerKeyInvalid => "TUR-NAMES-OWNER-001",
        /// An owner description is not usable.
        OwnerSpecInvalid => "TUR-NAMES-OWNER-002",
        /// A signer has no say in this.
        NotAuthorised => "TUR-NAMES-OWNER-003",
        /// Too few signatures.
        ThresholdNotMet => "TUR-NAMES-OWNER-004",
        /// An administrator cannot be appointed like this.
        AdminInvalid => "TUR-NAMES-OWNER-005",
        /// The key is not an administrator.
        AdminUnknown => "TUR-NAMES-OWNER-006",
        /// The time of an administrator is over.
        AdminExpired => "TUR-NAMES-OWNER-007",
        /// The administrator may not do this.
        PermissionMissing => "TUR-NAMES-OWNER-008",
        /// The key registered enough names today.
        RegistrationLimit => "TUR-NAMES-OWNER-009",
        /// There is no key file.
        KeyMissing => "TUR-NAMES-OWNER-010",
        /// The key file exists already.
        KeyExists => "TUR-NAMES-OWNER-011",
        /// The key file can be opened by others.
        KeyPermissions => "TUR-NAMES-OWNER-012",
        /// The key file is not one of an owner key.
        KeyFormat => "TUR-NAMES-OWNER-013",
        /// The new keys have not signed.
        NewOwnerUnproven => "TUR-NAMES-OWNER-014",
        /// A transfer of the name is pending.
        TransferPending => "TUR-NAMES-TRANSFER-001",
        /// There is no such transfer.
        TransferNone => "TUR-NAMES-TRANSFER-002",
        /// The transfer is out of time.
        TransferExpired => "TUR-NAMES-TRANSFER-003",
        /// A transfer cannot be started like this.
        TransferInvalid => "TUR-NAMES-TRANSFER-004",
        /// The transfer does not include the target.
        TransferTargetExcluded => "TUR-NAMES-TRANSFER-005",
        /// No transfer is accepted during a recovery.
        TransferDuringRecovery => "TUR-NAMES-TRANSFER-006",
        /// The name has no recovery keys.
        RecoveryNotConfigured => "TUR-NAMES-RECOVERY-001",
        /// No recovery is pending.
        RecoveryNotPending => "TUR-NAMES-RECOVERY-002",
        /// The delay of the recovery is not over.
        RecoveryTooEarly => "TUR-NAMES-RECOVERY-003",
        /// A recovery of the name is pending.
        RecoveryPending => "TUR-NAMES-RECOVERY-004",
        /// The delay of the recovery is too short.
        RecoveryDelayTooShort => "TUR-NAMES-RECOVERY-005",
        /// The owner alone cannot cancel the recovery.
        RecoveryNotCancellable => "TUR-NAMES-RECOVERY-006",
        /// Another guarded change waits.
        GuardPending => "TUR-NAMES-RECOVERY-007",
        /// No such guarded change waits.
        GuardNotPending => "TUR-NAMES-RECOVERY-008",
        /// The guard time is not over.
        GuardTooEarly => "TUR-NAMES-RECOVERY-009",
        /// The start of the recovery was recorded before.
        RecoveryUsed => "TUR-NAMES-RECOVERY-010",
        /// The start of the recovery is valid for too long.
        RecoveryLasting => "TUR-NAMES-RECOVERY-011",
        /// The name is not one label below.
        ChildInvalid => "TUR-NAMES-SUB-001",
        /// A delegated name cannot do this.
        DelegatedOnly => "TUR-NAMES-SUB-002",
        /// The name below exists already.
        ChildExists => "TUR-NAMES-SUB-003",
        /// The name below is independent.
        ChildIndependent => "TUR-NAMES-SUB-004",
        /// A genesis document is not usable.
        GenesisInvalid => "TUR-NAMES-LEDGER-001",
        /// Two final blocks contradict each other.
        LedgerHalted => "TUR-NAMES-LEDGER-002",
        /// A file could not be read.
        FileUnreadable => "TUR-NAMES-LEDGER-003",
        /// A file could not be written.
        FileUnwritable => "TUR-NAMES-LEDGER-004",
        /// A saved state is not usable.
        StateInvalid => "TUR-NAMES-LEDGER-005",
        /// The system gave no random bytes.
        RandomUnavailable => "TUR-NAMES-LEDGER-006",
        /// A text is not an identifier.
        IdentifierInvalid => "TUR-NAMES-LEDGER-007",
        /// Something is not a signed block.
        BlockMalformed => "TUR-NAMES-BLOCK-001",
        /// The block is not from the leader of its epoch.
        BlockWrongLeader => "TUR-NAMES-BLOCK-002",
        /// The block does not fit where it wants to be.
        BlockWrongPlace => "TUR-NAMES-BLOCK-003",
        /// The block has an operation that is not valid.
        BlockInvalidOperation => "TUR-NAMES-BLOCK-004",
        /// The block states another result.
        BlockStateMismatch => "TUR-NAMES-BLOCK-005",
        /// A leader made two blocks for one epoch.
        BlockEquivocation => "TUR-NAMES-BLOCK-006",
        /// The block lacks votes.
        BlockUncertified => "TUR-NAMES-BLOCK-007",
        /// The block is from the future.
        BlockFuture => "TUR-NAMES-BLOCK-008",
        /// Something is not a vote.
        VoteInvalid => "TUR-NAMES-VOTE-001",
        /// The signer is not a witness.
        NotAWitness => "TUR-NAMES-VOTE-002",
        /// A witness voted twice in one epoch.
        VoteEquivocation => "TUR-NAMES-VOTE-003",
        /// A message is not usable.
        MessageInvalid => "TUR-NAMES-SYNC-001",
        /// There are final blocks this computer does not have.
        Behind => "TUR-NAMES-SYNC-002",
        /// Too few witnesses confirm that nothing is missing.
        Unconfirmed => "TUR-NAMES-SYNC-003",
        /// The witness has no room for the operation.
        PendingFull => "TUR-NAMES-SYNC-004",
    }
}

/// One entry of the registry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CodeEntry {
    /// The code.
    pub code: NamesCode,
    /// A short title.
    pub title: &'static str,
    /// How serious it is.
    pub severity: Severity,
    /// When the code is given.
    pub detection: &'static str,
    /// What a person is told.
    pub user_message: &'static str,
    /// Why it is so.
    pub technical_explanation: &'static str,
    /// What a person can do.
    pub recovery_action: &'static str,
}

impl NamesCode {
    /// The registry entry of this code.
    pub fn entry(self) -> CodeEntry {
        match self {
            NamesCode::NameInvalid => CodeEntry {
                code: self,
                title: "Name not valid",
                severity: Severity::Error,
                detection: "A text has a character, a length or a form that no name has.",
                user_message: "This is not a valid name.",
                technical_explanation: "A name is two or more parts of a-z, 0-9 and hyphens, \
                                        joined by dots. Upper case, letters of other scripts and \
                                        parts like xn--, which stand for such letters, are not \
                                        part of this version.",
                recovery_action: "Check the spelling of the name.",
            },
            NamesCode::SuffixClosed => CodeEntry {
                code: self,
                title: "Name cannot be registered",
                severity: Severity::Error,
                detection: "A registration is for a name that is not exactly one label under an \
                            open suffix of the ledger.",
                user_message: "This name cannot be registered on this ledger.",
                technical_explanation: "The genesis document lists the suffixes under which names \
                                        are registered. Everything below a registered name is \
                                        created by its owner.",
                recovery_action: "Choose a name directly under one of the open suffixes, or ask \
                                  the owner of the name above it.",
            },
            NamesCode::NameTaken => CodeEntry {
                code: self,
                title: "Name is taken",
                severity: Severity::Notice,
                detection: "A registration is for a name that has an owner.",
                user_message: "This name belongs to somebody already.",
                technical_explanation: "The first valid registration in the order of the ledger \
                                        gets the name. A registration that is applied is refused \
                                        with this code when it comes again.",
                recovery_action: "Choose another name, or ask its owner to transfer it.",
            },
            NamesCode::NameUnknown => CodeEntry {
                code: self,
                title: "Name is not registered",
                severity: Severity::Notice,
                detection: "An operation or a question is about a name without a record.",
                user_message: "Nobody has registered this name, as far as this computer knows.",
                technical_explanation: "The answer is from the last final block this computer has \
                                        verified.",
                recovery_action: "Check the spelling. If the name was registered a moment ago, try \
                                  again shortly.",
            },
            NamesCode::CommitmentMissing => CodeEntry {
                code: self,
                title: "Registration was not announced",
                severity: Severity::Notice,
                detection: "A registration comes without a commitment to this name, owner and \
                            salt, or the commitment is too old.",
                user_message: "The name was not reserved for this owner before, or too long ago.",
                technical_explanation: "A name is first announced as a hash that does not show it. \
                                        Otherwise whoever passes a registration on could take the \
                                        name first.",
                recovery_action: "Record a commitment, wait for the time the ledger asks for, and \
                                  register then.",
            },
            NamesCode::CommitmentTooYoung => CodeEntry {
                code: self,
                title: "Too early to register",
                severity: Severity::Notice,
                detection: "A registration comes before its commitment has the age the genesis \
                            document asks for.",
                user_message: "The announcement of this name is too recent. Wait a little.",
                technical_explanation: "The commitment has to be settled before anybody sees the \
                                        name.",
                recovery_action: "Send the registration again when the time is over.",
            },
            NamesCode::CommitmentExists => CodeEntry {
                code: self,
                title: "Announced already",
                severity: Severity::Notice,
                detection: "The same commitment is recorded and still counts.",
                user_message: "This announcement is recorded already, so nothing more is needed.",
                technical_explanation: "The first record of a commitment stays. It counts for the \
                                        owner it was made for, whoever sent it.",
                recovery_action: "Register the name when the time is over.",
            },
            NamesCode::CommitmentUsed => CodeEntry {
                code: self,
                title: "Announcement was recorded before",
                severity: Severity::Notice,
                detection: "A commitment operation is one that the ledger applied before, and its \
                            time is not over yet.",
                user_message: "This announcement was recorded before and is not recorded again.",
                technical_explanation: "The ledger remembers every commitment operation until its \
                                        last valid moment. Otherwise anybody could send it again \
                                        after its use, and it would count against the daily limit \
                                        of whoever signed it.",
                recovery_action: "Make a new announcement, with a new random part, to register \
                                  another name.",
            },
            NamesCode::CommitmentLasting => CodeEntry {
                code: self,
                title: "Announcement is valid for too long",
                severity: Severity::Error,
                detection: "A commitment operation is valid for longer than the longest age of a \
                            commitment and one hour after the block.",
                user_message: "This announcement is valid for too long.",
                technical_explanation: "The ledger has to remember a commitment operation until \
                                        its last valid moment, so that moment has to be near.",
                recovery_action: "Sign the announcement again with an earlier last moment.",
            },
            NamesCode::NameExpired => CodeEntry {
                code: self,
                title: "Name has expired",
                severity: Severity::Warning,
                detection: "An operation other than a renewal or a recovery came for a name whose \
                            lifetime is over.",
                user_message: "The registration of this name is over. It shows nothing until its \
                               owner renews it.",
                technical_explanation: "After its lifetime a name shows nothing for the grace \
                                        period of the ledger. Only its owner can renew it then. \
                                        After the grace period anybody can register it like a new \
                                        one.",
                recovery_action: "As the owner, renew the name. If the grace period is over as \
                                  well, announce and register it again.",
            },
            NamesCode::RenewalTooEarly => CodeEntry {
                code: self,
                title: "Too early to renew",
                severity: Severity::Notice,
                detection: "A renewal came before the last third of the lifetime of a name.",
                user_message: "The name is registered for long enough and cannot be renewed yet.",
                technical_explanation: "A renewal adds one lifetime. If it were possible at any \
                                        time, somebody could keep a name for centuries with one \
                                        key that is lost one day.",
                recovery_action: "Renew the name in the last third of its lifetime.",
            },
            NamesCode::OpMalformed => CodeEntry {
                code: self,
                title: "Operation not readable",
                severity: Severity::Error,
                detection: "The container or the statement in it is not of the expected form, or \
                            the signatures are not in order.",
                user_message: "This is not an operation this version can read.",
                technical_explanation: "Operations are read strictly: an unknown property, a \
                                        missing one or an unknown version is refused.",
                recovery_action: "Create the operation again with this version of the program.",
            },
            NamesCode::OpWrongLedger => CodeEntry {
                code: self,
                title: "Operation for another ledger",
                severity: Severity::Error,
                detection: "The ledger an operation names is not this one.",
                user_message: "This operation was signed for another ledger and has no effect \
                               here.",
                technical_explanation: "The identifier of the ledger is part of what is signed.",
                recovery_action: "Create the operation with the genesis document of this ledger.",
            },
            NamesCode::OpWrongEpoch => CodeEntry {
                code: self,
                title: "Ownership has changed",
                severity: Severity::Notice,
                detection: "The ownership epoch an operation was made for is over.",
                user_message: "This change was signed before the name changed hands and has no \
                               effect any more.",
                technical_explanation: "Every transfer, recovery and change of the owner's keys \
                                        raises the ownership epoch of a name, and an operation is \
                                        valid for one epoch only.",
                recovery_action: "Look at the name again. If you are its owner, sign the change \
                                  anew.",
            },
            NamesCode::OpWrongVersion => CodeEntry {
                code: self,
                title: "Name has changed meanwhile",
                severity: Severity::Notice,
                detection: "The record has a higher version than the one an operation was made \
                            for. An operation that was applied and comes again has this code too.",
                user_message: "The name was changed after this operation was signed, so it has no \
                               effect.",
                technical_explanation: "Every applied operation raises the version, and an \
                                        operation is valid for one version only. So none is \
                                        applied twice, and of two that compete one is applied.",
                recovery_action: "Look at the name again and sign the change anew if you still \
                                  want it.",
            },
            NamesCode::OpAhead => CodeEntry {
                code: self,
                title: "Operation is ahead",
                severity: Severity::Notice,
                detection: "The epoch or version an operation was made for has not been reached, \
                            or the operation it is about is not recorded.",
                user_message: "This change follows another one that is not recorded yet.",
                technical_explanation: "An operation that was made for a later version can become \
                                        valid when the ones before it are applied.",
                recovery_action: "Wait until the earlier change is final.",
            },
            NamesCode::OpExpired => CodeEntry {
                code: self,
                title: "Operation has expired",
                severity: Severity::Notice,
                detection: "The time of the ledger is past the time until which an operation is \
                            valid.",
                user_message: "This change was not recorded in time and has no effect any more.",
                technical_explanation: "The time of a block is its epoch. An operation states the \
                                        last time at which it may be applied.",
                recovery_action: "Sign the change anew.",
            },
            NamesCode::OpSignature => CodeEntry {
                code: self,
                title: "Signature not valid",
                severity: Severity::Error,
                detection: "A signature of an operation does not fit its key and its text.",
                user_message: "This operation was changed after it was signed, or it was not \
                               signed by the key it names.",
                technical_explanation: "Every signature has to be valid. One wrong signature makes \
                                        the whole operation invalid.",
                recovery_action: "Create and sign the operation again. Do not use one from an \
                                  unknown source.",
            },
            NamesCode::OpTooLarge => CodeEntry {
                code: self,
                title: "Operation too large",
                severity: Severity::Error,
                detection: "An operation is longer than 8 KiB or has more than eight signatures.",
                user_message: "This operation is too large.",
                technical_explanation: "No operation of this version needs that much.",
                recovery_action: "Create the operation again with this version of the program.",
            },
            NamesCode::CounterExhausted => CodeEntry {
                code: self,
                title: "Record cannot change any more",
                severity: Severity::Error,
                detection: "The version or the epoch of a record has reached the largest number.",
                user_message: "This name cannot be changed any more.",
                technical_explanation: "The counters have 64 bits. This does not happen in \
                                        practice.",
                recovery_action: "Report this as a fault.",
            },
            NamesCode::OwnerKeyInvalid => CodeEntry {
                code: self,
                title: "Not an owner key",
                severity: Severity::Error,
                detection: "A text is not the letter o and 64 characters of a-z and 2-7, its \
                            checksum is wrong, or it is for a signature scheme this version does \
                            not know.",
                user_message: "This is not the key of an owner of names.",
                technical_explanation: "The checksum finds a mistyped or incomplete key. Computers \
                                        and sites have identifiers of other forms, so that one is \
                                        not taken for another.",
                recovery_action: "Compare the key with the original, or ask for it again. It \
                                  begins with the letter o.",
            },
            NamesCode::OwnerSpecInvalid => CodeEntry {
                code: self,
                title: "Owner description not valid",
                severity: Severity::Error,
                detection: "There is no key, there are more than eight, one is there twice, or the \
                            number of required signatures does not go with them.",
                user_message: "The keys of the owner, or how many of them have to sign, are not \
                               valid.",
                technical_explanation: "An owner is one to eight different keys and a number of \
                                        signatures from one to the number of keys.",
                recovery_action: "Check the keys and the number of required signatures.",
            },
            NamesCode::NotAuthorised => CodeEntry {
                code: self,
                title: "Not allowed to change this name",
                severity: Severity::Error,
                detection: "An operation is signed by a key that may not do this with the name \
                            now.",
                user_message: "The key that signed this change has no right to make it.",
                technical_explanation: "Who may do what is in the record of the name: its owner, \
                                        its administrators, its recovery keys, or the recipient of \
                                        a transfer. Previous owners and their administrators have \
                                        no rights.",
                recovery_action: "Sign with the right key, or ask the owner of the name.",
            },
            NamesCode::ThresholdNotMet => CodeEntry {
                code: self,
                title: "More signatures are needed",
                severity: Severity::Notice,
                detection: "Fewer keys have signed than the owner description requires.",
                user_message: "More of the owners have to sign this change.",
                technical_explanation: "The name belongs to several keys, and a number of them has \
                                        to sign the same text.",
                recovery_action: "Pass the operation on to the other owners and let them add their \
                                  signatures.",
            },
            NamesCode::AdminInvalid => CodeEntry {
                code: self,
                title: "Administrator not valid",
                severity: Severity::Error,
                detection: "The permissions are empty, repeated or not in order, the time is over, \
                            or there are sixteen administrators already.",
                user_message: "The administrator was not appointed.",
                technical_explanation: "An administrator has at least one permission and a time \
                                        until which it is valid.",
                recovery_action: "Check the permissions and the time.",
            },
            NamesCode::AdminUnknown => CodeEntry {
                code: self,
                title: "Not an administrator",
                severity: Severity::Notice,
                detection: "An administrator is to be removed who is not in the record.",
                user_message: "This key is not an administrator of the name.",
                technical_explanation: "A transfer and a recovery remove every administrator.",
                recovery_action: "Look at the list of administrators of the name.",
            },
            NamesCode::AdminExpired => CodeEntry {
                code: self,
                title: "Administrator's time is over",
                severity: Severity::Notice,
                detection: "An administrator signed an operation for a time after the end of the \
                            appointment.",
                user_message: "The appointment of this administrator has ended.",
                technical_explanation: "The time of the block decides.",
                recovery_action: "Ask the owner of the name to appoint the administrator again.",
            },
            NamesCode::PermissionMissing => CodeEntry {
                code: self,
                title: "Administrator may not do this",
                severity: Severity::Notice,
                detection: "An administrator signed an operation that needs another permission, or \
                            that only the owner may do.",
                user_message: "This administrator may not make this change.",
                technical_explanation: "Administrators can be allowed to change the target and to \
                                        create delegated names below. Everything else is for the \
                                        owner.",
                recovery_action: "Ask the owner of the name to make the change or to allow it.",
            },
            NamesCode::RegistrationLimit => CodeEntry {
                code: self,
                title: "Too many registrations today",
                severity: Severity::Notice,
                detection: "A key that signed a commitment has reached the number of them allowed \
                            in one day.",
                user_message: "No more names can be announced with this key today.",
                technical_explanation: "Days are counted in the time of the ledger, in UTC. The \
                                        limit is a placeholder: whoever makes many keys gets \
                                        around it.",
                recovery_action: "Try again tomorrow.",
            },
            NamesCode::KeyMissing => CodeEntry {
                code: self,
                title: "Key file not found",
                severity: Severity::Error,
                detection: "The file of an owner key does not exist.",
                user_message: "The key file was not found.",
                technical_explanation: "The key is kept in one file and nowhere else.",
                recovery_action: "Check the path, or create a key.",
            },
            NamesCode::KeyExists => CodeEntry {
                code: self,
                title: "Key file exists",
                severity: Severity::Error,
                detection: "A new key was to be written where a file is.",
                user_message: "There is a file with this name already. It was not changed.",
                technical_explanation: "A key is never replaced, because whoever loses it loses \
                                        the names it owns.",
                recovery_action: "Choose another path.",
            },
            NamesCode::KeyPermissions => CodeEntry {
                code: self,
                title: "Key file is not private",
                severity: Severity::Error,
                detection: "The group or other users have access to the key file.",
                user_message: "Other users of this computer can open the key file, so it was not \
                               used.",
                technical_explanation: "The file has to have mode 0600.",
                recovery_action: "Give access to the file to yourself only. If somebody else may \
                                  have read it, move the names to a new key.",
            },
            NamesCode::KeyFormat => CodeEntry {
                code: self,
                title: "Key file not readable",
                severity: Severity::Error,
                detection: "The file is not an owner key file of this version.",
                user_message: "This file does not hold an owner key.",
                technical_explanation: "Files of node keys and site keys have the same form and \
                                        another kind, and are refused.",
                recovery_action: "Use the file that was created for the owner key.",
            },
            NamesCode::NewOwnerUnproven => CodeEntry {
                code: self,
                title: "New keys have not signed",
                severity: Severity::Error,
                detection: "A change of the keys, or the start of a recovery, lacks signatures of \
                            the new owner.",
                user_message: "The new owner has to sign this as well.",
                technical_explanation: "As many of the new keys have to sign as the new owner \
                                        needs for anything else. That proves that somebody has \
                                        these keys; a name given to keys that nobody has is lost.",
                recovery_action: "Let the holders of the new keys add their signatures to the same \
                                  file.",
            },
            NamesCode::TransferPending => CodeEntry {
                code: self,
                title: "Transfer is pending",
                severity: Severity::Notice,
                detection: "An operation came for a name with a pending transfer, and it does not \
                            end that transfer.",
                user_message: "The name is being transferred. Until that is accepted, cancelled, \
                               declined or out of time, nothing else can be changed.",
                technical_explanation: "This keeps what the recipient accepts the same as what was \
                                        offered.",
                recovery_action: "Cancel the transfer first, or wait for the recipient.",
            },
            NamesCode::TransferNone => CodeEntry {
                code: self,
                title: "No such transfer",
                severity: Severity::Notice,
                detection: "An operation refers to a transfer that is not the pending one.",
                user_message: "This transfer is not pending.",
                technical_explanation: "It was accepted, cancelled or declined before, or it never \
                                        was there.",
                recovery_action: "Look at the history of the name.",
            },
            NamesCode::TransferExpired => CodeEntry {
                code: self,
                title: "Transfer has expired",
                severity: Severity::Notice,
                detection: "A transfer was answered or cancelled after its last moment.",
                user_message: "The transfer was not accepted in time. The name stays with its \
                               owner.",
                technical_explanation: "The time of the block that would hold the answer decides.",
                recovery_action: "Ask the owner to start the transfer again.",
            },
            NamesCode::TransferInvalid => CodeEntry {
                code: self,
                title: "Transfer not valid",
                severity: Severity::Error,
                detection: "The recipient is the owner, the last moment for accepting is over \
                            already, or a target is to be pinned and there is none.",
                user_message: "The transfer cannot be done like this.",
                technical_explanation: "A transfer needs another recipient and a time in the \
                                        future.",
                recovery_action: "Check the recipient and the time.",
            },
            NamesCode::TransferTargetExcluded => CodeEntry {
                code: self,
                title: "Target is not part of the transfer",
                severity: Severity::Notice,
                detection: "A recipient asked to keep the target, and the owner had excluded it.",
                user_message: "The owner transfers this name without the site it shows. Choose to \
                               show none or another one.",
                technical_explanation: "The owner decides at the start of a transfer whether the \
                                        target may be kept.",
                recovery_action: "Accept again and either clear the target or set your own.",
            },
            NamesCode::TransferDuringRecovery => CodeEntry {
                code: self,
                title: "Recovery is pending",
                severity: Severity::Warning,
                detection: "A transfer is to be accepted while a recovery of the name is pending.",
                user_message: "Somebody is recovering this name, so it cannot be transferred now.",
                technical_explanation: "Otherwise a stolen key could be used to transfer the name \
                                        away before the recovery is finished.",
                recovery_action: "Ask the owner about the recovery before you go on.",
            },
            NamesCode::RecoveryNotConfigured => CodeEntry {
                code: self,
                title: "No recovery is set up",
                severity: Severity::Error,
                detection: "A recovery is to be started for a name without recovery keys.",
                user_message: "No recovery was set up for this name.",
                technical_explanation: "Recovery keys are chosen by the owner beforehand. Nobody \
                                        else can recover a name, whoever runs the ledger.",
                recovery_action: "Look for the owner key.",
            },
            NamesCode::RecoveryNotPending => CodeEntry {
                code: self,
                title: "No recovery is pending",
                severity: Severity::Notice,
                detection: "A recovery is to be cancelled or finished, and it is not pending any \
                            more.",
                user_message: "No recovery of this name is pending.",
                technical_explanation: "It was cancelled or finished before.",
                recovery_action: "Look at the history of the name.",
            },
            NamesCode::RecoveryTooEarly => CodeEntry {
                code: self,
                title: "Recovery is not ready",
                severity: Severity::Notice,
                detection: "A recovery is to be finished before its delay is over.",
                user_message: "The recovery cannot be finished yet.",
                technical_explanation: "The delay gives the owner time to see the recovery and to \
                                        cancel it.",
                recovery_action: "Try again when the delay is over.",
            },
            NamesCode::RecoveryPending => CodeEntry {
                code: self,
                title: "Recovery is pending",
                severity: Severity::Warning,
                detection: "An operation came that is not possible while a recovery is pending.",
                user_message: "Somebody is recovering this name. Until that ends, this cannot be \
                               changed.",
                technical_explanation: "A new transfer, new keys and a second recovery have to \
                                        wait. New recovery keys as well, unless the owner alone \
                                        can cancel the recovery and there is no guard.",
                recovery_action: "If you are the owner and did not ask for the recovery, cancel it \
                                  now.",
            },
            NamesCode::RecoveryDelayTooShort => CodeEntry {
                code: self,
                title: "Recovery delay too short",
                severity: Severity::Error,
                detection: "The delay is shorter than the genesis document allows.",
                user_message: "The recovery was not set up, because its delay is too short.",
                technical_explanation: "The delay is the time in which the owner can notice and \
                                        cancel a recovery.",
                recovery_action: "Choose a longer delay.",
            },
            NamesCode::RecoveryNotCancellable => CodeEntry {
                code: self,
                title: "Owner alone cannot cancel",
                severity: Severity::Notice,
                detection: "A cancellation of a recovery lacks signatures of the recovery keys, \
                            and the settings of the name ask for them.",
                user_message: "This recovery can be cancelled only by the owner and the recovery \
                               keys together.",
                technical_explanation: "The owner chose this with the recovery keys. It keeps \
                                        somebody who stole the key of the owner from stopping the \
                                        recovery.",
                recovery_action: "Ask the holders of the recovery keys to sign the cancellation as \
                                  well.",
            },
            NamesCode::GuardPending => CodeEntry {
                code: self,
                title: "A guarded change is waiting",
                severity: Severity::Notice,
                detection: "A change that the guard of the name covers came while another one \
                            waits.",
                user_message: "Another important change of this name is waiting for its guard \
                               time.",
                technical_explanation: "One guarded change waits at a time, so that the recovery \
                                        keys have one thing to look at.",
                recovery_action: "Finish the waiting change when its time is over, or withdraw it.",
            },
            NamesCode::GuardNotPending => CodeEntry {
                code: self,
                title: "No such guarded change",
                severity: Severity::Notice,
                detection: "An operation refers to a guarded change that does not wait.",
                user_message: "This change is not waiting.",
                technical_explanation: "It took effect, was vetoed or withdrawn before, or ended \
                                        with a recovery.",
                recovery_action: "Look at the history of the name.",
            },
            NamesCode::GuardTooEarly => CodeEntry {
                code: self,
                title: "Guard time is not over",
                severity: Severity::Notice,
                detection: "The owner finishes a guarded change before its guard time is over.",
                user_message: "This change has to wait longer, so that the recovery keys can \
                               object.",
                technical_explanation: "The owner chose the guard time with the recovery keys. \
                                        Until the change takes effect they can veto it.",
                recovery_action: "Wait until the time shown for the change.",
            },
            NamesCode::RecoveryUsed => CodeEntry {
                code: self,
                title: "Start of the recovery was recorded before",
                severity: Severity::Notice,
                detection: "A recovery-start is one that the ledger applied before, and its time \
                            is not over yet.",
                user_message: "This start of a recovery was recorded before and does not count \
                               again.",
                technical_explanation: "The operation states no version, so that nobody can delay \
                                        it. Instead the ledger remembers it until its last valid \
                                        moment. Otherwise a recovery that was cancelled could be \
                                        started again by anybody who has the old operation.",
                recovery_action: "If the recovery is to start again, sign a new operation with the \
                                  recovery keys.",
            },
            NamesCode::RecoveryLasting => CodeEntry {
                code: self,
                title: "Start of the recovery is valid for too long",
                severity: Severity::Error,
                detection: "A recovery-start is valid for longer than seven days after the block.",
                user_message: "This start of a recovery is valid for too long.",
                technical_explanation: "The ledger has to remember the operation until its last \
                                        valid moment, so that moment has to be near.",
                recovery_action: "Sign it again with an earlier last moment, or send it when that \
                                  moment is less than seven days away.",
            },
            NamesCode::ChildInvalid => CodeEntry {
                code: self,
                title: "Not a name directly below",
                severity: Severity::Error,
                detection: "An operation on a name below another one names something else.",
                user_message: "This name is not directly below the other one.",
                technical_explanation: "Each name has authority over the names one label below it.",
                recovery_action: "Check the spelling of both names.",
            },
            NamesCode::DelegatedOnly => CodeEntry {
                code: self,
                title: "Name is managed from above",
                severity: Severity::Error,
                detection: "An operation other than changing the target came for a delegated name.",
                user_message: "This name belongs to the one above it and cannot be changed like \
                               this.",
                technical_explanation: "A delegated name has no owner of its own. It can be \
                                        released, and is independent from then on.",
                recovery_action: "Make the change on the name above it.",
            },
            NamesCode::ChildExists => CodeEntry {
                code: self,
                title: "Name exists already",
                severity: Severity::Notice,
                detection: "A name is to be created that exists and that cannot be replaced by the \
                            one who asks.",
                user_message: "This name exists already.",
                technical_explanation: "An independent name is never changed from above. The \
                                        manager of a delegated one is replaced by the owner of the \
                                        name above only.",
                recovery_action: "Choose another name.",
            },
            NamesCode::ChildIndependent => CodeEntry {
                code: self,
                title: "Name is independent",
                severity: Severity::Notice,
                detection: "A name is to be removed or released that has an owner of its own.",
                user_message: "This name has an owner of its own and cannot be changed from above.",
                technical_explanation: "The owner of the name above gave this up when the name \
                                        became independent.",
                recovery_action: "Ask the owner of the name.",
            },
            NamesCode::GenesisInvalid => CodeEntry {
                code: self,
                title: "Ledger description not valid",
                severity: Severity::Error,
                detection: "The genesis document has an unknown form or a value outside its \
                            limits.",
                user_message: "This does not describe a ledger this version can take part in.",
                technical_explanation: "The document fixes the witnesses, the length of an epoch, \
                                        the open suffixes and the limits.",
                recovery_action: "Get the genesis document again from where the ledger is \
                                  described.",
            },
            NamesCode::LedgerHalted => CodeEntry {
                code: self,
                title: "Ledger has contradicted itself",
                severity: Severity::Error,
                detection: "Two blocks were final that cannot both be.",
                user_message: "The ledger is not reliable any more. This computer has stopped \
                               following it.",
                technical_explanation: "This is possible only if a third of the witnesses or more \
                                        broke the rules. The signed proof is kept.",
                recovery_action: "Do not rely on recent changes. Contact the people who run the \
                                  witnesses and show them the proof.",
            },
            NamesCode::FileUnreadable => CodeEntry {
                code: self,
                title: "File not readable",
                severity: Severity::Error,
                detection: "The system reported an error while a file was read.",
                user_message: "A file could not be read.",
                technical_explanation: "The technical detail has the path and the reason.",
                recovery_action: "Check that the file exists and that you may read it.",
            },
            NamesCode::FileUnwritable => CodeEntry {
                code: self,
                title: "File not writable",
                severity: Severity::Error,
                detection: "The system reported an error while a file was written, or there is a \
                            file already.",
                user_message: "A file could not be written.",
                technical_explanation: "The technical detail has the path and the reason.",
                recovery_action: "Check the path, the space on the disk and whether the file \
                                  exists.",
            },
            NamesCode::StateInvalid => CodeEntry {
                code: self,
                title: "Saved state not valid",
                severity: Severity::Error,
                detection: "A saved state has an unknown form, or its content does not have the \
                            hash it states.",
                user_message: "The saved state of the ledger is damaged or from another version.",
                technical_explanation: "The hash of every record is computed again when a saved \
                                        state is read.",
                recovery_action: "Remove the saved state and let it be fetched and verified again.",
            },
            NamesCode::RandomUnavailable => CodeEntry {
                code: self,
                title: "No random numbers",
                severity: Severity::Error,
                detection: "The random generator of the system reported an error.",
                user_message: "No key was created, because this computer gave no random numbers.",
                technical_explanation: "Keys are made only from the random generator of the \
                                        system.",
                recovery_action: "Restart the computer and try again.",
            },
            NamesCode::IdentifierInvalid => CodeEntry {
                code: self,
                title: "Identifier not valid",
                severity: Severity::Error,
                detection: "A text is not 64 lowercase hexadecimal digits.",
                user_message: "This is not an identifier of a ledger, an operation or a block.",
                technical_explanation: "These identifiers are hashes, written in one form only.",
                recovery_action: "Copy the whole identifier.",
            },
            NamesCode::BlockMalformed => CodeEntry {
                code: self,
                title: "Block not readable",
                severity: Severity::Warning,
                detection: "A block has a wrong signature or form, or is for another ledger, or \
                            has too many operations.",
                user_message: "A computer sent something that is not a block of this ledger.",
                technical_explanation: "Nothing of it was used.",
                recovery_action: "No action is needed.",
            },
            NamesCode::BlockWrongLeader => CodeEntry {
                code: self,
                title: "Block from the wrong witness",
                severity: Severity::Warning,
                detection: "The signer of a block is not the leader of the epoch it names.",
                user_message: "A witness made a block when it was not its turn.",
                technical_explanation: "The leader of every epoch follows from the genesis \
                                        document.",
                recovery_action: "No action is needed. If it goes on, tell the people who run the \
                                  witnesses.",
            },
            NamesCode::BlockWrongPlace => CodeEntry {
                code: self,
                title: "Block in the wrong place",
                severity: Severity::Warning,
                detection: "The height or the epoch of a block does not follow its parent, or it \
                            is a branch from before the last final block.",
                user_message: "A block was refused because it does not continue the ledger.",
                technical_explanation: "Final blocks are never replaced.",
                recovery_action: "No action is needed.",
            },
            NamesCode::BlockInvalidOperation => CodeEntry {
                code: self,
                title: "Block with an invalid change",
                severity: Severity::Warning,
                detection: "An operation in a block is not valid after the ones before it.",
                user_message: "A witness proposed a change that is not allowed. It was refused.",
                technical_explanation: "Every computer checks every operation itself. One that is \
                                        invalid makes the whole block invalid.",
                recovery_action: "No action is needed. If it goes on, tell the people who run the \
                                  witnesses.",
            },
            NamesCode::BlockStateMismatch => CodeEntry {
                code: self,
                title: "Block with a wrong result",
                severity: Severity::Warning,
                detection: "The state after the operations of a block does not have the hash the \
                            block states.",
                user_message: "A witness and this computer disagree about the result of a change. \
                               The block was refused.",
                technical_explanation: "Either the witness is wrong or one of the two runs a \
                                        version with other rules.",
                recovery_action: "Check that this computer has the current version.",
            },
            NamesCode::BlockEquivocation => CodeEntry {
                code: self,
                title: "Witness contradicted itself",
                severity: Severity::Warning,
                detection: "There are two different blocks of one witness for one epoch.",
                user_message: "A witness broke the rules. The ledger goes on without harm as long \
                               as few do.",
                technical_explanation: "The two signed statements are kept as proof.",
                recovery_action: "Tell the people who run the witnesses and show them the proof.",
            },
            NamesCode::BlockUncertified => CodeEntry {
                code: self,
                title: "Block without enough votes",
                severity: Severity::Warning,
                detection: "A block was handed over as agreed, and fewer than two thirds of the \
                            witnesses voted for it.",
                user_message: "A computer claimed something about the ledger that it could not \
                               prove. It was not believed.",
                technical_explanation: "This computer counts the votes and checks every signature \
                                        itself.",
                recovery_action: "No action is needed. Another witness is asked.",
            },
            NamesCode::BlockFuture => CodeEntry {
                code: self,
                title: "Block from the future",
                severity: Severity::Warning,
                detection: "The epoch of a block, a vote or a statement is later than the clock of \
                            this computer allows.",
                user_message: "A witness and this computer have clocks that differ.",
                technical_explanation: "Witnesses need clocks that agree to much less than an \
                                        epoch.",
                recovery_action: "Check the clock of this computer. What is from the future counts \
                                  when its time comes.",
            },
            NamesCode::VoteInvalid => CodeEntry {
                code: self,
                title: "Vote not valid",
                severity: Severity::Warning,
                detection: "A vote has a wrong signature or form, or is for another ledger or \
                            epoch than its block.",
                user_message: "A computer sent something that is not a vote of this ledger.",
                technical_explanation: "It was not counted.",
                recovery_action: "No action is needed.",
            },
            NamesCode::NotAWitness => CodeEntry {
                code: self,
                title: "Not a witness of this ledger",
                severity: Severity::Warning,
                detection: "A block, a vote or a statement about the ledger is signed by a key the \
                            genesis document does not name.",
                user_message: "A computer that is not a witness tried to act as one.",
                technical_explanation: "Witnesses are named in the genesis document and do not \
                                        change.",
                recovery_action: "No action is needed.",
            },
            NamesCode::VoteEquivocation => CodeEntry {
                code: self,
                title: "Witness voted twice",
                severity: Severity::Warning,
                detection: "There are two votes, or a vote and a block, of one witness for \
                            different blocks of one epoch.",
                user_message: "A witness broke the rules. The ledger goes on without harm as long \
                               as few do.",
                technical_explanation: "The two signed statements are kept as proof.",
                recovery_action: "Tell the people who run the witnesses and show them the proof.",
            },
            NamesCode::MessageInvalid => CodeEntry {
                code: self,
                title: "Message not readable",
                severity: Severity::Warning,
                detection: "A message has an unknown version or form, is too large, or is for \
                            another ledger.",
                user_message: "A computer sent something this version cannot read.",
                technical_explanation: "Messages are read strictly.",
                recovery_action: "Check that this computer has the current version.",
            },
            NamesCode::Behind => CodeEntry {
                code: self,
                title: "Not up to date",
                severity: Severity::Notice,
                detection: "So many witnesses report more final blocks that at least one of them \
                            is honest.",
                user_message: "This computer does not have the latest changes yet.",
                technical_explanation: "Answers are from the last block that was verified.",
                recovery_action: "Wait a moment, and check the connection if it goes on.",
            },
            NamesCode::Unconfirmed => CodeEntry {
                code: self,
                title: "Not confirmed to be up to date",
                severity: Severity::Notice,
                detection: "Fewer than two thirds of the witnesses have lately confirmed the last \
                            final block.",
                user_message: "This computer cannot tell whether it has the latest changes.",
                technical_explanation: "Answers are from the last block that was verified. A \
                                        single witness is not believed when it says that there is \
                                        nothing newer.",
                recovery_action: "Check the connection to the network.",
            },
            NamesCode::PendingFull => CodeEntry {
                code: self,
                title: "Witness is busy",
                severity: Severity::Notice,
                detection: "The list of operations that wait is full, or too many wait for the \
                            same name.",
                user_message: "A witness could not take the change now. It is sent again.",
                technical_explanation: "The list is bounded. There are no fees, so nothing but \
                                        this limit holds back a flood.",
                recovery_action: "Wait a moment.",
            },
        }
    }

    /// The code as a validated [`ErrorCode`], or `None` while `tur-core` does
    /// not know the family `NAMES`.
    pub fn error_code(self) -> Option<ErrorCode> {
        self.as_str().parse::<ErrorCode>().ok()
    }

    /// Whether an operation that is refused with this code may be valid later
    /// without anybody signing it again.
    ///
    /// Every other refusal of [`crate::state::State`] is for good: versions,
    /// epochs and the time of the ledger only grow. That includes
    /// [`NamesCode::TransferPending`], because the end of an offer raises the
    /// version, whatever ended it.
    pub fn may_pass(self) -> bool {
        matches!(
            self,
            NamesCode::NameUnknown
                | NamesCode::OpAhead
                | NamesCode::RecoveryLasting
                | NamesCode::GuardTooEarly
                | NamesCode::RenewalTooEarly
                | NamesCode::NameExpired
                | NamesCode::CommitmentLasting
                | NamesCode::CommitmentMissing
                | NamesCode::CommitmentTooYoung
                | NamesCode::RegistrationLimit
                | NamesCode::RecoveryTooEarly
                // The recovery may be cancelled, and an answer to a transfer
                // does not depend on the version.
                | NamesCode::TransferDuringRecovery
        )
    }
}

/// The whole registry, in code order.
pub fn registry() -> Vec<CodeEntry> {
    NamesCode::all().iter().map(|code| code.entry()).collect()
}

/// Wording that must never appear in a registry entry: it would steer a user
/// towards bypassing a check.
pub const FORBIDDEN_WORDING: &[&str] =
    &["force", "override", "ignore", "skip", "disable", "anyway"];

/// A condition with a registered code and what exactly went wrong.
///
/// The detail is for the local log and the terminal. It never holds a secret
/// and is never sent to another computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamesError {
    /// The code.
    pub code: NamesCode,
    /// What exactly went wrong.
    pub detail: String,
}

impl NamesError {
    /// An error with this code and detail.
    pub fn new(code: NamesCode, detail: impl Into<String>) -> NamesError {
        NamesError {
            code,
            detail: detail.into(),
        }
    }

    /// An error of the network core under a code of this crate. The original
    /// code stays in the detail.
    pub(crate) fn from_network(code: NamesCode, error: &NetworkError) -> NamesError {
        NamesError::new(code, error.to_string())
    }
}

impl fmt::Display for NamesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.detail)
    }
}

impl std::error::Error for NamesError {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use tur_core::ErrorCodeParseError;

    #[test]
    fn every_code_has_the_form_of_a_tur_code() {
        for &code in NamesCode::all() {
            // Until `tur-core` registers the family, the family is the one
            // thing it may object to.
            match code.as_str().parse::<ErrorCode>() {
                Ok(parsed) => assert_eq!(parsed.as_str(), code.as_str()),
                Err(ErrorCodeParseError::UnknownFamily(family)) => assert_eq!(family, "NAMES"),
                Err(error) => panic!("{code}: {error}"),
            }
            let number = code.as_str().rsplit('-').next().expect("a number");
            assert_eq!(number.len(), 3, "{code}");
            assert!(number.bytes().all(|byte| byte.is_ascii_digit()), "{code}");
        }
    }

    #[test]
    fn codes_are_unique_and_use_the_topics_of_this_component() {
        let mut texts: BTreeSet<&str> = BTreeSet::new();
        for code in NamesCode::all() {
            let text = code.as_str();
            assert!(texts.insert(text), "{text} is used twice");
            let known = [
                "NAME", "OP", "OWNER", "TRANSFER", "RECOVERY", "SUB", "LEDGER", "BLOCK", "VOTE",
                "SYNC",
            ]
            .iter()
            .any(|topic| text.starts_with(&format!("TUR-NAMES-{topic}-")));
            assert!(known, "{text}");
        }
    }

    #[test]
    fn a_code_is_read_back_from_its_text() {
        for &code in NamesCode::all() {
            assert_eq!(NamesCode::from_text(code.as_str()), Some(code));
            let json = serde_json::to_string(&code).expect("written");
            assert_eq!(
                serde_json::from_str::<NamesCode>(&json).expect("read"),
                code
            );
        }
        assert!(serde_json::from_str::<NamesCode>("\"TUR-NAMES-OP-999\"").is_err());
    }

    #[test]
    fn every_entry_is_complete() {
        let entries = registry();
        assert_eq!(entries.len(), NamesCode::all().len());
        for entry in entries {
            assert_eq!(entry.code.entry(), entry);
            for text in [
                entry.title,
                entry.detection,
                entry.user_message,
                entry.technical_explanation,
                entry.recovery_action,
            ] {
                assert!(!text.trim().is_empty(), "{}", entry.code);
                assert!(
                    !text.contains("  "),
                    "{}: double space in {text:?}",
                    entry.code
                );
            }
            assert!(entry.user_message.ends_with('.'), "{}", entry.code);
            assert!(entry.recovery_action.ends_with('.'), "{}", entry.code);
        }
    }

    #[test]
    fn registry_never_suggests_bypassing_a_check() {
        for entry in registry() {
            for text in [
                entry.title,
                entry.detection,
                entry.user_message,
                entry.technical_explanation,
                entry.recovery_action,
            ] {
                let lowered = text.to_lowercase();
                for word in FORBIDDEN_WORDING {
                    assert!(
                        !lowered.contains(word),
                        "{}: {word:?} in {text:?}",
                        entry.code
                    );
                }
            }
        }
    }
}
