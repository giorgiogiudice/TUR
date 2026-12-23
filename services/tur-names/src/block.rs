// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The genesis document, and what witnesses sign: blocks, votes and
//! statements about how far they are.
//!
//! A witness is a node of TUR Network with its node key. What it signs is an
//! [`Envelope`] of the network core. The signature covers the bytes
//!
//! ```text
//! "tur-network/1" 00 <kind> 00 <payload>
//! ```
//!
//! with the kind `names-block`, `names-vote` or `names-head`, and the payload
//! is JSON, carried and signed as exactly the same text. Because the kinds
//! differ, a vote is never taken for a block. Operations are signed under
//! another prefix ([`crate::op`]).
//!
//! The identifier of a block is SHA-256 over
//!
//! ```text
//! "tur-names/1" 00 "block" 00 <payload>
//! ```
//!
//! The signature is not part of it, so nobody can make a second identifier
//! for the same block with another form of the signature. The payload names
//! the proposer, the epoch and the parent, so two different blocks of one
//! leader for one epoch have two identifiers.

use serde::{Deserialize, Serialize};
use tur_network::envelope::Envelope;
use tur_network::identity::{NodeId, NodeSecret};

use crate::SCHEMA_VERSION;
use crate::codes::{NamesCode, NamesError};
use crate::ids::{BlockId, LedgerId, StateHash, sha_256};
use crate::name::is_suffix;
use crate::op::{SignedOperation, VerifiedOperation};

/// The `kind` of a genesis document.
pub const GENESIS_KIND: &str = "tur-names-genesis";

/// The largest genesis document, in bytes.
pub const MAX_GENESIS: usize = 64 * 1024;

/// The most witnesses of a ledger.
pub const MAX_WITNESSES: usize = 64;

/// The most operations a genesis document can allow in one block.
pub const MAX_BLOCK_OPS: u32 = 64;

/// The most bytes the operations of one block have as JSON. A leader stops
/// there, so that the block fits into its container of 64 KiB.
pub const MAX_BLOCK_BYTES: usize = 48 * 1024;

/// What a genesis document says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenesisBody {
    /// Words for people. They also tell apart two ledgers that are otherwise
    /// the same.
    pub note: String,
    /// The witnesses, all different. Their order decides who leads when.
    pub witnesses: Vec<NodeId>,
    /// The length of an epoch, in milliseconds.
    pub epoch_ms: u64,
    /// Under what anybody may register a name: one label or several. A real
    /// ledger should only have suffixes that end with `.alt`, which are never
    /// names of the internet (RFC 9476).
    pub open_suffixes: Vec<String>,
    /// The most operations in one block.
    pub max_ops: u32,
    /// How many names one key can announce in one day.
    pub max_registrations_per_key_per_day: u32,
    /// The shortest delay of a recovery, in milliseconds.
    pub min_recovery_delay_ms: u64,
    /// The shortest time between the announcement of a name and its
    /// registration, in milliseconds. It should be many epochs, so that the
    /// announcement is final before anybody sees the name.
    pub min_commit_age_ms: u64,
    /// The longest time between them, in milliseconds.
    pub max_commit_age_ms: u64,
    /// For how long a name is registered, and what a renewal adds, in
    /// milliseconds.
    pub name_lifetime_ms: u64,
    /// For how long after that only the owner can have the name again, in
    /// milliseconds. Shorter than the lifetime.
    pub grace_ms: u64,
}

/// The document as it is written.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct GenesisDocument {
    schema_version: u32,
    kind: String,
    note: String,
    witnesses: Vec<NodeId>,
    epoch_ms: u64,
    open_suffixes: Vec<String>,
    max_ops: u32,
    max_registrations_per_key_per_day: u32,
    min_recovery_delay_ms: u64,
    min_commit_age_ms: u64,
    max_commit_age_ms: u64,
    name_lifetime_ms: u64,
    grace_ms: u64,
}

/// A genesis document: the witnesses and the rules of one ledger, which never
/// change.
///
/// The ledger's identifier is the hash of the exact bytes of the document, so
/// the document is kept and passed on as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Genesis {
    ledger: LedgerId,
    text: String,
    body: GenesisBody,
}

fn genesis_invalid(detail: impl Into<String>) -> NamesError {
    NamesError::new(NamesCode::GenesisInvalid, detail)
}

