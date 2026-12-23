// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The error-code registry of TUR Network (specification §29.3), and the
//! error type of this crate.
//!
//! Every code has one registry entry with a title, severity, detection
//! criteria, user message, technical explanation and recovery action.
//! [`NetworkCode::entry`] is an exhaustive `match`, so a code without an entry
//! does not compile. The meaning of a released code never changes.
//!
//! The topics: `NODE` for this computer's identity, settings and saved data;
//! `PEER` for trust and admission; `PAIR` for pairing; `WIRE` for frames and
//! signed statements; `MSG` for messages; `BLOB` for stored content; `SITE`
//! for sites; `HOST` for hosting content of others; `SEAL` for sealed sites.
//!
//! Three codes are the only ones another node is ever told:
//! [`NetworkCode::PeerRefused`], [`NetworkCode::PairRefused`] and
//! [`NetworkCode::HostRefused`]. The precise reason of a refusal stays on
//! this computer.
//!
//! No text in this registry tells a user to bypass a check; a test scans the
//! registry for such wording.

use std::fmt;

use serde::Serialize;
use tur_core::{ErrorCode, Family};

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
    /// A stable TUR Network error code.
    pub enum NetworkCode {
        /// This computer has no node key.
        KeyMissing => "TUR-NETWORK-NODE-001",
        /// A node key exists already and was not replaced.
        KeyExists => "TUR-NETWORK-NODE-002",
        /// The key file can be opened by other users.
        KeyPermissions => "TUR-NETWORK-NODE-003",
        /// The key file is not a node key this version reads.
        KeyFormat => "TUR-NETWORK-NODE-004",
        /// The seed in the key file is not usable.
        KeySeed => "TUR-NETWORK-NODE-005",
        /// A state file could not be read.
        StateUnreadable => "TUR-NETWORK-NODE-006",
        /// A state file could not be written.
        StateUnwritable => "TUR-NETWORK-NODE-007",
        /// A state file has content this version does not accept.
        StateInvalid => "TUR-NETWORK-NODE-008",
        /// Participation is switched off.
        NodeDisabled => "TUR-NETWORK-NODE-009",
        /// A setting has an unknown name or an unusable value.
        SettingInvalid => "TUR-NETWORK-NODE-010",
        /// A text is not a node identifier.
        NodeIdInvalid => "TUR-NETWORK-NODE-011",
        /// The system gave no random bytes.
        RandomUnavailable => "TUR-NETWORK-NODE-012",
        /// Another program is using the state directory.
        StateInUse => "TUR-NETWORK-NODE-013",
        /// The node is not in the trust list.
        PeerUnknown => "TUR-NETWORK-PEER-001",
        /// The node was revoked.
        PeerRevoked => "TUR-NETWORK-PEER-002",
        /// The node is trusted, but not for this.
        AbilityMissing => "TUR-NETWORK-PEER-003",
        /// A stream names a protocol this node does not speak.
        ProtocolUnknown => "TUR-NETWORK-PEER-004",
        /// Too many pairing attempts.
        RateLimited => "TUR-NETWORK-PEER-005",
        /// A name for a node is not usable.
        LabelInvalid => "TUR-NETWORK-PEER-006",
        /// The trust list is full.
        PeerLimit => "TUR-NETWORK-PEER-007",
        /// The one refusal that is told to another node.
        PeerRefused => "TUR-NETWORK-PEER-008",
        /// Another person's node sent a revocation.
        RevocationRefused => "TUR-NETWORK-PEER-009",
        /// A revocation is older than the pairing.
        RevocationOld => "TUR-NETWORK-PEER-010",
        /// A trusted node sends too many messages.
        MessagesOverBudget => "TUR-NETWORK-PEER-011",
        /// A trusted node opens too many streams.
        StreamsOverBudget => "TUR-NETWORK-PEER-012",
        /// A trusted node fetches too much.
        BlobsOverBudget => "TUR-NETWORK-PEER-013",
        /// A trusted node asks too much about sites.
        QuestionsOverBudget => "TUR-NETWORK-PEER-014",
        /// No invitation is open.
        InvitationNone => "TUR-NETWORK-PAIR-001",
        /// The invitation has expired.
        InvitationExpired => "TUR-NETWORK-PAIR-002",
        /// The invitation was used already.
        InvitationUsed => "TUR-NETWORK-PAIR-003",
        /// The invitation was given up after failed attempts.
        InvitationVoid => "TUR-NETWORK-PAIR-004",
        /// A node did not prove that it holds the ticket.
        ProofInvalid => "TUR-NETWORK-PAIR-005",
        /// A text is not a pairing ticket.
        TicketInvalid => "TUR-NETWORK-PAIR-006",
        /// The one refusal of pairing that is told to another node.
        PairRefused => "TUR-NETWORK-PAIR-007",
        /// The acceptance was not proved.
        AcceptInvalid => "TUR-NETWORK-PAIR-008",
        /// The connected node is not the one named in the ticket.
        WrongInviter => "TUR-NETWORK-PAIR-009",
        /// The person here rejected a pairing.
        PairingRejected => "TUR-NETWORK-PAIR-010",
        /// Nobody confirmed a pairing in time.
        PairingUnconfirmed => "TUR-NETWORK-PAIR-011",
        /// No pairing with this node waits to be confirmed.
        PairingUnknown => "TUR-NETWORK-PAIR-012",
        /// A frame has no content.
        FrameEmpty => "TUR-NETWORK-WIRE-001",
        /// A frame is larger than the limit.
        FrameTooLarge => "TUR-NETWORK-WIRE-002",
        /// The body of a frame is not what the protocol expects.
        FrameInvalid => "TUR-NETWORK-WIRE-003",
        /// A signed statement has an unknown form.
        EnvelopeInvalid => "TUR-NETWORK-WIRE-004",
        /// A signed statement is of another kind than expected.
        EnvelopeKind => "TUR-NETWORK-WIRE-005",
        /// The signature of a statement is wrong.
        EnvelopeSignature => "TUR-NETWORK-WIRE-006",
        /// A signed statement is larger than the limit.
        EnvelopeTooLarge => "TUR-NETWORK-WIRE-007",
        /// A statement was signed by a node that may not make it.
        RecordSigner => "TUR-NETWORK-WIRE-008",
        /// A statement is not valid at this time.
        RecordTime => "TUR-NETWORK-WIRE-009",
        /// A statement has content outside its limits.
        RecordInvalid => "TUR-NETWORK-WIRE-010",
        /// A message is longer than the limit.
        MessageTooLarge => "TUR-NETWORK-MSG-001",
        /// A message has an unusable identifier.
        MessageInvalid => "TUR-NETWORK-MSG-002",
        /// Too many messages wait for one node.
        OutboxFull => "TUR-NETWORK-MSG-003",
        /// A message names the wrong sender or receiver.
        MessageMisaddressed => "TUR-NETWORK-MSG-004",
        /// A message with this identifier is waiting already.
        MessageDuplicate => "TUR-NETWORK-MSG-005",
        /// A text is not a content identifier.
        ContentIdInvalid => "TUR-NETWORK-BLOB-001",
        /// A list of chunks or of files breaks a rule.
        ManifestInvalid => "TUR-NETWORK-BLOB-002",
        /// A file is larger than this version can publish.
        FileTooLarge => "TUR-NETWORK-BLOB-003",
        /// A chunk is not the one that belongs at its place.
        ChunkMismatch => "TUR-NETWORK-BLOB-004",
        /// A file is not complete.
        FileIncomplete => "TUR-NETWORK-BLOB-005",
        /// Stored content is not there.
        BlobMissing => "TUR-NETWORK-BLOB-006",
        /// Another node sent bytes that are not what was asked for.
        BlobWrong => "TUR-NETWORK-BLOB-007",
        /// No node that can be reached has the content.
        BlobUnavailable => "TUR-NETWORK-BLOB-008",
        /// A blob is above the limit of one frame.
        BlobTooLarge => "TUR-NETWORK-BLOB-009",
        /// A text is not a site identifier.
        SiteIdInvalid => "TUR-NETWORK-SITE-001",
        /// The key of a site is not on this computer.
        SiteKeyMissing => "TUR-NETWORK-SITE-002",
        /// The key of the site exists already and was not replaced.
        SiteKeyExists => "TUR-NETWORK-SITE-003",
        /// The key file of a site can be opened by other users.
        SiteKeyPermissions => "TUR-NETWORK-SITE-004",
        /// The key file is not a site key this version reads.
        SiteKeyFormat => "TUR-NETWORK-SITE-005",
        /// The seed in the key file of a site is not usable.
        SiteKeySeed => "TUR-NETWORK-SITE-006",
        /// The signed record of a site breaks a rule.
        SiteRecordInvalid => "TUR-NETWORK-SITE-007",
        /// A site record claims to be from the future.
        SiteRecordFuture => "TUR-NETWORK-SITE-008",
        /// A version of a site is not newer than the one that is here.
        SiteRecordOld => "TUR-NETWORK-SITE-009",
        /// A site has signed two different versions with one number.
        SiteEquivocation => "TUR-NETWORK-SITE-010",
        /// A version of a site was withdrawn by its publisher.
        SiteWithdrawn => "TUR-NETWORK-SITE-011",
        /// A version of a site does not continue the version before it.
        SiteChainBroken => "TUR-NETWORK-SITE-012",
        /// The site is not known here.
        SiteUnknown => "TUR-NETWORK-SITE-013",
        /// A name for a site is not usable.
        SiteNameInvalid => "TUR-NETWORK-SITE-014",
        /// A name is used for another site already.
        SiteNameTaken => "TUR-NETWORK-SITE-015",
        /// The path of a file cannot be published.
        SitePathInvalid => "TUR-NETWORK-SITE-016",
        /// A site has too many files or too many bytes.
        SiteTooLarge => "TUR-NETWORK-SITE-017",
        /// The site has no file with this path.
        SiteFileUnknown => "TUR-NETWORK-SITE-018",
        /// A site package is not complete or not valid.
        SitePackageInvalid => "TUR-NETWORK-SITE-019",
        /// A file or directory to publish or import could not be used.
        SiteSourceUnreadable => "TUR-NETWORK-SITE-020",
        /// A request to host content was refused, because hosting is not allowed here.
        HostingOff => "TUR-NETWORK-HOST-001",
        /// Content of another node is above the space it may use.
        QuotaExceeded => "TUR-NETWORK-HOST-002",
        /// The other node does not host the content.
        HostRefused => "TUR-NETWORK-HOST-003",
        /// A host could not show that it has the content.
        AuditFailed => "TUR-NETWORK-HOST-004",
        /// The number of copies asked for is not usable.
        GoalInvalid => "TUR-NETWORK-HOST-005",
        /// A new version of a hosted site does not fit next to the old one.
        UpdateNeedsRoom => "TUR-NETWORK-HOST-006",
        /// There is no read key for a version of a sealed site.
        SealKeyMissing => "TUR-NETWORK-SEAL-001",
        /// A read key does not fit the signed record.
        SealKeyWrong => "TUR-NETWORK-SEAL-002",
        /// A sealed blob does not open.
        SealNotOpened => "TUR-NETWORK-SEAL-003",
        /// A part of a sealed site does not have the form it must have.
        SealFormInvalid => "TUR-NETWORK-SEAL-004",
        /// A sealed chunk has a length that the padding cannot give.
        SealLengthInvalid => "TUR-NETWORK-SEAL-005",
        /// A sealed site would become open, or the reverse, or an epoch went back.
        SealHistoryInvalid => "TUR-NETWORK-SEAL-006",
        /// A node asked for a read key it is not entitled to.
        SealKeyRefused => "TUR-NETWORK-SEAL-007",
        /// A sealed site was offered for hosting, and that is not allowed here.
        SealHostingOff => "TUR-NETWORK-SEAL-008",
        /// The gateway was asked for a sealed site.
        SealGatewayClosed => "TUR-NETWORK-SEAL-009",
        /// The file with the read keys is not usable.
        SealKeyFileUnusable => "TUR-NETWORK-SEAL-010",
    }
}

