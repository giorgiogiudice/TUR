// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The part of the control protocol that is about names. The methods are in the
//! table of [`crate::control`].
//!
//! Without a ledger all of them are refused with `TUR-NETWORK-NAMES-001`.
//!
//! **Every answer that says something about names has a [`Freshness`] in it.**
//! A computer that is cut off still answers from what it has, and this is how
//! one sees it. A name that is not registered is an answer and not a failure,
//! because that too is only as true as it is fresh.
//!
//! No method takes a key. An operation is made and signed with the program
//! `tur-names`, on any computer, and only handed in here.

use serde::{Deserialize, Serialize};
use tur_names::codes::NamesCode;
use tur_names::op::Target;
use tur_names::record::{HistoryEntry, Life, NameRecord};
use tur_names::{LedgerId, Name, NoteHash, OpId, OwnerKey};
use tur_network::{ContentId, NodeId};

/// How many names below a name are listed. How many there are is told too.
pub const MAX_BELOW: usize = 500;

/// How many steps of a history are returned at most.
pub const MAX_HISTORY: u32 = 500;

/// How far this computer is with the ledger, and how sure that is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Freshness {
    /// The height of the last final block that is here.
    pub height: u64,
    /// The time of that block, in Unix milliseconds. 0 if there is none.
    pub at: u64,
    /// The last moment for which enough witnesses have confirmed what is here,
    /// in Unix milliseconds, by their clocks. Nothing if they never have since
    /// the daemon was started.
    pub verified_as_of: Option<u64>,
    /// `current`, `behind` or `unconfirmed`.
    pub standing: String,
    /// The code for a standing that is not `current`.
    pub code: Option<NamesCode>,
    /// If it is behind, how many blocks are missing at least.
    pub missing_blocks: u64,
}

/// The parameters of a method that is about one name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NameOnly {
    /// The name.
    pub name: String,
}

/// The parameters of `names_history`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AskHistory {
    /// The name.
    pub name: String,
    /// How many of the oldest steps to leave out.
    #[serde(default)]
    pub skip: u64,
    /// How many steps to return, at most [`MAX_HISTORY`], which it also is
    /// without a number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

/// The parameters of `names_submit`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubmitName {
    /// The text of the file that `tur-names op …` wrote.
    pub operation: String,
}

/// Leaves the operation out: a registration that nobody has seen yet is a
/// secret.
impl std::fmt::Debug for SubmitName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SubmitName").finish_non_exhaustive()
    }
}

/// The parameters of `names_wait`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AskOperation {
    /// The identifier of the operation.
    pub operation: String,
}

/// The parameters of `names_offers`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AskOffers {
    /// The public key of a person.
    pub key: String,
}

/// The parameters of `names_state`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AskState {
    /// Answer also if the witnesses do not confirm what is here at the moment.
    /// Without it that is refused with `TUR-NETWORK-NAMES-009`.
    #[serde(default)]
    pub even_if_stale: bool,
}

/// The result of `names_state`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedState {
    /// The text of the file that `tur-names op … --state` reads. The client
    /// writes it: the daemon writes nowhere but in its own directories.
    pub state: String,
    /// How fresh this is.
    pub freshness: Freshness,
}

/// The parameters of `names_contact_add`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddContact {
    /// A witness and its addresses, in the form of
    /// [`crate::names::contacts::Contact`].
    pub contact: String,
}

/// The parameters of `names_contact_remove`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveContact {
    /// The identifier of the witness.
    pub node: String,
}

/// The result of `names_contacts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContactList {
    /// The witnesses with their addresses.
    pub contacts: Vec<String>,
}

/// The result of `names_status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamesStatus {
    /// The ledger: the hash of its genesis document.
    pub ledger: LedgerId,
    /// The words in the genesis document.
    pub note: String,
    /// `follower`, or `witness`, which is a follower as well.
    pub role: String,
    /// The length of an epoch, in milliseconds.
    pub epoch_ms: u64,
    /// The current epoch by the clock of this computer.
    pub epoch: u64,
    /// How many witnesses have to agree.
    pub quorum: u64,
    /// How far this computer is.
    pub freshness: Freshness,
    /// Two final blocks contradict each other. Nothing goes on until a person
    /// has looked at it.
    pub halted: bool,
    /// The blocks and operations are on the disk.
    pub saved: bool,
    /// The witnesses, in the order of the genesis document.
    pub witnesses: Vec<WitnessState>,
    /// How many operations are not decided.
    pub tracked: u64,
    /// What there is to say about the witness here.
    pub witness: Option<WitnessRole>,
}

/// A witness, as this computer sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WitnessState {
    /// The witness.
    pub node: NodeId,
    /// Its fingerprint.
    pub fingerprint: String,
    /// It is this computer.
    pub this: bool,
    /// Its address, if one is known here.
    pub contact: Option<String>,
    /// There is a connection with it.
    pub connected: bool,
    /// The last statement it signed about how far it is.
    pub last_head: Option<LastHead>,
}

/// What a witness said about itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LastHead {
    /// When, by its clock, in Unix milliseconds.
    pub at: u64,
    /// The height of its last final block.
    pub final_height: u64,
    /// The height of its longest chain.
    pub tip_height: u64,
}