/// Whether no value of a list is there twice.
fn all_different<T: Ord>(list: &[T]) -> bool {
    let mut sorted: Vec<&T> = list.iter().collect();
    sorted.sort_unstable();
    sorted.windows(2).all(|pair| pair[0] != pair[1])
}

impl GenesisBody {
    fn check(&self) -> Result<(), NamesError> {
        if self.witnesses.is_empty() || self.witnesses.len() > MAX_WITNESSES {
            return Err(genesis_invalid("a ledger has 1 to 64 witnesses"));
        }
        if !all_different(&self.witnesses) {
            return Err(genesis_invalid("a witness is there twice"));
        }
        if !(100..=600_000).contains(&self.epoch_ms) {
            return Err(genesis_invalid("an epoch has 100 to 600000 milliseconds"));
        }
        if self.open_suffixes.is_empty() || !self.open_suffixes.iter().all(|one| is_suffix(one)) {
            return Err(genesis_invalid("an open suffix is one label or several"));
        }
        // A suffix below another one could be registered as a name, or be
        // below one, and two rules would say who owns what is below it.
        for one in &self.open_suffixes {
            let above = |other: &String| one.ends_with(&format!(".{other}"));
            if self.open_suffixes.iter().any(above) {
                return Err(genesis_invalid("an open suffix is below another one"));
            }
        }
        if !all_different(&self.open_suffixes) {
            return Err(genesis_invalid("a suffix is there twice"));
        }
        if !(1..=MAX_BLOCK_OPS).contains(&self.max_ops) {
            return Err(genesis_invalid("a block has 1 to 64 operations"));
        }
        if self.max_registrations_per_key_per_day == 0 {
            return Err(genesis_invalid("nobody could register a name"));
        }
        if self.min_recovery_delay_ms == 0 {
            return Err(genesis_invalid("a recovery without delay is a takeover"));
        }
        if self.min_commit_age_ms < self.epoch_ms {
            return Err(genesis_invalid(
                "a name has to be announced at least an epoch before",
            ));
        }
        if self.max_commit_age_ms <= self.min_commit_age_ms {
            return Err(genesis_invalid("no announcement would ever count"));
        }
        if self.grace_ms == 0 || self.name_lifetime_ms <= self.grace_ms {
            return Err(genesis_invalid(
                "a name lives longer than its grace period, and that is not zero",
            ));
        }
        Ok(())
    }
}

impl Genesis {
    /// Writes a new document.
    ///
    /// # Errors
    ///
    /// [`NamesCode::GenesisInvalid`] if a value is outside its limits.
    pub fn create(body: GenesisBody) -> Result<Genesis, NamesError> {
        let document = GenesisDocument {
            schema_version: SCHEMA_VERSION,
            kind: GENESIS_KIND.to_owned(),
            note: body.note,
            witnesses: body.witnesses,
            epoch_ms: body.epoch_ms,
            open_suffixes: body.open_suffixes,
            max_ops: body.max_ops,
            max_registrations_per_key_per_day: body.max_registrations_per_key_per_day,
            min_recovery_delay_ms: body.min_recovery_delay_ms,
            min_commit_age_ms: body.min_commit_age_ms,
            max_commit_age_ms: body.max_commit_age_ms,
            name_lifetime_ms: body.name_lifetime_ms,
            grace_ms: body.grace_ms,
        };
        let mut text = serde_json::to_string_pretty(&document)
            .map_err(|_| genesis_invalid("it cannot be written as JSON"))?;
        text.push('\n');
        Genesis::parse(&text)
    }

    /// Reads a document. Every byte of the text counts for the identifier.
    ///
    /// # Errors
    ///
    /// [`NamesCode::GenesisInvalid`].
    pub fn parse(text: &str) -> Result<Genesis, NamesError> {
        if text.len() > MAX_GENESIS {
            return Err(genesis_invalid("it is larger than 64 KiB"));
        }
        let document: GenesisDocument = serde_json::from_str(text).map_err(|error| {
            genesis_invalid(format!(
                "not of the expected form (line {}, column {})",
                error.line(),
                error.column()
            ))
        })?;
        if document.schema_version != SCHEMA_VERSION || document.kind != GENESIS_KIND {
            return Err(genesis_invalid("another version or kind"));
        }
        let body = GenesisBody {
            note: document.note,
            witnesses: document.witnesses,
            epoch_ms: document.epoch_ms,
            open_suffixes: document.open_suffixes,
            max_ops: document.max_ops,
            max_registrations_per_key_per_day: document.max_registrations_per_key_per_day,
            min_recovery_delay_ms: document.min_recovery_delay_ms,
            min_commit_age_ms: document.min_commit_age_ms,
            max_commit_age_ms: document.max_commit_age_ms,
            name_lifetime_ms: document.name_lifetime_ms,
            grace_ms: document.grace_ms,
        };
        body.check()?;
        Ok(Genesis {
            ledger: LedgerId::of(text.as_bytes()),
            text: text.to_owned(),
            body,
        })
    }