/// A registry entry: everything specification §29.3 requires for a code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CodeEntry {
    /// The code.
    pub code: NetworkCode,
    /// A short title.
    pub title: &'static str,
    /// How serious the condition is.
    pub severity: Severity,
    /// The facts that cause this code to be reported.
    pub detection: &'static str,
    /// What the user is told happened.
    pub user_message: &'static str,
    /// Why, in technical terms.
    pub technical_explanation: &'static str,
    /// What the user can safely do about it.
    pub recovery_action: &'static str,
}

impl NetworkCode {
    /// The registry entry for this code.
    pub const fn entry(self) -> CodeEntry {
        match self {
            NetworkCode::KeyMissing => CodeEntry {
                code: self,
                title: "No identity yet",
                severity: Severity::Notice,
                detection: "The key file is not in the state directory.",
                user_message: "This computer has no TUR Network identity yet.",
                technical_explanation: "A node is identified by an Ed25519 key pair. Its secret \
                                        half is read from node-key.json in the state directory, \
                                        and that file does not exist.",
                recovery_action: "Create the identity with \"tur-network identity init\".",
            },
            NetworkCode::KeyExists => CodeEntry {
                code: self,
                title: "Identity already exists",
                severity: Severity::Notice,
                detection: "A new key was to be written and the key file exists.",
                user_message: "This computer already has a TUR Network identity. It was kept.",
                technical_explanation: "The key file is created with an exclusive open, so an \
                                        existing key is never replaced. Every other node knows \
                                        this one by that key; a new key would be a different node.",
                recovery_action: "No action is needed. The present identity stays in use.",
            },
            NetworkCode::KeyPermissions => CodeEntry {
                code: self,
                title: "Identity file is not private",
                severity: Severity::Error,
                detection: "The mode of the key file grants any access to its group or to other \
                            users.",
                user_message: "The identity of this computer was not used, because other users of \
                               this computer can open its file.",
                technical_explanation: "Whoever reads the secret key can act as this node \
                                        everywhere it is trusted. A key file with any group or \
                                        other permission bit is refused, and its mode is not \
                                        corrected silently, because the key may already have been \
                                        read.",
                recovery_action: "If nobody else uses this computer, allow only yourself to open \
                                  the file. If somebody may have read it, create a new identity \
                                  and pair again.",
            },
            NetworkCode::KeyFormat => CodeEntry {
                code: self,
                title: "Identity file not understood",
                severity: Severity::Error,
                detection: "The key file is not valid JSON of the expected form, or names another \
                            kind or version.",
                user_message: "The identity file of this computer could not be understood.",
                technical_explanation: "The key file must be a JSON object with schema_version 1, \
                                        kind tur-network-node-key and a seed, and nothing else.",
                recovery_action: "Restore the file from a backup. Without one, create a new \
                                  identity in an empty state directory and pair again.",
            },
            NetworkCode::KeySeed => CodeEntry {
                code: self,
                title: "Identity file is damaged",
                severity: Severity::Error,
                detection: "The seed in the key file is not exactly 64 lowercase hexadecimal \
                            digits.",
                user_message: "The identity file of this computer is damaged.",
                technical_explanation: "The seed must decode to 32 bytes. Nothing is guessed or \
                                        shortened, because another seed would be another node.",
                recovery_action: "Restore the file from a backup. Without one, create a new \
                                  identity in an empty state directory and pair again.",
            },
            NetworkCode::StateUnreadable => CodeEntry {
                code: self,
                title: "Saved data could not be read",
                severity: Severity::Error,
                detection: "Opening or reading a file of the state directory failed for a reason \
                            other than its absence.",
                user_message: "Saved TUR Network data could not be read.",
                technical_explanation: "The operating system reported an error for a file of the \
                                        state directory. The program stops instead of going on as \
                                        if the file were empty, because an empty trust list would \
                                        forget who was revoked.",
                recovery_action: "Check that the disk works and that the file belongs to you, then \
                                  try again.",
            },
            NetworkCode::StateUnwritable => CodeEntry {
                code: self,
                title: "Data could not be saved",
                severity: Severity::Error,
                detection: "Creating, writing or renaming a file of the state directory failed.",
                user_message: "TUR Network data could not be saved. What was saved before is \
                               unchanged.",
                technical_explanation: "State files are written to a temporary file in the same \
                                        directory, synchronised and renamed over the old file. One \
                                        of these steps failed.",
                recovery_action: "Check that the disk is not full and that the directory belongs \
                                  to you, then try again.",
            },
            NetworkCode::StateInvalid => CodeEntry {
                code: self,
                title: "Saved data not understood",
                severity: Severity::Error,
                detection: "A state file is not valid JSON of the expected form, has an unknown \
                            version or property, names a node twice, or breaks a limit.",
                user_message: "Saved TUR Network data could not be understood, so it was not used.",
                technical_explanation: "State files are parsed strictly. A file that is only \
                                        partly understood is refused as a whole, so that a trust \
                                        decision is never made from half of it.",
                recovery_action: "Restore the file from a backup, or update TUR if the file was \
                                  written by a newer version.",
            },
            NetworkCode::NodeDisabled => CodeEntry {
                code: self,
                title: "TUR Network is switched off",
                severity: Severity::Notice,
                detection: "A request needs TUR Network and the enabled setting is false.",
                user_message: "TUR Network is switched off on this computer.",
                technical_explanation: "Participation is off until a person switches it on. While \
                                        it is off the node contacts nobody and admits nobody.",
                recovery_action: "Switch TUR Network on if you want to use it.",
            },
            NetworkCode::SettingInvalid => CodeEntry {
                code: self,
                title: "Setting not accepted",
                severity: Severity::Error,
                detection: "A setting was given a value outside its range or of the wrong form, or \
                            the setting does not exist.",
                user_message: "The setting was not changed, because the value cannot be used.",
                technical_explanation: "Each setting has a fixed form and range. They are checked \
                                        when a setting is changed and when the settings file is \
                                        read.",
                recovery_action: "Choose a value of the form shown, then try again.",
            },
            NetworkCode::NodeIdInvalid => CodeEntry {
                code: self,
                title: "Not a node identifier",
                severity: Severity::Error,
                detection: "The text is not exactly 52 lowercase base32 characters that stand for \
                            32 bytes.",
                user_message: "This is not the identifier of a node.",
                technical_explanation: "A node identifier is an Ed25519 public key in lowercase \
                                        base32 without padding. There is one spelling for each \
                                        key.",
                recovery_action: "Copy the whole identifier again from the list of trusted nodes.",
            },
            NetworkCode::RandomUnavailable => CodeEntry {
                code: self,
                title: "No random numbers available",
                severity: Severity::Error,
                detection: "The random generator of the operating system reported an error.",
                user_message: "Nothing was created, because this computer could not produce a safe \
                               random number.",
                technical_explanation: "Keys and invitation secrets are made only from the random \
                                        generator of the operating system. There is no substitute \
                                        for it.",
                recovery_action: "Restart the computer, then try again.",
            },
            NetworkCode::StateInUse => CodeEntry {
                code: self,
                title: "Saved data is in use",
                severity: Severity::Notice,
                detection: "The file daemon.lock in the state directory is locked by another \
                            process.",
                user_message: "Nothing was changed, because another TUR Network program is using \
                               the saved data.",
                technical_explanation: "The daemon keeps everything in memory and writes whole \
                                        files. A second program that wrote the same files would \
                                        undo what the daemon saves, or be undone by it. So only \
                                        the program that holds the lock writes.",
                recovery_action: "If the daemon is running, ask it for the change with the \
                                  commands of tur-networkd. If another command is running, wait \
                                  until it has finished.",
            },
            NetworkCode::PeerUnknown => CodeEntry {
                code: self,
                title: "Node not known",
                severity: Severity::Notice,
                detection: "A node that is not in the trust list was named in a request or tried \
                            to connect.",
                user_message: "This node is not one of your trusted nodes.",
                technical_explanation: "Only nodes in the trust list are admitted. A node enters \
                                        the list by pairing.",
                recovery_action: "To connect to this node, invite it or join it with an \
                                  invitation.",
            },
            NetworkCode::PeerRevoked => CodeEntry {
                code: self,
                title: "Node was revoked",
                severity: Severity::Warning,
                detection: "The trust list marks the node as revoked.",
                user_message: "You removed your trust in this node, so it is not allowed in.",
                technical_explanation: "A revoked node stays in the trust list, marked. It is \
                                        admitted to no protocol, pairing included, and an \
                                        invitation it answers does not bring it back.",
                recovery_action: "No action is needed. To trust it again, ask its owner for an \
                                  invitation and join with that.",
            },
            NetworkCode::AbilityMissing => CodeEntry {
                code: self,
                title: "Not allowed for this node",
                severity: Severity::Notice,
                detection: "The trust entry of the node does not hold the ability the protocol \
                            needs.",
                user_message: "This node is not allowed to do that.",
                technical_explanation: "Each trust entry lists abilities. Every protocol needs \
                                        connect, and messages need message as well.",
                recovery_action: "To allow it, pair again with an invitation that includes it.",
            },
            NetworkCode::ProtocolUnknown => CodeEntry {
                code: self,
                title: "Unknown protocol",
                severity: Severity::Notice,
                detection: "A trusted node opened a stream with a protocol name that this version \
                            does not have.",
                user_message: "The other node asked for something this version of TUR does not \
                               know.",
                technical_explanation: "Protocol names carry a version. An unknown name is \
                                        refused.",
                recovery_action: "Update TUR on both computers.",
            },
            NetworkCode::RateLimited => CodeEntry {
                code: self,
                title: "Too many pairing attempts",
                severity: Severity::Warning,
                detection: "An unknown node, or all unknown nodes together, tried to pair more \
                            often than the limit allows.",
                user_message: "An unknown node tried to pair too often and was turned away for a \
                               while.",
                technical_explanation: "Pairing attempts of unknown nodes draw from one token \
                                        bucket for each node and one for all of them. An empty \
                                        bucket refuses the attempt before anything else is looked \
                                        at.",
                recovery_action: "Wait a minute before pairing again. If you were not pairing, no \
                                  action is needed.",
            },
            NetworkCode::LabelInvalid => CodeEntry {
                code: self,
                title: "Name not usable",
                severity: Severity::Error,
                detection: "The label has more than 64 characters or contains a control character.",
                user_message: "This name cannot be used for a node.",
                technical_explanation: "Labels are shown in lists and in the terminal, so control \
                                        characters and long texts are refused.",
                recovery_action: "Choose a name of at most 64 ordinary characters.",
            },
            NetworkCode::PeerLimit => CodeEntry {
                code: self,
                title: "Too many trusted nodes",
                severity: Severity::Notice,
                detection: "The number of trusted nodes that are not revoked has reached the \
                            max_peers setting.",
                user_message: "You already have as many trusted nodes as your settings allow.",
                technical_explanation: "The node keeps one connection to each trusted node, so \
                                        their number is limited.",
                recovery_action: "Revoke a node you no longer use, or raise the limit in the \
                                  settings.",
            },
            NetworkCode::PeerRefused => CodeEntry {
                code: self,
                title: "Request refused",
                severity: Severity::Notice,
                detection: "This node refused a stream, or another node refused one of this node. \
                            The precise reason is recorded only where the refusal was made.",
                user_message: "The other node did not accept the request.",
                technical_explanation: "Every refusal of a stream sends this one code, so that the \
                                        other side cannot learn whether it is unknown, revoked or \
                                        short of an ability.",
                recovery_action: "Ask the owner of the other node whether it still trusts yours.",
            },
            NetworkCode::RevocationRefused => CodeEntry {
                code: self,
                title: "Revocation from another person",
                severity: Severity::Warning,
                detection: "A revocation came from a node that is not in the trust list as one of \
                            the same person.",
                user_message: "A computer that is not yours tried to revoke one of the computers \
                               you trust. Nothing was changed.",
                technical_explanation: "Only a node with the role own-node may revoke for this \
                                        one, and only with its own signature. The other node may \
                                        simply have been paired with the wrong role on one of the \
                                        two computers.",
                recovery_action: "If the computer is yours, pair it again as your own. If it is \
                                  not, ask its owner why it does this.",
            },
            NetworkCode::RevocationOld => CodeEntry {
                code: self,
                title: "Old revocation",
                severity: Severity::Notice,
                detection: "A revocation from another node of the same person was dealt with \
                            before, or was made before the revoked node was paired here.",
                user_message: "One of your computers sent an old revocation for a computer that \
                               you have paired again since. It is still trusted here.",
                technical_explanation: "A revocation ends the pairing it was made for and not a \
                                        later one. The times compared are the time in the \
                                        revocation, the last one dealt with from the same issuer, \
                                        and the time of the pairing.",
                recovery_action: "If the computer is not to be trusted, revoke it here.",
            },
            NetworkCode::MessagesOverBudget => CodeEntry {
                code: self,
                title: "Too many messages from a node",
                severity: Severity::Warning,
                detection: "A trusted node sent more messages in a minute than \
                            peer_messages_per_minute allows. Reported once a minute.",
                user_message: "A computer you trust sends too many messages. Those above the limit \
                               are not delivered for now.",
                technical_explanation: "A message above the limit is neither delivered nor \
                                        acknowledged, so an honest node sends it again later and \
                                        nothing is lost. Computers of your own have ten times the \
                                        limit.",
                recovery_action: "If the computer is meant to send this much, raise \
                                  peer_messages_per_minute. If not, ask its owner, or revoke it.",
            },
            NetworkCode::StreamsOverBudget => CodeEntry {
                code: self,
                title: "Too many streams from a node",
                severity: Severity::Warning,
                detection: "A trusted node opened a stream of a protocol while \
                            peer_streams_per_protocol of them were open. Reported once a minute.",
                user_message: "A computer you trust opens too many connections at once. The new \
                               ones were refused.",
                technical_explanation: "A node of TUR Network needs one stream for each protocol, \
                                        and for a short time two. Computers of your own have ten \
                                        times the limit.",
                recovery_action: "If this goes on, ask the owner of the computer to update or \
                                  check it, or revoke it.",
            },
            NetworkCode::BlobsOverBudget => CodeEntry {
                code: self,
                title: "A node fetches too much",
                severity: Severity::Notice,
                detection: "A trusted node asked for more bytes in an hour than \
                            peer_blob_bytes_per_hour allows. Reported once an hour.",
                user_message: "A computer you trust has fetched as much from here as it may in one \
                               hour. It gets more later.",
                technical_explanation: "The node is told that the blob is missing, as for any \
                                        other refusal. An honest node asks other nodes, and this \
                                        one again later. Computers of your own have ten times the \
                                        limit.",
                recovery_action: "If the computer is meant to fetch this much, raise \
                                  peer_blob_bytes_per_hour.",
            },
            NetworkCode::QuestionsOverBudget => CodeEntry {
                code: self,
                title: "Too many questions from a node",
                severity: Severity::Warning,
                detection: "A trusted node sent more requests about sites and hosting in a minute \
                            than peer_site_questions_per_minute allows. Reported once a minute.",
                user_message: "A computer you trust asks too many questions about sites. It was \
                               cut short for a moment.",
                technical_explanation: "The stream is closed, and an honest node opens it again \
                                        after a while. Requests of hosting count as well. \
                                        Computers of your own have ten times the limit.",
                recovery_action: "If the computer follows very many sites, raise \
                                  peer_site_questions_per_minute. If not, ask its owner, or revoke \
                                  it.",
            },
            NetworkCode::InvitationNone => CodeEntry {
                code: self,
                title: "No open invitation",
                severity: Severity::Notice,
                detection: "A node tried to pair and no invitation is open.",
                user_message: "A node tried to pair, but you have no open invitation.",
                technical_explanation: "An unknown node may use the pairing protocol only while an \
                                        invitation is open.",
                recovery_action: "If you want to pair, create an invitation.",
            },
            NetworkCode::InvitationExpired => CodeEntry {
                code: self,
                title: "Invitation expired",
                severity: Severity::Notice,
                detection: "The expiry time of the invitation or ticket has passed.",
                user_message: "The invitation has expired.",
                technical_explanation: "Invitations are valid for a short time only, which limits \
                                        what a lost ticket can do.",
                recovery_action: "Create a new invitation and use it straight away.",
            },
            NetworkCode::InvitationUsed => CodeEntry {
                code: self,
                title: "Invitation already used",
                severity: Severity::Notice,
                detection: "A node presented itself after the invitation had been spent.",
                user_message: "The invitation has already been used.",
                technical_explanation: "An invitation is good for one node. The first valid proof \
                                        spends it, whether or not the pairing is confirmed \
                                        after that.",
                recovery_action: "Create a new invitation for each node.",
            },
            NetworkCode::InvitationVoid => CodeEntry {
                code: self,
                title: "Invitation cancelled",
                severity: Severity::Warning,
                detection: "Three pairing attempts with a wrong proof were made while the \
                            invitation was open.",
                user_message: "The invitation was cancelled after three wrong attempts.",
                technical_explanation: "A wrong proof cannot be matched to one invitation, so it \
                                        counts against every open one. The third makes the \
                                        invitation void.",
                recovery_action: "Create a new invitation and give the ticket only to the person \
                                  it is for.",
            },
            NetworkCode::ProofInvalid => CodeEntry {
                code: self,
                title: "Wrong pairing proof",
                severity: Severity::Warning,
                detection: "The proof in a pairing request is not the one for any open invitation \
                            and the node that sent it.",
                user_message: "A node tried to pair without a valid invitation.",
                technical_explanation: "The proof is an HMAC-SHA256 with the invitation secret \
                                        over both node identifiers. It fails for another secret \
                                        and also for another node than the one connected.",
                recovery_action: "If you did not expect this, cancel the pairing and create a new \
                                  invitation later.",
            },
            NetworkCode::TicketInvalid => CodeEntry {
                code: self,
                title: "Ticket not understood",
                severity: Severity::Error,
                detection: "The text is not tur-pair: followed by the strict base32 form of a \
                            version 1 ticket.",
                user_message: "This ticket is not complete or was changed.",
                technical_explanation: "Tickets are parsed strictly: the prefix, the alphabet, the \
                                        version, every property and every address must be right.",
                recovery_action: "Copy the whole ticket again. If that does not help, ask for a \
                                  new one.",
            },
            NetworkCode::PairRefused => CodeEntry {
                code: self,
                title: "Pairing refused",
                severity: Severity::Notice,
                detection: "The inviting node refused the pairing request. The precise reason is \
                            recorded only there.",
                user_message: "The other node did not accept the pairing.",
                technical_explanation: "Every refused pairing sends this one code, so that a \
                                        stranger cannot learn whether an invitation exists or why \
                                        the attempt failed. It is also sent when the person there \
                                        rejects the pairing or does not confirm it in time.",
                recovery_action: "Ask for a new ticket and try again.",
            },
            NetworkCode::AcceptInvalid => CodeEntry {
                code: self,
                title: "Acceptance could not be verified",
                severity: Severity::Warning,
                detection: "The other node accepted the pairing without a proof that it knows the \
                            invitation secret.",
                user_message: "The other node could not prove that it sent the invitation, so it \
                               was not trusted.",
                technical_explanation: "The acceptance carries an HMAC-SHA256 with the invitation \
                                        secret. A node that only took over the connection cannot \
                                        make it.",
                recovery_action: "Do not use this ticket again. Ask the person for a new one.",
            },
            NetworkCode::WrongInviter => CodeEntry {
                code: self,
                title: "Not the inviting node",
                severity: Severity::Warning,
                detection: "The authenticated identity of the connection differs from the inviter \
                            in the ticket.",
                user_message: "The node that answered is not the one that sent the invitation.",
                technical_explanation: "The ticket names the inviter by its public key, and the \
                                        transport proves the key of the other side. They must be \
                                        equal.",
                recovery_action: "Ask the person for a new ticket and try again.",
            },
            NetworkCode::PairingRejected => CodeEntry {
                code: self,
                title: "Pairing rejected",
                severity: Severity::Notice,
                detection: "The person at the inviting node rejected the pairing that waited to be \
                            confirmed.",
                user_message: "You rejected the pairing. The other computer is not trusted.",
                technical_explanation: "The invitation was spent when the other node proved that \
                                        it had the ticket, so the ticket cannot be used again by \
                                        anybody. The other node is told only that the pairing was \
                                        refused.",
                recovery_action: "If somebody else was meant to pair, create a new invitation and \
                                  give them the new ticket. If you did not expect the node you \
                                  rejected, somebody else has seen the ticket.",
            },
            NetworkCode::PairingUnconfirmed => CodeEntry {
                code: self,
                title: "Pairing not confirmed in time",
                severity: Severity::Notice,
                detection: "A pairing waited to be confirmed until the invitation expired, or for \
                            ten minutes.",
                user_message: "The pairing was not confirmed in time. Neither computer trusts the \
                               other.",
                technical_explanation: "The inviting node trusts nobody until its person has \
                                        compared the six digits and confirmed. The invitation was \
                                        spent when the pairing began to wait.",
                recovery_action: "Create a new invitation, and confirm the pairing when both \
                                  computers show the same six digits.",
            },
            NetworkCode::PairingUnknown => CodeEntry {
                code: self,
                title: "No pairing to confirm",
                severity: Severity::Notice,
                detection: "A pairing was to be confirmed or rejected, and none with this node \
                            waits.",
                user_message: "No pairing with this computer is waiting for you.",
                technical_explanation: "A pairing waits in memory only. It ends when it is \
                                        confirmed, rejected or out of time, and when this node \
                                        stops or is switched off.",
                recovery_action: "If the other computer is not in the list of trusted nodes, \
                                  create a new invitation.",
            },
            NetworkCode::FrameEmpty => CodeEntry {
                code: self,
                title: "Empty frame",
                severity: Severity::Warning,
                detection: "The length of a frame is zero.",
                user_message: "The other node sent something that could not be understood.",
                technical_explanation: "Each frame is a four-byte length and a JSON body, and the \
                                        body is never empty.",
                recovery_action: "If it happens again, update TUR on both computers.",
            },
            NetworkCode::FrameTooLarge => CodeEntry {
                code: self,
                title: "Frame too large",
                severity: Severity::Warning,
                detection: "The length of a frame is above 1 MiB, or more was received than the \
                            decoder may hold.",
                user_message: "The other node sent more data at once than is allowed.",
                technical_explanation: "The length is checked before anything of the body is \
                                        stored, so another node cannot make this one use memory \
                                        without limit.",
                recovery_action: "If it happens again, update TUR on both computers.",
            },
            NetworkCode::FrameInvalid => CodeEntry {
                code: self,
                title: "Frame not understood",
                severity: Severity::Warning,
                detection: "The body of a frame is not valid JSON of the expected form or version, \
                            or came at a point where the protocol has none.",
                user_message: "The other node sent something that could not be understood.",
                technical_explanation: "Bodies are parsed strictly and unknown properties are \
                                        refused. The stream is closed.",
                recovery_action: "If it happens again, update TUR on both computers.",
            },
            NetworkCode::EnvelopeInvalid => CodeEntry {
                code: self,
                title: "Signed statement not understood",
                severity: Severity::Warning,
                detection: "An envelope is not of version 1, its signature is not 128 hexadecimal \
                            digits, or its payload does not have the form of its kind.",
                user_message: "A signed statement of another node could not be understood.",
                technical_explanation: "Envelopes and their payloads are parsed strictly. The \
                                        payload is parsed only after its signature was verified.",
                recovery_action: "If it happens again, update TUR on both computers.",
            },
            NetworkCode::EnvelopeKind => CodeEntry {
                code: self,
                title: "Unexpected signed statement",
                severity: Severity::Warning,
                detection: "The kind of an envelope is not the one the receiver asked for.",
                user_message: "Another node sent a signed statement in the wrong place.",
                technical_explanation: "The kind is part of what is signed, so a statement made \
                                        for one purpose cannot be used for another.",
                recovery_action: "If it happens again, update TUR on both computers.",
            },
            NetworkCode::EnvelopeSignature => CodeEntry {
                code: self,
                title: "Signature does not match",
                severity: Severity::Warning,
                detection: "The Ed25519 signature does not verify for the kind, the payload and \
                            the signer of the envelope.",
                user_message: "A statement was changed on its way or was not made by the node it \
                               names. It was not used.",
                technical_explanation: "The signature covers a fixed prefix, the kind and the \
                                        exact payload text.",
                recovery_action: "No action is needed. If it happens again, check the node the \
                                  statement came from.",
            },
            NetworkCode::EnvelopeTooLarge => CodeEntry {
                code: self,
                title: "Signed statement too large",
                severity: Severity::Warning,
                detection: "The payload of an envelope is larger than 64 KiB.",
                user_message: "A signed statement is larger than allowed.",
                technical_explanation: "The size is checked before the signature, so that a large \
                                        statement costs no work.",
                recovery_action: "If it happens again, update TUR on both computers.",
            },
            NetworkCode::RecordSigner => CodeEntry {
                code: self,
                title: "Statement by the wrong node",
                severity: Severity::Warning,
                detection: "An address record is not signed by its own node, a grant or revocation \
                            is not signed by its issuer, or a node passed on a record that it may \
                            not pass on.",
                user_message: "A node made a statement that is not its own to make. It was not \
                               used.",
                technical_explanation: "A valid signature shows who made a statement. It must also \
                                        be the node the statement belongs to.",
                recovery_action: "No action is needed. If it happens again, check the node the \
                                  statement came from.",
            },
            NetworkCode::RecordTime => CodeEntry {
                code: self,
                title: "Statement not valid now",
                severity: Severity::Notice,
                detection: "A statement has expired, is not valid yet, was issued in the future or \
                            claims to be valid for too long.",
                user_message: "A statement of another node is not valid at this time.",
                technical_explanation: "Address records live at most seven days and may be issued \
                                        at most ten minutes in the future. Grants are valid only \
                                        in their own window.",
                recovery_action: "Check that the date and time are right on both computers.",
            },
            NetworkCode::RecordInvalid => CodeEntry {
                code: self,
                title: "Statement not acceptable",
                severity: Severity::Warning,
                detection: "An address record has more than 16 addresses or one that is not \
                            usable, or the nonce of a grant is not 32 hexadecimal digits.",
                user_message: "A statement of another node has content that cannot be used.",
                technical_explanation: "Each kind of statement has limits that are checked after \
                                        its signature.",
                recovery_action: "If it happens again, update TUR on both computers.",
            },
            NetworkCode::MessageTooLarge => CodeEntry {
                code: self,
                title: "Message too long",
                severity: Severity::Error,
                detection: "The text of a message is larger than 16 KiB.",
                user_message: "The message is too long and was not sent.",
                technical_explanation: "The limit is on the UTF-8 text. It keeps the queue of each \
                                        node small.",
                recovery_action: "Send the text in several messages.",
            },
            NetworkCode::MessageInvalid => CodeEntry {
                code: self,
                title: "Message not usable",
                severity: Severity::Warning,
                detection: "The identifier of a message is not 32 lowercase hexadecimal digits.",
                user_message: "The message could not be used.",
                technical_explanation: "The identifier is how a repeated message is recognised, so \
                                        its form is fixed.",
                recovery_action: "If it happens again, update TUR on both computers.",
            },
            NetworkCode::OutboxFull => CodeEntry {
                code: self,
                title: "Too many messages waiting",
                severity: Severity::Error,
                detection: "The number of messages waiting for one node has reached its limit.",
                user_message: "The message was not sent, because too many messages are already \
                               waiting for this node.",
                technical_explanation: "Messages wait until the other node confirms them. A \
                                        message that does not fit is refused, and none is dropped \
                                        silently.",
                recovery_action: "Wait until the other node is connected again, then send the \
                                  message.",
            },
            NetworkCode::MessageMisaddressed => CodeEntry {
                code: self,
                title: "Message for or from another node",
                severity: Severity::Warning,
                detection: "The sender in a message is not the connected node, or the receiver is \
                            not this node.",
                user_message: "A node sent a message in the name of another, or one meant for \
                               another. It was not delivered.",
                technical_explanation: "Messages are not passed on. The sender must be the node \
                                        whose key authenticated the connection.",
                recovery_action: "No action is needed. If it happens again, check the node the \
                                  message came from.",
            },
            NetworkCode::MessageDuplicate => CodeEntry {
                code: self,
                title: "Message already waiting",
                severity: Severity::Notice,
                detection: "A message was to be sent with the identifier of one that is still \
                            waiting for the same node.",
                user_message: "This message is already waiting to be sent.",
                technical_explanation: "The receiver delivers each identifier once, so a second \
                                        message with the same one would be lost.",
                recovery_action: "No action is needed.",
            },
            NetworkCode::ContentIdInvalid => CodeEntry {
                code: self,
                title: "Not a content identifier",
                severity: Severity::Error,
                detection: "The text is not the letter b and 53 lowercase base32 characters, or it \
                            names a hash algorithm this version does not know.",
                user_message: "This is not the identifier of stored content.",
                technical_explanation: "A content identifier is one algorithm byte, which must be \
                                        1 for SHA-256, and the 32 bytes of the hash. There is one \
                                        spelling for each.",
                recovery_action: "Copy the whole identifier again.",
            },
            NetworkCode::ManifestInvalid => CodeEntry {
                code: self,
                title: "Content list not valid",
                severity: Severity::Error,
                detection: "A file manifest or tree manifest is not of the expected form, has \
                            another version or chunk size, does not add up, is not sorted, or is \
                            above a limit.",
                user_message: "The content is described in a way this version does not accept, so \
                               it was not used.",
                technical_explanation: "A manifest is parsed strictly and checked as a whole \
                                        before anything in it is asked for.",
                recovery_action: "Ask whoever published the content to publish it again with a \
                                  current version.",
            },
            NetworkCode::FileTooLarge => CodeEntry {
                code: self,
                title: "File too large",
                severity: Severity::Error,
                detection: "A file to be published has more than 4096 chunks of 256 KiB, which is \
                            1 GiB.",
                user_message: "A file is too large to be published. Files can have up to 1 GiB.",
                technical_explanation: "The list of the chunks of a file has to fit into one \
                                        frame, which limits how many there can be.",
                recovery_action: "Leave the file out, or split it into smaller ones.",
            },
            NetworkCode::ChunkMismatch => CodeEntry {
                code: self,
                title: "Wrong part of a file",
                severity: Severity::Warning,
                detection: "The hash or the length of a chunk differs from what the file manifest \
                            says for its position.",
                user_message: "A part of a file was not the right one, so it was not used.",
                technical_explanation: "Every chunk is hashed before it is used. One that does not \
                                        match is dropped.",
                recovery_action: "No action is needed. The right part is asked for elsewhere.",
            },
            NetworkCode::FileIncomplete => CodeEntry {
                code: self,
                title: "File not complete",
                severity: Severity::Error,
                detection: "A file was asked for and at least one of its chunks has not arrived.",
                user_message: "The file is not complete, so it was not given out.",
                technical_explanation: "A file is handed over only when every chunk is there and \
                                        verified.",
                recovery_action: "Fetch the site again while a computer that has it can be \
                                  reached.",
            },
            NetworkCode::BlobMissing => CodeEntry {
                code: self,
                title: "Content is missing",
                severity: Severity::Error,
                detection: "A blob that pinned content needs is not in the store, or failed its \
                            check and counts as absent.",
                user_message: "Part of the stored content is missing on this computer.",
                technical_explanation: "Pinned content is reachable from its tree manifest through \
                                        file manifests to chunks. One of them is absent.",
                recovery_action: "Fetch the site again, or publish it again if it is your own.",
            },
            NetworkCode::BlobWrong => CodeEntry {
                code: self,
                title: "Wrong content received",
                severity: Severity::Warning,
                detection: "The hash of a received blob is not the identifier it was asked for by.",
                user_message: "A computer sent wrong content. It was dropped and is asked for \
                               elsewhere.",
                technical_explanation: "Every blob is hashed before it is stored, so no source has \
                                        to be trusted. Wrong blobs are counted against the node \
                                        that sent them.",
                recovery_action: "No action is needed. If the same computer does this often, its \
                                  disk may be failing.",
            },
            NetworkCode::BlobUnavailable => CodeEntry {
                code: self,
                title: "Content not available",
                severity: Severity::Warning,
                detection: "A download made no progress for an hour, or nobody who was asked knows \
                            the site.",
                user_message: "The content could not be fetched, because no computer that has it \
                               answered.",
                technical_explanation: "Content is available only while at least one node that \
                                        holds it is connected and lets this one fetch it.",
                recovery_action: "Try again later, or ask the publisher to keep copies on more \
                                  computers.",
            },
            NetworkCode::BlobTooLarge => CodeEntry {
                code: self,
                title: "Content part too large",
                severity: Severity::Error,
                detection: "A blob of more than 1 MiB was to be stored.",
                user_message: "The content could not be stored, because one part of it is too \
                               large.",
                technical_explanation: "Every blob travels in one frame, whose limit is 1 MiB.",
                recovery_action: "Publish fewer files in one site.",
            },
            NetworkCode::SiteIdInvalid => CodeEntry {
                code: self,
                title: "Not a site identifier",
                severity: Severity::Error,
                detection: "The text is not the letter s and 52 lowercase base32 characters that \
                            stand for 32 bytes.",
                user_message: "This is not the identifier of a site, and no site here has this \
                               name.",
                technical_explanation: "A site identifier is the Ed25519 public key of the site. \
                                        There is one spelling for each key.",
                recovery_action: "Copy the whole identifier again, or use a name from the list of \
                                  sites.",
            },
            NetworkCode::SiteKeyMissing => CodeEntry {
                code: self,
                title: "No key for this site",
                severity: Severity::Notice,
                detection: "There is no key file for the site in the state directory.",
                user_message: "This computer cannot publish this site, because it does not have \
                               the key of the site.",
                technical_explanation: "Only the holder of the secret key of a site can sign a new \
                                        version of it.",
                recovery_action: "Publish on the computer where the site was created, or bring its \
                                  key here with \"tur-network site key import\".",
            },
            NetworkCode::SiteKeyExists => CodeEntry {
                code: self,
                title: "Site key already exists",
                severity: Severity::Notice,
                detection: "A key was to be written and its file exists.",
                user_message: "The key file is there already. It was kept.",
                technical_explanation: "The key file is created with an exclusive open, so an \
                                        existing key is never replaced.",
                recovery_action: "No action is needed. To write the key elsewhere, choose another \
                                  file.",
            },
            NetworkCode::SiteKeyPermissions => CodeEntry {
                code: self,
                title: "Site key is not private",
                severity: Severity::Error,
                detection: "The mode of the key file grants any access to its group or to other \
                            users.",
                user_message: "The key of the site was not used, because other users of this \
                               computer can open its file.",
                technical_explanation: "Whoever reads the secret key of a site can publish in its \
                                        name for ever. The mode is not corrected silently, because \
                                        the key may already have been read.",
                recovery_action: "If nobody else uses this computer, allow only yourself to open \
                                  the file. If somebody may have read it, create a new site.",
            },
            NetworkCode::SiteKeyFormat => CodeEntry {
                code: self,
                title: "Site key not understood",
                severity: Severity::Error,
                detection: "The key file is not of the expected form, names another kind or \
                            version, or holds the key of another site than its name says.",
                user_message: "The key file of the site could not be understood.",
                technical_explanation: "The key file must be a JSON object with schema_version 1, \
                                        kind tur-network-site-key and a seed, and nothing else.",
                recovery_action: "Restore the file from a backup.",
            },
            NetworkCode::SiteKeySeed => CodeEntry {
                code: self,
                title: "Site key is damaged",
                severity: Severity::Error,
                detection: "The seed in the key file is not exactly 64 lowercase hexadecimal \
                            digits.",
                user_message: "The key file of the site is damaged.",
                technical_explanation: "The seed must decode to 32 bytes. Nothing is guessed or \
                                        shortened, because another seed would be another site.",
                recovery_action: "Restore the file from a backup.",
            },
            NetworkCode::SiteRecordInvalid => CodeEntry {
                code: self,
                title: "Site record not valid",
                severity: Severity::Error,
                detection: "A site record or withdrawal was signed by another key than that of its \
                            site, has the number zero, a title that is not usable, or a wrong link \
                            to the version before.",
                user_message: "A version of a site was refused, because its signed record is not \
                               valid.",
                technical_explanation: "A record counts only if the site itself signed it and \
                                        every field is within its limits.",
                recovery_action: "No action is needed. The version that was here before stays in \
                                  use.",
            },
            NetworkCode::SiteRecordFuture => CodeEntry {
                code: self,
                title: "Site record has a wrong time",
                severity: Severity::Warning,
                detection: "A record or withdrawal is dated more than ten minutes after the clock \
                            of this computer.",
                user_message: "A version of a site was refused, because it is dated in the future.",
                technical_explanation: "Clocks differ a little, so ten minutes are allowed.",
                recovery_action: "Check the date and time of this computer. If they are right, the \
                                  clock of the publisher is wrong.",
            },
            NetworkCode::SiteRecordOld => CodeEntry {
                code: self,
                title: "Not a newer version",
                severity: Severity::Notice,
                detection: "The number of a record is not above that of the record held for the \
                            site.",
                user_message: "This version of the site is not newer than the one on this \
                               computer, so nothing was changed.",
                technical_explanation: "A record replaces another only if its number is higher, so \
                                        nobody can bring back an old version.",
                recovery_action: "No action is needed.",
            },
            NetworkCode::SiteEquivocation => CodeEntry {
                code: self,
                title: "Two versions with one number",
                severity: Severity::Warning,
                detection: "A valid record has the same number as one that is held and is a \
                            different statement.",
                user_message: "The publisher of a site signed two different versions as the same \
                               one. The first is kept.",
                technical_explanation: "Honest publishing gives each version a new number. Two \
                                        statements with one number mean that the key is used in \
                                        two places, or that the publisher shows different people \
                                        different content.",
                recovery_action: "Ask the publisher which version is right. Nothing is changed \
                                  until a version with a higher number continues the one that is \
                                  here.",
            },
            NetworkCode::SiteWithdrawn => CodeEntry {
                code: self,
                title: "Site was withdrawn",
                severity: Severity::Notice,
                detection: "The number of a record is within a withdrawal the site has signed.",
                user_message: "The publisher has withdrawn this version of the site.",
                technical_explanation: "A withdrawal is remembered, so a withdrawn record is not \
                                        accepted when somebody sends it again. A withdrawn version \
                                        is not given to other nodes, and copies kept for others \
                                        are deleted. A copy that you fetched or imported yourself \
                                        stays.",
                recovery_action: "No action is needed. A later version is accepted if the \
                                  publisher makes one. To delete a copy of your own, use site \
                                  unpin.",
            },
            NetworkCode::SiteChainBroken => CodeEntry {
                code: self,
                title: "Site history does not fit",
                severity: Severity::Warning,
                detection: "A record names another previous record than the one that is held with \
                            the number before it.",
                user_message: "A version of a site was refused, because it does not continue the \
                               history that is here.",
                technical_explanation: "Each record names the one before it, which makes the \
                                        history a chain that anyone can check.",
                recovery_action: "Ask the publisher whether the site is published from two places.",
            },
            NetworkCode::SiteUnknown => CodeEntry {
                code: self,
                title: "Site not known",
                severity: Severity::Notice,
                detection: "A request names a site of which this computer holds no version.",
                user_message: "This computer has no version of this site.",
                technical_explanation: "Only sites that were created, published, fetched or \
                                        imported here are known.",
                recovery_action: "Fetch or import the site first.",
            },
            NetworkCode::SiteNameInvalid => CodeEntry {
                code: self,
                title: "Name not accepted",
                severity: Severity::Error,
                detection: "The name is empty, longer than 63 characters, or has a character other \
                            than a-z, 0-9 and the hyphen.",
                user_message: "This name cannot be used for a site.",
                technical_explanation: "Names of sites are kept on this computer only and are used \
                                        on the command line.",
                recovery_action: "Choose a name of lowercase letters, digits and hyphens.",
            },
            NetworkCode::SiteNameTaken => CodeEntry {
                code: self,
                title: "Name already in use",
                severity: Severity::Notice,
                detection: "The name stands for a different site in the list of this computer.",
                user_message: "This name is used for another site already. It was not changed.",
                technical_explanation: "A name stands for one site. It is never moved silently, \
                                        because a person relies on it.",
                recovery_action: "Choose another name.",
            },
            NetworkCode::SitePathInvalid => CodeEntry {
                code: self,
                title: "File name not accepted",
                severity: Severity::Error,
                detection: "A path is absolute, has an empty, dot or dot-dot part, a backslash, a \
                            control character or a part above 255 bytes, is above 1024 bytes, is \
                            not UTF-8, or is a symbolic link or other special file.",
                user_message: "A file cannot be published under its name. Nothing was published.",
                technical_explanation: "Paths are kept to a form that means the same on every \
                                        computer. Symbolic links are refused, because they can \
                                        lead out of the directory.",
                recovery_action: "Rename or remove the file named below, then publish again.",
            },
            NetworkCode::SiteTooLarge => CodeEntry {
                code: self,
                title: "Site too large",
                severity: Severity::Error,
                detection: "A site has more than 4096 files, or a list of files above 1 MiB, or \
                            more than 16 GiB of content.",
                user_message: "The site is too large for this version.",
                technical_explanation: "The list of the files of a site has to fit into one frame.",
                recovery_action: "Publish fewer files, or divide them among several sites.",
            },
            NetworkCode::SiteFileUnknown => CodeEntry {
                code: self,
                title: "No such file in the site",
                severity: Severity::Notice,
                detection: "The path is not in the tree manifest of the version that is here.",
                user_message: "The site has no file with this path.",
                technical_explanation: "Paths are compared exactly, and there is no default file \
                                        for a directory.",
                recovery_action: "Look at the list of files of the site and choose one of them.",
            },
            NetworkCode::SitePackageInvalid => CodeEntry {
                code: self,
                title: "Site package not usable",
                severity: Severity::Error,
                detection: "The package has no usable site.json, or a signature, the history or a \
                            blob in it does not verify.",
                user_message: "The site package could not be used. Nothing was taken from it.",
                technical_explanation: "Every signature, the history and every blob are verified \
                                        before anything is accepted.",
                recovery_action: "Copy the package again from its source, or ask for a new one.",
            },
            NetworkCode::SiteSourceUnreadable => CodeEntry {
                code: self,
                title: "Files could not be read",
                severity: Severity::Error,
                detection: "The operating system reported an error for the directory to publish, \
                            or the directory for a package is not empty.",
                user_message: "The files could not be read, or the directory cannot be used for \
                               this.",
                technical_explanation: "Publishing reads every file below the directory. A package \
                                        is written to a new or empty directory only, so that \
                                        nothing is mixed or replaced.",
                recovery_action: "Check the path and that the files belong to you, then try again.",
            },
            NetworkCode::HostingOff => CodeEntry {
                code: self,
                title: "Hosting not allowed",
                severity: Severity::Notice,
                detection: "Another node offered content and hosting is switched off, or the node \
                            lacks the ability blob-store.",
                user_message: "A computer asked to store content here and was refused.",
                technical_explanation: "This computer stores nothing for others until a person \
                                        switches hosting on, sets a limit, and allows the other \
                                        node to store.",
                recovery_action: "No action is needed. Switch hosting on only if you want to store \
                                  content for others.",
            },
            NetworkCode::QuotaExceeded => CodeEntry {
                code: self,
                title: "No space for hosted content",
                severity: Severity::Notice,
                detection: "The content offered, or found while fetching it, is above what is left \
                            of the limit for one node or for all, or above what was offered.",
                user_message: "Content of another computer was not stored, because it needs more \
                               space than you allow.",
                technical_explanation: "The limits count every blob once for each node. Space that \
                                        was promised to a download that is not finished counts as \
                                        used.",
                recovery_action: "Raise the limits for hosted content if you want to store it.",
            },
            NetworkCode::HostRefused => CodeEntry {
                code: self,
                title: "Copy was refused",
                severity: Severity::Notice,
                detection: "A node that was asked to keep a copy refused or gave up.",
                user_message: "A computer refused to keep a copy of your site. Another one is \
                               asked.",
                technical_explanation: "The other node says only that it refuses. Why is visible \
                                        on that computer.",
                recovery_action: "Ask its owner to allow it, or pair with another computer that \
                                  hosts content.",
            },
            NetworkCode::AuditFailed => CodeEntry {
                code: self,
                title: "Host did not pass an audit",
                severity: Severity::Warning,
                detection: "In an audit a host answered a challenge with a wrong digest or said \
                            that a blob is missing, or it did not answer all challenges within a \
                            minute.",
                user_message: "A computer that keeps a copy of your site could not show that it \
                               can read all of it.",
                technical_explanation: "A host is asked for the hash of a random number and a \
                                        blob, for up to eight random blobs in one audit. It can \
                                        answer only if it can read them at that moment. After \
                                        three failed audits in a row another host is asked for a \
                                        copy.",
                recovery_action: "No action is needed while enough other hosts answer. If this \
                                  goes on, ask the owner of that computer.",
            },
            NetworkCode::GoalInvalid => CodeEntry {
                code: self,
                title: "Number of copies not accepted",
                severity: Severity::Error,
                detection: "More than 32 copies were asked for, or copies of a site that is not \
                            published here.",
                user_message: "The number of copies was not changed.",
                technical_explanation: "Copies are asked for only for sites this computer \
                                        publishes.",
                recovery_action: "Choose a number up to 32 for a site that is published here.",
            },
            NetworkCode::UpdateNeedsRoom => CodeEntry {
                code: self,
                title: "No space for a new version",
                severity: Severity::Notice,
                detection: "What a new version of a hosted site adds to the old one is above what \
                            is left of the limits, or above what was offered.",
                user_message: "A new version of a site you host for another computer was not \
                               stored, because it needs more space than you allow. The old version \
                               was kept.",
                technical_explanation: "The old version stays complete until the new one is, so \
                                        for a while both are here. Only what they do not share \
                                        counts twice.",
                recovery_action: "Raise the limits for hosted content by the size of the site, at \
                                  least until the new version is here.",
            },
            NetworkCode::SealKeyMissing => CodeEntry {
                code: self,
                title: "No key for a sealed site",
                severity: Severity::Notice,
                detection: "A version of a sealed site is here or was asked for, and no read key \
                            for its epoch is.",
                user_message: "This site is sealed, and this computer has no key to read it.",
                technical_explanation: "A sealed site can be stored without its key. A read key \
                                        belongs to one epoch of a site; when the publisher begins \
                                        another epoch, every reader needs the new key. Keys come \
                                        from the publisher's computer, and only while sealed_keys \
                                        is switched on here.",
                recovery_action: "Switch sealed_keys on, connect to the publisher's computer, or \
                                  enter a printed key. If you publish the site yourself, publish \
                                  it again.",
            },
            NetworkCode::SealKeyWrong => CodeEntry {
                code: self,
                title: "Key does not fit the site",
                severity: Severity::Warning,
                detection: "The commitment made from a read key is not the one in the signed \
                            record, the record is not one of that site and epoch, or a printed \
                            key has a typing error.",
                user_message: "A key for a sealed site was not taken, because it does not fit the \
                               site.",
                technical_explanation: "The record of a site says which key is the right one, \
                                        without telling it. The key was not stored and nothing \
                                        was decrypted with it.",
                recovery_action: "Compare a printed key with the sheet. If another computer sent \
                                  the key, ask its owner, and the publisher of the site.",
            },
            NetworkCode::SealNotOpened => CodeEntry {
                code: self,
                title: "Part of a sealed site does not open",
                severity: Severity::Error,
                detection: "The tag of a chunk or a head is wrong, a chunk has another length \
                            than its piece, or its padding is not zero. The blob has the right \
                            identifier.",
                user_message: "A part of a sealed site cannot be read. What you had before is \
                               still here.",
                technical_explanation: "The bytes are those that the publisher signed for, so the \
                                        fault is with the publisher: a wrong key in a manifest, \
                                        or a faulty program.",
                recovery_action: "Tell the publisher of the site and wait for the next version.",
            },
            NetworkCode::SealFormInvalid => CodeEntry {
                code: self,
                title: "Sealed site breaks a rule",
                severity: Severity::Error,
                detection: "The sealed part of a record, a root, a list, a head or a manifest \
                            does not have the form that is written down for it, or two of them \
                            contradict each other.",
                user_message: "A version of a sealed site was not taken, because it is not made \
                               as it has to be.",
                technical_explanation: "Lists are sorted and name no blob twice; a head has 16384 \
                                        bytes and names the site, version and epoch it was \
                                        reached from; a manifest names only chunks that are in \
                                        the lists.",
                recovery_action: "Tell the publisher of the site and wait for the next version.",
            },
            NetworkCode::SealLengthInvalid => CodeEntry {
                code: self,
                title: "Sealed chunk of an impossible length",
                severity: Severity::Error,
                detection: "A list names a chunk whose length is none of the 129 that the padding \
                            gives.",
                user_message: "A version of a sealed site was not taken, because its padding is \
                               wrong.",
                technical_explanation: "Without the padding the length of a chunk would tell \
                                        every host how long a file is. Hosts refuse such a site, \
                                        so that a faulty publisher notices.",
                recovery_action: "Tell the publisher of the site and wait for the next version.",
            },
            NetworkCode::SealHistoryInvalid => CodeEntry {
                code: self,
                title: "Sealed and open versions mixed",
                severity: Severity::Error,
                detection: "A record is sealed and the one held is not, or the reverse; or its \
                            epoch is lower than the one held, or has another key with the same \
                            epoch, or the same key with another epoch.",
                user_message: "A version of a site was not taken, because it would undo how the \
                               site is protected.",
                technical_explanation: "A site is sealed from its first version or never, and its \
                                        epoch only rises.",
                recovery_action: "If you publish the site, publish the files as a new site of the \
                                  kind you want. If not, ask its publisher.",
            },
            NetworkCode::SealKeyRefused => CodeEntry {
                code: self,
                title: "Key was not given",
                severity: Severity::Notice,
                detection: "A node asked for the read key of a site, and it is not a reader of \
                            that site, it asks for an earlier epoch, it is a computer of yours \
                            without the ability seal-keys, or the site is not published here.",
                user_message: "A computer asked for the key of a sealed site and did not get it.",
                technical_explanation: "The other node is told only that it gets no key. In this \
                                        version only the computer that publishes a site gives its \
                                        key.",
                recovery_action: "Share the site with that computer if it is meant to read it. If \
                                  not, nothing has to be done.",
            },
            NetworkCode::SealHostingOff => CodeEntry {
                code: self,
                title: "Sealed site not hosted",
                severity: Severity::Notice,
                detection: "A node offered a sealed site for hosting, and hosting_sealed does not \
                            include that node.",
                user_message: "A computer asked to keep a sealed site here. It was refused, \
                               because your settings do not allow it.",
                technical_explanation: "Nobody can see on this computer what is in a sealed site. \
                                        So hosting them is a separate decision, and begins with \
                                        your own computers only.",
                recovery_action: "Change hosting_sealed if you want to keep sealed sites for that \
                                  computer.",
            },
            NetworkCode::SealGatewayClosed => CodeEntry {
                code: self,
                title: "Sealed site not shown in the browser",
                severity: Severity::Notice,
                detection: "The local gateway was asked for a site whose record is sealed.",
                user_message: "This site is sealed, and sealed sites cannot be opened in the \
                               browser.",
                technical_explanation: "Every user and every program of this computer can read \
                                        what the gateway serves.",
                recovery_action: "Write the files of the site to a private directory and open \
                                  them there.",
            },
            NetworkCode::SealKeyFileUnusable => CodeEntry {
                code: self,
                title: "File with read keys not usable",
                severity: Severity::Error,
                detection: "sealed-keys.json cannot be read, has content this version does not \
                            accept, has no room for another key, or its group or other users have \
                            access to it.",
                user_message: "The file with the keys of your sealed sites cannot be used.",
                technical_explanation: "The file holds secrets and must have mode 0600, like the \
                                        key of this node.",
                recovery_action: "Remove the access of others to sealed-keys.json. If others \
                                  could read it, use site reseal for the sites you publish. If \
                                  the file is damaged, move it away; the keys are asked for again.",
            },
        }
    }