/// The witness on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WitnessRole {
    /// It takes part. If not, it could not write to the disk, or it is halted.
    pub running: bool,
    /// The code of the reason why it does not.
    pub code: Option<String>,
    /// The last epoch it voted in, or in which it was started, or in which it
    /// will not vote because it is silent.
    pub last_epoch: u64,
    /// If it is silent, the epoch until which it is so in any case, that one
    /// included. It takes part and does not vote, because it was started without
    /// a record of its votes and may have voted before.
    pub silent_until: Option<u64>,
    /// What a silent witness waits for: one of [`silence`].
    pub silent_for: Option<String>,
    /// How many operations wait for a block.
    pub waiting: u64,
    /// How many nodes that are not witnesses are connected.
    pub guests: u64,
    /// How often another witness was seen to sign two different things for the
    /// same epoch, since the start.
    pub evidence: u64,
    /// How many proofs of that are on the disk, also from before the start.
    pub evidence_files: u64,
    /// The file with the proof for the latest epoch.
    pub newest_evidence: Option<String>,
}

/// What a silent witness waits for.
pub mod silence {
    /// That the epochs are over in which it may have voted before.
    pub const WINDOW: &str = "window";
    /// They are over. That enough other witnesses say how far they are, and
    /// that it has all they have.
    pub const STATEMENTS: &str = "statements";
}

/// A key in every form in which people see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyForms {
    /// The whole key. Only this identifies somebody.
    pub key: OwnerKey,
    /// Eight characters to recognise it by.
    pub fingerprint: String,
    /// Four words to read aloud.
    pub spoken: String,
}

/// One person or several.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Party {
    /// The keys.
    pub keys: Vec<KeyForms>,
    /// How many of them have to sign.
    pub threshold: u8,
}

/// The result of `names_resolve`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resolved {
    /// The name.
    pub name: Name,
    /// Whether it counts. Nothing if it is not registered.
    pub life: Option<Life>,
    /// What it shows. Nothing if it does not count.
    pub target: Option<Target>,
    /// Its ownership epoch.
    pub epoch: Option<u64>,
    /// How fresh this is.
    pub freshness: Freshness,
}

/// The result of `names_show`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shown {
    /// The name.
    pub name: Name,
    /// Whether it counts. Nothing if it is not registered.
    pub life: Option<Life>,
    /// The record without its history. `names_history` returns that.
    pub record: Option<Box<NameRecord>>,
    /// The owner with every form of the keys.
    pub owner: Option<Party>,
    /// What the next operation on the name has to state.
    pub next: Option<Position>,
    /// The newest version of the site it shows, if that is on this computer.
    pub site_here: Option<SiteHere>,
    /// The offer that waits for an answer, if there is one.
    pub offer: Option<Offer>,
    /// The names below it.
    pub below: Below,
    /// How fresh this is.
    pub freshness: Freshness,
}

/// A version of a site on this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteHere {
    /// Its number.
    pub version: u64,
    /// The identifier of its signed record.
    pub record: ContentId,
}

/// The ownership epoch and the version an operation is made for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Position {
    /// The ownership epoch.
    pub epoch: u64,
    /// The version. Operations that state none have 0 instead.
    pub version: u64,
}

/// The names below a name, at most [`MAX_BELOW`] of each kind.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Below {
    /// Those that are part of the name. A transfer includes them.
    pub included: Vec<Name>,
    /// How many of them there are.
    pub included_count: u64,
    /// Those with owners of their own. A transfer does **not** include them.
    pub not_included: Vec<Name>,
    /// How many of them there are.
    pub not_included_count: u64,
}

/// The offer of a name to somebody.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Offer {
    /// The name.
    pub name: Name,
    /// The operation that made the offer. An answer to it names it.
    pub transfer: OpId,
    /// The ownership epoch an answer is made for.
    pub epoch: u64,
    /// Who owns the name now.
    pub from: Party,
    /// Who may accept.
    pub to: Party,
    /// Whether the recipient may keep what the name shows.
    pub keep_target: bool,
    /// What the name shows now.
    pub target: Option<Target>,
    /// The hash of an agreement, if there is one.
    pub note_hash: Option<NoteHash>,
    /// The last moment for accepting, in Unix milliseconds.
    pub expires_at: u64,
    /// The names below it: which a transfer includes, and which not.
    pub below: Below,
}

/// The result of `names_offers`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Offers {
    /// The names that are offered to the key.
    pub offers: Vec<Offer>,
    /// How fresh this is.
    pub freshness: Freshness,
}

/// The result of `names_history`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NameHistory {
    /// The name.
    pub name: Name,
    /// The steps that were asked for, oldest first. None if the name is not
    /// registered.
    pub entries: Vec<HistoryEntry>,
    /// How many steps there are in all.
    pub count: u64,
    /// How fresh this is.
    pub freshness: Freshness,
}

/// What became of an operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Submission {
    /// The operation.
    pub operation: OpId,
    /// `held`: a registration that waits until its announcement is final and
    /// old enough, and that nobody else has seen. `pending`: the witnesses have
    /// it or will. `final`: it is recorded. `refused`: it never will be.
    pub state: String,
    /// The height of the block it is in, if it is final.
    pub height: Option<u64>,
    /// The code of the reason, if it was refused.
    pub code: Option<NamesCode>,
    /// The reason for people, if it was refused.
    pub message: Option<String>,
    /// While it is pending, why a witness did not want it yet, if one said so.
    /// The next witness may see it differently.
    pub witness_said: Option<NamesCode>,
    /// It survives a restart of the daemon.
    pub saved: bool,
}

/// The states of a [`Submission`].
pub mod states {
    /// Waits for its announcement.
    pub const HELD: &str = "held";
    /// Not decided.
    pub const PENDING: &str = "pending";
    /// Recorded.
    pub const FINAL: &str = "final";
    /// Refused for good.
    pub const REFUSED: &str = "refused";
}

/// The result of `names_submit` and `names_wait`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    /// What became of it.
    pub submission: Submission,
    /// How fresh this is.
    pub freshness: Freshness,
}

/// The result of `names_tracked`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrackedList {
    /// The operations that are not decided.
    pub operations: Vec<Submission>,
    /// How fresh this is.
    pub freshness: Freshness,
}