    /// The identifier of the ledger.
    pub fn ledger(&self) -> LedgerId {
        self.ledger
    }

    /// The exact text of the document.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// What it says.
    pub fn body(&self) -> &GenesisBody {
        &self.body
    }

    /// The witnesses.
    pub fn witnesses(&self) -> &[NodeId] {
        &self.body.witnesses
    }

    /// Whether a node is a witness.
    pub fn is_witness(&self, node: &NodeId) -> bool {
        self.body.witnesses.contains(node)
    }

    /// How many witnesses have to vote for a block: two thirds of them,
    /// rounded up.
    pub fn quorum(&self) -> usize {
        (2 * self.body.witnesses.len()).div_ceil(3)
    }

    /// How many witnesses can be dishonest without harm: fewer than a third.
    pub fn tolerated(&self) -> usize {
        (self.body.witnesses.len() - 1) / 3
    }

    /// The epoch of a time.
    pub fn epoch_at(&self, now_ms: u64) -> u64 {
        now_ms / self.body.epoch_ms
    }

    /// The time of the ledger in an epoch, in Unix milliseconds: when the
    /// epoch begins.
    pub fn time_of(&self, epoch: u64) -> u64 {
        epoch.saturating_mul(self.body.epoch_ms)
    }

    /// The witness that may propose a block in an epoch.
    ///
    /// The first eight bytes of the hash of the ledger's identifier and the
    /// epoch, both most significant byte first, modulo the number of
    /// witnesses.
    pub fn leader(&self, epoch: u64) -> NodeId {
        let hash = sha_256(&[self.ledger.as_bytes(), &epoch.to_be_bytes()]);
        let number = hash[..8]
            .iter()
            .fold(0u64, |sum, &byte| (sum << 8) | u64::from(byte));
        let count = self.body.witnesses.len() as u64;
        self.body.witnesses[(number % count) as usize]
    }
}

/// What a block says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Block {
    /// The version, 1.
    pub v: u32,
    /// The ledger.
    pub ledger: LedgerId,
    /// The block before it.
    pub parent: BlockId,
    /// One more than the height of the parent.
    pub height: u64,
    /// When it was proposed. Higher than the epoch of the parent.
    pub epoch: u64,
    /// The operations, in the order in which they are applied.
    pub ops: Vec<SignedOperation>,
    /// The hash of the state after them.
    pub state: StateHash,
    /// The leader of the epoch, who signs the block.
    pub proposer: NodeId,
}

/// A block and the signature of its proposer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SignedBlock(Envelope);

/// The text that was signed.
///
/// The container does not hand it out by itself, so it is read from the
/// container's JSON, where it always is.
fn payload(envelope: &Envelope) -> String {
    let json = serde_json::to_value(envelope).unwrap_or_default();
    let text = json.get("payload").and_then(serde_json::Value::as_str);
    text.unwrap_or_default().to_owned()
}

impl SignedBlock {
    /// The kind of envelope.
    pub const KIND: &'static str = "names-block";

    /// Signs a block.
    ///
    /// # Errors
    ///
    /// [`NamesCode::BlockMalformed`] if it is too large.
    pub fn sign(secret: &NodeSecret, block: &Block) -> Result<SignedBlock, NamesError> {
        Envelope::seal(secret, SignedBlock::KIND, block)
            .map(SignedBlock)
            .map_err(|error| NamesError::from_network(NamesCode::BlockMalformed, &error))
    }

    /// The identifier of the block.
    pub fn id(&self) -> BlockId {
        let payload = payload(&self.0);
        BlockId::from_bytes(sha_256(&[b"tur-names/1\0block\0", payload.as_bytes()]))
    }
}

/// A block whose signatures were all checked, and which is from the leader of
/// its epoch. Whether its operations are valid depends on its parent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenBlock {
    id: BlockId,
    block: Block,
    operations: Vec<VerifiedOperation>,
    signed: SignedBlock,
}