    /// The code as a validated [`ErrorCode`].
    ///
    /// Returns `None` only if the text form is not a valid TUR network code; a
    /// unit test checks that this never happens for a registered code.
    pub fn error_code(self) -> Option<ErrorCode> {
        self.as_str()
            .parse::<ErrorCode>()
            .ok()
            .filter(|code| code.family() == Family::Network)
    }
}

/// The whole registry, in code order.
pub fn registry() -> Vec<CodeEntry> {
    NetworkCode::all().iter().map(|code| code.entry()).collect()
}

/// Wording that must never appear in a registry entry: it would steer a user
/// towards bypassing a check.
pub const FORBIDDEN_WORDING: &[&str] =
    &["force", "override", "ignore", "skip", "disable", "anyway"];

/// A condition with a registered code and what exactly went wrong.
///
/// The detail is for the local log and the terminal. It never holds a secret
/// and is never sent to another node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkError {
    /// The code.
    pub code: NetworkCode,
    /// What exactly went wrong.
    pub detail: String,
}

impl NetworkError {
    /// An error with this code and detail.
    pub fn new(code: NetworkCode, detail: impl Into<String>) -> NetworkError {
        NetworkError {
            code,
            detail: detail.into(),
        }
    }
}

impl fmt::Display for NetworkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.detail)
    }
}

impl std::error::Error for NetworkError {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_code_parses_as_a_network_code() {
        for &code in NetworkCode::all() {
            let parsed = code
                .error_code()
                .unwrap_or_else(|| panic!("{code} does not parse"));
            assert_eq!(parsed.family(), Family::Network);
            assert_eq!(parsed.as_str(), code.as_str());
        }
    }

    #[test]
    fn codes_are_unique_and_use_the_topics_of_this_component() {
        let mut texts: BTreeSet<&str> = BTreeSet::new();
        for code in NetworkCode::all() {
            let text = code.as_str();
            assert!(texts.insert(text), "{text} is used twice");
            let known = [
                "NODE", "PEER", "PAIR", "WIRE", "MSG", "BLOB", "SITE", "HOST", "SEAL",
            ]
            .iter()
            .any(|topic| text.starts_with(&format!("TUR-NETWORK-{topic}-")));
            assert!(known, "{text}");
        }
    }

    #[test]
    fn every_entry_is_complete() {
        let entries = registry();
        assert_eq!(entries.len(), NetworkCode::all().len());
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