impl OpenBlock {
    /// Checks everything about a block that does not depend on other blocks.
    ///
    /// # Errors
    ///
    /// [`NamesCode::BlockMalformed`], [`NamesCode::BlockWrongLeader`], and
    /// [`NamesCode::BlockInvalidOperation`] if a signature on an operation is
    /// wrong.
    pub fn open(signed: &SignedBlock, genesis: &Genesis) -> Result<OpenBlock, NamesError> {
        let malformed = |detail: &str| Err(NamesError::new(NamesCode::BlockMalformed, detail));
        let (signer, block) = signed
            .0
            .open::<Block>(SignedBlock::KIND)
            .map_err(|error| NamesError::from_network(NamesCode::BlockMalformed, &error))?;
        if block.v != 1 {
            return malformed("another version");
        }
        if block.ledger != genesis.ledger() {
            return malformed("it is for another ledger");
        }
        if signer != block.proposer {
            return malformed("it is not signed by its proposer");
        }
        if block.height == 0 || block.epoch == 0 {
            return malformed("only the genesis block has height or epoch 0");
        }
        if signer != genesis.leader(block.epoch) {
            return Err(NamesError::new(
                NamesCode::BlockWrongLeader,
                format!("{signer} does not lead epoch {}", block.epoch),
            ));
        }
        if block.ops.len() > genesis.body().max_ops as usize {
            return malformed("it has too many operations");
        }
        let mut operations: Vec<VerifiedOperation> = Vec::with_capacity(block.ops.len());
        for operation in &block.ops {
            let verified = operation.verify().map_err(|error| {
                NamesError::new(NamesCode::BlockInvalidOperation, error.to_string())
            })?;
            operations.push(verified);
        }
        Ok(OpenBlock {
            id: signed.id(),
            block,
            operations,
            signed: signed.clone(),
        })
    }

    /// The identifier.
    pub fn id(&self) -> BlockId {
        self.id
    }

    /// What it says.
    pub fn block(&self) -> &Block {
        &self.block
    }

    /// Its operations, in order.
    pub fn operations(&self) -> &[VerifiedOperation] {
        &self.operations
    }

    /// The block as it was signed.
    pub fn signed(&self) -> &SignedBlock {
        &self.signed
    }
}

/// What a vote says: this witness saw this block first in this epoch, found it
/// valid, and it continues a longest notarized chain the witness knows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Vote {
    /// The version, 1.
    pub v: u32,
    /// The ledger.
    pub ledger: LedgerId,
    /// The epoch of the block, in which the vote is given.
    pub epoch: u64,
    /// The block.
    pub block: BlockId,
}

/// A vote and the signature of the witness.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SignedVote(Envelope);

/// A vote whose signature was checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenVote {
    /// The witness.
    pub voter: NodeId,
    /// The epoch.
    pub epoch: u64,
    /// The block.
    pub block: BlockId,
    /// The vote as it was signed.
    pub signed: SignedVote,
}

impl SignedVote {
    /// The kind of envelope.
    pub const KIND: &'static str = "names-vote";

    /// Signs a vote for a block of an epoch.
    ///
    /// # Errors
    ///
    /// None in practice.
    pub fn sign(
        secret: &NodeSecret,
        ledger: LedgerId,
        epoch: u64,
        block: BlockId,
    ) -> Result<SignedVote, NamesError> {
        let vote = Vote {
            v: 1,
            ledger,
            epoch,
            block,
        };
        Envelope::seal(secret, SignedVote::KIND, &vote)
            .map(SignedVote)
            .map_err(|error| NamesError::from_network(NamesCode::VoteInvalid, &error))
    }

    /// The hash of exactly this signed vote, its signature included, to
    /// recognise a copy that was verified before. It is no identifier.
    pub(crate) fn digest(&self) -> [u8; 32] {
        let id = self.0.id();
        let mut hash = [0u8; 32];
        hash.copy_from_slice(&id.as_bytes()[1..]);
        hash
    }

    /// Who is said to have signed. Not verified.
    pub fn claimed_voter(&self) -> NodeId {
        self.0.claimed_signer()
    }

    /// Checks everything about a vote that does not depend on its block.
    ///
    /// # Errors
    ///
    /// [`NamesCode::VoteInvalid`]; [`NamesCode::NotAWitness`].
    pub fn open(&self, genesis: &Genesis) -> Result<OpenVote, NamesError> {
        let voter = self.claimed_voter();
        if !genesis.is_witness(&voter) {
            return Err(NamesError::new(
                NamesCode::NotAWitness,
                format!("{voter} voted"),
            ));
        }
        let (voter, vote) = self
            .0
            .open::<Vote>(SignedVote::KIND)
            .map_err(|error| NamesError::from_network(NamesCode::VoteInvalid, &error))?;
        if vote.v != 1 || vote.ledger != genesis.ledger() {
            return Err(NamesError::new(
                NamesCode::VoteInvalid,
                "it is of another version or for another ledger",
            ));
        }
        Ok(OpenVote {
            voter,
            epoch: vote.epoch,
            block: vote.block,
            signed: self.clone(),
        })
    }
}

/// How far a witness says it is.
///
/// It proves nothing about blocks. A follower uses it to find out that
/// something is missing, and counts witnesses that say there is nothing newer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Head {
    /// The version, 1.
    pub v: u32,
    /// The ledger.
    pub ledger: LedgerId,
    /// When the witness says so, by its clock, in Unix milliseconds.
    pub at: u64,
    /// The height of its last final block.
    pub final_height: u64,
    /// Its last final block.
    pub final_block: BlockId,
    /// The height of its longest notarized chain.
    pub tip_height: u64,
    /// The end of that chain.
    pub tip: BlockId,
}

/// A statement about how far a witness is, with its signature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SignedHead(Envelope);

impl SignedHead {
    /// The kind of envelope.
    pub const KIND: &'static str = "names-head";

    /// Signs a statement.
    ///
    /// # Errors
    ///
    /// None in practice.
    pub fn sign(secret: &NodeSecret, head: &Head) -> Result<SignedHead, NamesError> {
        Envelope::seal(secret, SignedHead::KIND, head)
            .map(SignedHead)
            .map_err(|error| NamesError::from_network(NamesCode::MessageInvalid, &error))
    }

    /// Checks a statement and says which witness made it.
    ///
    /// # Errors
    ///
    /// [`NamesCode::MessageInvalid`]; [`NamesCode::NotAWitness`].
    pub fn open(&self, genesis: &Genesis) -> Result<(NodeId, Head), NamesError> {
        let (signer, head) = self
            .0
            .open::<Head>(SignedHead::KIND)
            .map_err(|error| NamesError::from_network(NamesCode::MessageInvalid, &error))?;
        if !genesis.is_witness(&signer) {
            return Err(NamesError::new(
                NamesCode::NotAWitness,
                format!("{signer} says how far it is"),
            ));
        }
        if head.v != 1 || head.ledger != genesis.ledger() {
            return Err(NamesError::new(
                NamesCode::MessageInvalid,
                "it is of another version or about another ledger",
            ));
        }
        Ok((signer, head))
    }
}

/// A block and the votes for it. With votes of enough witnesses it is
/// notarized, and whoever has the genesis document can check that.
///
/// The proposer's signature on the block is its vote, so there is none of it
/// among the votes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CertifiedBlock {
    /// The block.
    pub block: SignedBlock,
    /// The votes of the other witnesses.
    pub votes: Vec<SignedVote>,
}

impl CertifiedBlock {
    /// Checks the block and every vote, and that there are enough of them.
    ///
    /// # Errors
    ///
    /// Those of [`OpenBlock::open`] and [`SignedVote::open`], and
    /// [`NamesCode::BlockUncertified`] if a vote is for something else, a
    /// witness is there twice, or there are too few.
    pub fn open(&self, genesis: &Genesis) -> Result<(OpenBlock, Vec<OpenVote>), NamesError> {
        let uncertified =
            |detail: String| Err(NamesError::new(NamesCode::BlockUncertified, detail));
        if self.votes.len() > genesis.witnesses().len() {
            return uncertified("there are more votes than witnesses".to_owned());
        }
        let block = OpenBlock::open(&self.block, genesis)?;
        let mut voters: Vec<NodeId> = vec![block.block().proposer];
        let mut votes: Vec<OpenVote> = Vec::with_capacity(self.votes.len());
        for signed in &self.votes {
            let vote = signed.open(genesis)?;
            if vote.block != block.id() || vote.epoch != block.block().epoch {
                return uncertified("a vote is for another block".to_owned());
            }
            if voters.contains(&vote.voter) {
                return uncertified(format!("{} is there twice", vote.voter));
            }
            voters.push(vote.voter);
            votes.push(vote);
        }
        if voters.len() < genesis.quorum() {
            return uncertified(format!("{} of {} votes", voters.len(), genesis.quorum()));
        }
        Ok((block, votes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::State;
    use crate::testing::{genesis, leader, witness};

    fn block(genesis: &Genesis, epoch: u64) -> Block {
        Block {
            v: 1,
            ledger: genesis.ledger(),
            parent: genesis.ledger().genesis_block(),
            height: 1,
            epoch,
            ops: Vec::new(),
            state: State::new(genesis).hash(),
            proposer: genesis.leader(epoch),
        }
    }

    #[test]
    fn the_identifier_of_a_ledger_is_the_hash_of_the_text() {
        let genesis = genesis(4);
        let read = Genesis::parse(genesis.text()).expect("read");
        assert_eq!(read, *genesis);
        // One more space is another ledger.
        let other = Genesis::parse(&format!("{} ", genesis.text())).expect("read");
        assert_eq!(other.body(), genesis.body());
        assert_ne!(other.ledger(), genesis.ledger());
    }

    #[test]
    fn values_outside_the_limits_are_refused() {
        let good = genesis(4).body().clone();
        let changes: [fn(&mut GenesisBody); 16] = [
            |body| body.witnesses.clear(),
            |body| body.witnesses = vec![body.witnesses[0]; 2],
            |body| body.epoch_ms = 99,
            |body| body.epoch_ms = 600_001,
            |body| body.open_suffixes.clear(),
            |body| body.open_suffixes = vec!["a..b".to_owned()],
            |body| body.open_suffixes = vec!["alt".to_owned(), "tur.alt".to_owned()],
            |body| body.open_suffixes = vec!["ai".to_owned(), "ai".to_owned()],
            |body| body.max_ops = 0,
            |body| body.max_ops = 65,
            |body| body.max_registrations_per_key_per_day = 0,
            |body| body.min_recovery_delay_ms = 0,
            |body| body.min_commit_age_ms = body.epoch_ms - 1,
            |body| body.max_commit_age_ms = body.min_commit_age_ms,
            |body| body.grace_ms = 0,
            |body| body.name_lifetime_ms = body.grace_ms,
        ];
        assert!(Genesis::create(good.clone()).is_ok());
        for (number, change) in changes.iter().enumerate() {
            let mut body = good.clone();
            change(&mut body);
            let error = Genesis::create(body).expect_err("outside the limits");
            assert_eq!(error.code, NamesCode::GenesisInvalid, "{number}");
        }
        let more = genesis(4)
            .text()
            .replace("\"note\"", "\"more\": 1, \"note\"");
        assert!(Genesis::parse(&more).is_err());
        assert!(Genesis::parse("").is_err());
    }

    #[test]
    fn the_quorum_is_two_thirds_rounded_up() {
        for (witnesses, quorum, tolerated) in [
            (1, 1, 0),
            (2, 2, 0),
            (3, 2, 0),
            (4, 3, 1),
            (5, 4, 1),
            (6, 4, 1),
            (7, 5, 2),
            (10, 7, 3),
        ] {
            let genesis = genesis(witnesses);
            assert_eq!(genesis.quorum(), quorum, "{witnesses}");
            assert_eq!(genesis.tolerated(), tolerated, "{witnesses}");
            // Two quorums have an honest witness in common.
            assert!(2 * quorum > usize::from(witnesses) + tolerated);
        }
    }

    #[test]
    fn every_witness_leads_sometimes() {
        let genesis = genesis(4);
        let mut counts = [0u32; 4];
        for epoch in 1..=400 {
            counts[usize::from(leader(&genesis, epoch))] += 1;
        }
        assert!(counts.iter().all(|&count| count > 50), "{counts:?}");
    }

    #[test]
    fn only_the_leader_makes_a_block() {
        let genesis = genesis(4);
        let good = block(&genesis, 5);
        let number = leader(&genesis, 5);
        let signed = SignedBlock::sign(&witness(number), &good).expect("signed");
        let open = OpenBlock::open(&signed, &genesis).expect("good");
        assert_eq!(open.id(), signed.id());
        assert_eq!(*open.block(), good);

        let code = |secret: &NodeSecret, block: &Block| {
            let signed = SignedBlock::sign(secret, block).expect("signed");
            OpenBlock::open(&signed, &genesis)
                .expect_err("refused")
                .code
        };
        // Signed by another one, in the name of the leader or in its own.
        let other = witness((number + 1) % 4);
        assert_eq!(code(&other, &good), NamesCode::BlockMalformed);
        let mut stolen = good.clone();
        stolen.proposer = other.node_id();
        assert_eq!(code(&other, &stolen), NamesCode::BlockWrongLeader);

        let secret = witness(number);
        let mut wrong = good.clone();
        wrong.v = 2;
        assert_eq!(code(&secret, &wrong), NamesCode::BlockMalformed);
        let mut wrong = good.clone();
        wrong.ledger = LedgerId::from_bytes([1; 32]);
        assert_eq!(code(&secret, &wrong), NamesCode::BlockMalformed);
        let mut wrong = good;
        wrong.height = 0;
        assert_eq!(code(&secret, &wrong), NamesCode::BlockMalformed);
    }

    #[test]
    fn the_identifier_of_a_block_does_not_depend_on_the_signature() {
        let genesis = genesis(4);
        let content = block(&genesis, 5);
        let one = SignedBlock::sign(&witness(0), &content).expect("signed");
        let other = SignedBlock::sign(&witness(1), &content).expect("signed");
        assert_ne!(one, other);
        assert_eq!(one.id(), other.id());
        let mut changed = content;
        changed.height = 2;
        let changed = SignedBlock::sign(&witness(0), &changed).expect("signed");
        assert_ne!(changed.id(), one.id());
        // The hash of nothing would be the same for every block.
        let nothing = sha_256(&[b"tur-names/1\0block\0"]);
        assert_ne!(*one.id().as_bytes(), nothing);
    }

    #[test]
    fn a_vote_is_no_block_and_no_statement() {
        let genesis = genesis(4);
        let id = BlockId::from_bytes([1; 32]);
        let vote = SignedVote::sign(&witness(0), genesis.ledger(), 5, id).expect("signed");
        let open = vote.open(&genesis).expect("good");
        assert_eq!(
            (open.voter, open.epoch, open.block),
            (witness(0).node_id(), 5, id)
        );

        let as_block = SignedBlock(vote.0.clone());
        assert!(OpenBlock::open(&as_block, &genesis).is_err());
        assert!(SignedHead(vote.0).open(&genesis).is_err());

        let stranger = SignedVote::sign(&witness(9), genesis.ledger(), 5, id).expect("signed");
        let error = stranger.open(&genesis).expect_err("no witness");
        assert_eq!(error.code, NamesCode::NotAWitness);
        let elsewhere = LedgerId::from_bytes([1; 32]);
        let elsewhere = SignedVote::sign(&witness(0), elsewhere, 5, id).expect("signed");
        let error = elsewhere.open(&genesis).expect_err("another ledger");
        assert_eq!(error.code, NamesCode::VoteInvalid);
    }

    #[test]
    fn a_certificate_needs_votes_of_different_witnesses_for_this_block() {
        let genesis = genesis(4);
        let number = leader(&genesis, 5);
        let content = block(&genesis, 5);
        let signed = SignedBlock::sign(&witness(number), &content).expect("signed");
        let vote = |offset: u8, epoch: u64, id: BlockId| {
            let secret = witness((number + offset) % 4);
            SignedVote::sign(&secret, genesis.ledger(), epoch, id).expect("signed")
        };
        let id = signed.id();
        let open = |votes: Vec<SignedVote>| {
            let block = signed.clone();
            CertifiedBlock { block, votes }.open(&genesis).map(|_| ())
        };
        assert_eq!(open(vec![vote(1, 5, id), vote(2, 5, id)]), Ok(()));
        assert_eq!(
            open(vec![vote(1, 5, id), vote(2, 5, id), vote(3, 5, id)]),
            Ok(())
        );
        for votes in [
            Vec::new(),
            vec![vote(1, 5, id)],
            // The same witness twice, and the proposer a second time.
            vec![vote(1, 5, id), vote(1, 5, id)],
            vec![vote(1, 5, id), vote(0, 5, id)],
            vec![vote(1, 5, id), vote(2, 6, id)],
            vec![vote(1, 5, id), vote(2, 5, BlockId::from_bytes([1; 32]))],
        ] {
            let error = open(votes).expect_err("not certified");
            assert_eq!(error.code, NamesCode::BlockUncertified);
        }
    }
}
