// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! A witness: it proposes blocks when it is its turn, and votes for those of
//! others.
//!
//! # The rules
//!
//! The protocol is Streamlet; [`crate::chain`] has the rules of notarization
//! and finality. Time is cut into epochs, and every epoch has one leader.
//!
//! * **Propose.** When an epoch begins, its leader proposes one block that
//!   continues a longest notarized chain it knows. It does so only if it has
//!   a valid operation, or if there is an operation in the chain that is not
//!   final yet. So a ledger where nothing happens does not grow.
//! * **Vote.** A witness votes for the first proposal it sees from the leader
//!   of the current epoch, by its own clock, if the block is valid and
//!   continues one of the longest notarized chains the witness knows. If the
//!   parent, or votes for the parent, arrive later in the same epoch, it votes
//!   then.
//! * It votes **at most once in an epoch, for ever**, and a proposal is the
//!   vote of its proposer.
//!
//! # What has to survive a crash
//!
//! Two things, and both are on the disk before the vote leaves: the last epoch
//! with a vote, and how high the longest notarized chain was that the witness
//! knew. The second is as necessary as the first. The proof that two final
//! blocks never contradict each other rests on a witness never voting for a
//! block that continues a chain shorter than one it knew to be notarized. A
//! witness that forgot that chain in a crash could do just that. So after a
//! restart it neither votes nor proposes until it knows a chain that is at
//! least as high again.
//!
//! # A witness that lost its store
//!
//! If the store is gone, none of that helps, and an empty store looks the same
//! as that of a witness that never ran. So whoever starts a witness says which
//! it is ([`Store`]). With a new store the witness passes on, answers and says
//! how far it is, but it is **silent**: it neither votes nor proposes until
//! both of these are so.
//!
//! 1. **[`SILENT_EPOCHS`] epochs have passed since it began.** That is about the
//!    vote it may have given just before. By a clock that never goes back, one
//!    epoch would do. But the clock can have been ahead by one epoch before,
//!    since others take a vote that early, and it can be behind now. Others take
//!    a vote for up to [`KEEP_EPOCHS`] epochs after its time. So after two more
//!    than that, every epoch that it could have voted in before is one for which
//!    nobody takes a vote any more, or one for which it does not vote.
//! 2. **A quorum of *other* witnesses said after that how far they are, and it
//!    knows a notarized chain at least as high as each of theirs.** That is about
//!    the chain it knew. If a block is final because of its vote, a quorum voted
//!    for the block after that one, and each of them knew the final block to be
//!    notarized. Any quorum of others has at least a third of all witnesses in
//!    common with them, and fewer are dishonest. Its statement is from after the
//!    window, so it was made after that vote. If there are not as many others,
//!    all of them have to say so.
//!
//! The silence is part of [`VoteRecord`], so another restart does not end it.
//!
//! What this does **not** cover: a clock that is behind by more than
//! [`KEEP_EPOCHS`] epochs after the loss; a disk that brings back an *older*
//! store, which looks like a good one; a ledger with a single witness, which has
//! nobody to ask; and somebody who says that a store is not new although it is.
//!
//! What it costs: a new ledger begins only after the window, and with up to
//! five witnesses only when every one of them has been heard. A witness that lost
//! its store does not come back while too many others are away. With four, one
//! that is away is too many. Two of the three others would be enough if nobody
//! were dishonest, but a witness without a memory cannot know that.
//!
//! # What the surrounding program does
//!
//! * It proves who a message is from before it reports it.
//! * It reports an [`Event::Tick`] several times in each epoch.
//! * It carries out the actions **in the order they are given** and does not
//!   begin with a later one before a [`Action::Persist`] is on the disk. If a
//!   write fails it stops the witness. [`Stored`] says what that is good for.
//! * It limits how much a stranger may send. The witness has limits for what
//!   it keeps, not for how often it is asked.
//!
//! Operations that wait are not stored. After a restart they are gone, and
//! their followers send them again.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tur_network::{NodeId, NodeSecret};

use crate::block::{
    Block, CertifiedBlock, Genesis, Head, MAX_BLOCK_BYTES, OpenBlock, OpenVote, SignedBlock,
    SignedHead, SignedVote,
};
use crate::chain::{Chain, Conflict, FinalBlock, Placed};
use crate::codes::{NamesCode, NamesError};
use crate::ids::{BlockId, OpId};
use crate::op::{Action as Change, SignedOperation, VerifiedOperation};
use crate::state::{State, Verdict};
use crate::wire::Message;

/// The most operations that wait for a block.
pub const MAX_PENDING: usize = 1024;

/// The most operations that wait for the same name, among registrations and
/// among other operations that one key signed. Whoever fills this up does not
/// keep others from changing the name, or from stopping a thief.
pub const MAX_PENDING_PER_NAME: usize = 8;

/// How many epochs old proposals and votes are remembered.
pub const KEEP_EPOCHS: u64 = 64;

/// How many epochs a witness with a new store is silent at least. The
/// documentation of this module says why it is this number.
pub const SILENT_EPOCHS: u64 = KEEP_EPOCHS + 2;

/// Where the [`Saved`] that a witness begins with is from. Only the surrounding
/// program can know.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Store {
    /// There was no record of votes: the witness never ran, or what it stored is
    /// lost. Nobody can tell which, so it is silent for a while.
    New,
    /// It was read from the disk, with the record of votes that was written
    /// last.
    Restored,
}

/// What a witness must never forget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoteRecord {
    /// The last epoch in which it voted or proposed, or in which it will not
    /// do so because it began with a new store.
    pub epoch: u64,
    /// The height of the longest notarized chain it has known.
    pub notarized_height: u64,
    /// Whether it saw two final blocks that contradict each other. Then it
    /// does nothing any more.
    pub halted: bool,
    /// Whether it began with a new store ([`Store::New`]) and has not heard from
    /// enough others since. Then it neither votes nor proposes.
    #[serde(default)]
    pub silent: bool,
}

/// Something that has to be on the disk before the next action.
///
/// # The contract
///
/// Whatever is **after** an [`Action::Persist`] in a list of actions may begin
/// only when that is on the disk for good, so that it survives a loss of power.
/// All actions of one event are carried out before those of the next.
///
/// * **Allowed:** everything was stored, and then the program ended before some
///   or all of the messages left. The vote is lost, and nobody gets another one
///   for that epoch. Also allowed is that the program ended between two things
///   that were to be stored, because no message had left then.
/// * **Not allowed:** a message left, and something that was to be stored before
///   it is missing after the restart. Then the witness can vote twice in an
///   epoch, or for a chain that is too short, and nothing here can notice. If
///   the store is known to be lost, say so with [`Store::New`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stored {
    /// Blocks that became final. They are added to the ones before.
    Final(Vec<CertifiedBlock>),
    /// The notarized blocks that are not final. They replace the ones before.
    Open(Vec<CertifiedBlock>),
    /// The votes. It replaces the one before.
    Votes(VoteRecord),
}

/// Everything that was stored, as it is needed after a restart.
///
/// It has to be the result of **all** that was to be stored before the last
/// message that left ([`Stored`]), in that order. More is fine, less is not, and
/// neither is a copy from an earlier time.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Saved {
    /// The final blocks from height 1.
    pub finals: Vec<CertifiedBlock>,
    /// The notarized blocks after them.
    pub open: Vec<CertifiedBlock>,
    /// The votes. A follower has none.
    pub votes: VoteRecord,
}

impl Saved {
    /// Takes in one more thing that is to be stored.
    pub fn store(&mut self, stored: Stored) {
        match stored {
            Stored::Final(blocks) => self.finals.extend(blocks),
            Stored::Open(blocks) => self.open = blocks,
            Stored::Votes(votes) => self.votes = votes,
        }
    }
}

/// Something that happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Time passed.
    Tick,
    /// A message arrived.
    Received {
        /// The node it is from, which is proved.
        from: NodeId,
        /// The message.
        message: Message,
    },
    /// Somebody at this computer wants an operation recorded.
    Submitted(SignedOperation),
}

/// Something to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Send a message to one node.
    Send {
        /// The node.
        to: NodeId,
        /// The message.
        message: Message,
    },
    /// Send a message to every other witness.
    Broadcast {
        /// The message.
        message: Message,
    },
    /// Write to the disk, and wait until it is there.
    Persist(Stored),
    /// Tell the person or the log.
    Notify(Notice),
}

/// One of two statements that contradict each other.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Statement {
    /// A proposal, which is a vote for the block as well.
    Proposal {
        /// The block.
        block: SignedBlock,
    },
    /// A vote.
    Vote {
        /// The vote.
        vote: SignedVote,
    },
}

/// The proof that a witness stood for two blocks in one epoch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    /// The witness.
    pub witness: NodeId,
    /// The epoch.
    pub epoch: u64,
    /// What it signed first, as far as this computer saw.
    pub first: Statement,
    /// What it signed as well.
    pub second: Statement,
}

impl Evidence {
    /// The code for it: two blocks, or at least one vote.
    pub fn code(&self) -> NamesCode {
        match (&self.first, &self.second) {
            (Statement::Proposal { .. }, Statement::Proposal { .. }) => {
                NamesCode::BlockEquivocation
            }
            _ => NamesCode::VoteEquivocation,
        }
    }
}

/// Something worth telling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// A block became final.
    Final(FinalBlock),
    /// A witness broke the rules.
    Evidence(Box<Evidence>),
    /// Two final blocks contradict each other, and the witness stopped.
    Halted(Box<Conflict>),
    /// Something that was received is not usable.
    Rejected {
        /// The node it came from.
        from: NodeId,
        /// Why.
        error: NamesError,
    },
    /// An operation from this computer waits for a block.
    Accepted(OpId),
    /// An operation was refused or is not valid any more.
    Refused {
        /// The operation.
        operation: OpId,
        /// Why.
        error: NamesError,
    },
}

/// What is to be done after an event, sorted so that everything is stored
/// before anything is sent.
#[derive(Debug, Default)]
struct Outbox {
    finals: Vec<CertifiedBlock>,
    votes: bool,
    messages: Vec<Action>,
    notices: Vec<Notice>,
}

impl Outbox {
    fn send(&mut self, to: NodeId, message: Message) {
        self.messages.push(Action::Send { to, message });
    }

    fn broadcast(&mut self, message: Message) {
        self.messages.push(Action::Broadcast { message });
    }

    fn reject(&mut self, from: NodeId, error: NamesError) {
        self.notices.push(Notice::Rejected { from, error });
    }
}

/// An operation that waits for a block.
struct Waiting {
    arrived: u64,
    signed: SignedOperation,
    verified: VerifiedOperation,
}

/// The blocks a witness stood for in one epoch: two at most, since two are
/// proof enough.
type Said = Vec<(BlockId, Statement)>;

/// A witness of a ledger.
pub struct Witness {
    secret: NodeSecret,
    me: NodeId,
    chain: Chain,
    votes: VoteRecord,
    /// The highest epoch so far.
    epoch: u64,
    /// The time of the last event.
    now_ms: u64,
    /// The first proposal of each epoch.
    first: BTreeMap<u64, BlockId>,
    said: BTreeMap<(u64, NodeId), Said>,
    /// The votes that were taken in, by their hash, with their epoch. Each
    /// arrives several times, because everybody passes it on.
    seen: BTreeMap<[u8; 32], u64>,
    waiting: BTreeMap<OpId, Waiting>,
    arrivals: u64,
    /// When each node was last asked for blocks.
    asked: BTreeMap<NodeId, u64>,
    /// The notarized blocks that were stored last.
    stored: BTreeSet<BlockId>,
    /// Whether the silence of a new store has not begun yet. It begins with
    /// the first event, because that says what time it is.
    new_store: bool,
    /// While it is silent: the others that said in time how far they are, and
    /// are not further than what is known here.
    heard: BTreeSet<NodeId>,
}

impl Witness {
    /// A witness that begins, or goes on with what it stored. `store` says which
    /// of the two it is, as far as anybody can know. The documentation of this
    /// module says what follows from [`Store::New`].
    ///
    /// # Errors
    ///
    /// [`NamesCode::NotAWitness`] if the key is not in the genesis document;
    /// those of [`Chain::restore`].
    pub fn new(
        secret: NodeSecret,
        genesis: Arc<Genesis>,
        saved: &Saved,
        store: Store,
    ) -> Result<Witness, NamesError> {
        let me = secret.node_id();
        if !genesis.is_witness(&me) {
            return Err(NamesError::new(
                NamesCode::NotAWitness,
                format!("{me} is not in the genesis document"),
            ));
        }
        let chain = Chain::restore(genesis, &saved.finals, &saved.open)?;
        let stored = chain.firm().clone();
        let new_store = store == Store::New;
        let mut votes = saved.votes;
        votes.silent |= new_store;
        Ok(Witness {
            secret,
            me,
            chain,
            votes,
            epoch: 0,
            now_ms: 0,
            first: BTreeMap::new(),
            said: BTreeMap::new(),
            seen: BTreeMap::new(),
            waiting: BTreeMap::new(),
            arrivals: 0,
            asked: BTreeMap::new(),
            stored,
            new_store,
            heard: BTreeSet::new(),
        })
    }

    /// The node this witness is.
    pub fn id(&self) -> NodeId {
        self.me
    }

    /// The blocks it knows.
    pub fn chain(&self) -> &Chain {
        &self.chain
    }

    /// What it must not forget.
    pub fn votes(&self) -> VoteRecord {
        self.votes
    }

    /// How many operations wait for a block.
    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }

    /// Takes in an event and says what is to be done. `now_ms` is the time in
    /// Unix milliseconds.
    pub fn handle(&mut self, event: Event, now_ms: u64) -> Vec<Action> {
        if self.votes.halted {
            return Vec::new();
        }
        let mut out = Outbox::default();
        self.now_ms = now_ms;
        let epoch = self.chain.genesis().epoch_at(now_ms);
        let begins = epoch > self.epoch;
        if begins {
            self.epoch = epoch;
        }
        // A clock that was set back shows an epoch that is over. Nothing is
        // signed until it is past the highest one again.
        let current = epoch == self.epoch;
        if self.new_store {
            self.new_store = false;
            let last = epoch.saturating_add(SILENT_EPOCHS - 1);
            self.votes.epoch = self.votes.epoch.max(last);
            out.votes = true;
        }

        match event {
            Event::Tick => {}
            Event::Received { from, message } => self.receive(from, message, &mut out),
            Event::Submitted(operation) => {
                let id = operation.id();
                match self.admit(operation.clone()) {
                    Ok(new) => {
                        out.notices.push(Notice::Accepted(id));
                        if new {
                            out.broadcast(Message::Submit { operation });
                        }
                    }
                    Err(error) => out.notices.push(Notice::Refused {
                        operation: id,
                        error,
                    }),
                }
            }
        }
        self.settle(&mut out);
        self.end_silence(&mut out);
        if begins {
            self.begin_epoch(&mut out);
        }
        if current {
            self.vote(&mut out);
        }
        self.settle(&mut out);
        self.finish(out)
    }

    /// The actions in their order: what became final, what is notarized, what
    /// was voted, and only then the messages.
    fn finish(&mut self, mut out: Outbox) -> Vec<Action> {
        let height = self.chain.tip().1;
        if height > self.votes.notarized_height {
            self.votes.notarized_height = height;
            out.votes = true;
        }
        let mut actions: Vec<Action> = Vec::new();
        if !out.finals.is_empty() {
            actions.push(Action::Persist(Stored::Final(out.finals)));
        }
        // Before the votes: what is remembered of the height of a chain is no
        // use without the chain.
        if self.stored != *self.chain.firm() {
            self.stored = self.chain.firm().clone();
            actions.push(Action::Persist(Stored::Open(self.chain.open_blocks())));
        }
        if out.votes {
            actions.push(Action::Persist(Stored::Votes(self.votes)));
        }
        // A witness that found a contradiction says nothing more to others.
        if !self.votes.halted {
            actions.append(&mut out.messages);
        }
        actions.extend(out.notices.into_iter().map(Action::Notify));
        actions
    }

    /// Finds out what is final now.
    fn settle(&mut self, out: &mut Outbox) {
        let before = self.chain.finals().len();
        let finals = match self.chain.settle() {
            Ok(finals) => finals,
            Err(_) => {
                self.halt(out);
                return;
            }
        };
        if finals.is_empty() {
            return;
        }
        out.finals
            .extend(self.chain.finals().iter().skip(before).cloned());
        for block in finals {
            for operation in &block.operations {
                self.waiting.remove(operation);
            }
            out.notices.push(Notice::Final(block));
        }
        self.drop_invalid(out);
    }

    fn halt(&mut self, out: &mut Outbox) {
        if self.votes.halted {
            return;
        }
        self.votes.halted = true;
        out.votes = true;
        if let Some(conflict) = self.chain.conflict() {
            out.notices.push(Notice::Halted(Box::new(conflict.clone())));
        }
    }

    /// Ends the silence of a new store if the time is over and enough others
    /// have said how far they are.
    fn end_silence(&mut self, out: &mut Outbox) {
        let genesis = self.chain.genesis();
        let others = genesis.witnesses().len() - 1;
        let enough = self.heard.len() >= genesis.quorum().min(others);
        if self.votes.silent && enough && self.epoch > self.votes.epoch {
            self.votes.silent = false;
            out.votes = true;
        }
    }

    fn begin_epoch(&mut self, out: &mut Outbox) {
        let oldest = self.epoch.saturating_sub(KEEP_EPOCHS);
        self.first.retain(|&epoch, _| epoch >= oldest);
        self.said.retain(|&(epoch, _), _| epoch >= oldest);
        self.seen.retain(|_, epoch| *epoch >= oldest);
        self.chain.forget_before(oldest);
        self.drop_invalid(out);
        self.propose(out);
        if let Some(head) = self.head() {
            out.broadcast(Message::Head { head });
        }
    }

    /// Drops the operations that can never be applied after the last final
    /// block.
    fn drop_invalid(&mut self, out: &mut Outbox) {
        let at = self.chain.final_time();
        let state = self.chain.final_state();
        let mut dropped: Vec<(OpId, NamesError)> = Vec::new();
        for (id, waiting) in &self.waiting {
            if let Verdict::Never(error) = state.judge(&waiting.verified, at) {
                dropped.push((*id, error));
            }
        }
        for (operation, error) in dropped {
            self.waiting.remove(&operation);
            out.notices.push(Notice::Refused { operation, error });
        }
        // Out of time by the clock, so no later block can take it. Nothing is
        // said about it, because it may be in a block that is not final yet.
        let now = self.time();
        self.waiting
            .retain(|_, waiting| waiting.verified.operation().valid_until >= now);
    }

    /// The time of a block that is proposed now.
    fn time(&self) -> u64 {
        self.chain.genesis().time_of(self.epoch)
    }

    fn head(&self) -> Option<SignedHead> {
        let (tip, tip_height) = self.chain.tip();
        let head = Head {
            v: 1,
            ledger: self.chain.genesis().ledger(),
            at: self.now_ms,
            final_height: self.chain.final_height(),
            final_block: self.chain.final_id(),
            tip_height,
            tip,
        };
        SignedHead::sign(&self.secret, &head).ok()
    }

    // ----- Messages -----------------------------------------------------

    fn receive(&mut self, from: NodeId, message: Message, out: &mut Outbox) {
        let is_witness = self.chain.genesis().is_witness(&from);
        match message {
            Message::GetBlocks { after, tip } => self.answer(from, after, tip, out),
            Message::Submit { operation } => {
                let id = operation.id();
                let result = self.admit(operation.clone());
                // Everybody passes it on once, also what comes from a witness.
                // If one kept it, or gave it to one other only, it would
                // depend on that one when it gets into a block.
                if result == Ok(true) {
                    self.pass_on(from, Message::Submit { operation }, out);
                }
                if is_witness {
                    return;
                }
                let refused = result.err().map(|error| error.code);
                out.send(
                    from,
                    Message::SubmitResult {
                        operation: id,
                        refused,
                    },
                );
            }
            // Everything else is said among witnesses.
            Message::Proposal { block } if is_witness => self.proposal(from, block, out),
            Message::Vote { vote } if is_witness => self.received_vote(from, &vote, out),
            Message::Blocks { blocks, more } if is_witness => {
                self.blocks(from, &blocks, more, out);
            }
            Message::Head { head } if is_witness => self.other_head(from, &head, out),
            Message::SubmitResult { .. } => {}
            Message::Proposal { .. }
            | Message::Vote { .. }
            | Message::Blocks { .. }
            | Message::Head { .. } => out.reject(
                from,
                NamesError::new(NamesCode::NotAWitness, "only witnesses may send this"),
            ),
        }
    }

    fn answer(&self, to: NodeId, after: u64, tip: BlockId, out: &mut Outbox) {
        let same = tip == self.chain.tip().0 && after == self.chain.final_height();
        let (blocks, more) = if same {
            (Vec::new(), false)
        } else {
            self.chain.blocks_after(after)
        };
        out.send(to, Message::Blocks { blocks, more });
        if let Some(head) = self.head() {
            out.send(to, Message::Head { head });
        }
    }

    /// Whether what was signed for an epoch is worth looking at: not much in
    /// the future, and not long over.
    fn timely(&self, epoch: u64) -> Result<bool, NamesError> {
        if epoch > self.epoch + 1 {
            return Err(NamesError::new(
                NamesCode::BlockFuture,
                format!("for epoch {epoch}, and it is {}", self.epoch),
            ));
        }
        Ok(epoch >= self.epoch.saturating_sub(KEEP_EPOCHS))
    }

    fn proposal(&mut self, from: NodeId, signed: SignedBlock, out: &mut Outbox) {
        let id = signed.id();
        if self.chain.knows(&id) {
            return;
        }
        let open = match OpenBlock::open(&signed, self.chain.genesis()) {
            Ok(open) => open,
            Err(error) => return out.reject(from, error),
        };
        let (epoch, leader) = (open.block().epoch, open.block().proposer);
        match self.timely(epoch) {
            Ok(true) => {}
            Ok(false) => return,
            Err(error) => return out.reject(from, error),
        }
        let statement = Statement::Proposal {
            block: signed.clone(),
        };
        if !self.remember(epoch, leader, id, statement, out) {
            return;
        }
        // Even if it turns out to be invalid: there is no vote for another
        // one in this epoch then.
        self.first.entry(epoch).or_insert(id);
        match self.chain.add_block(open) {
            Ok(Placed::Known) => {}
            Ok(Placed::Attached) => self.pass_on(from, Message::Proposal { block: signed }, out),
            Ok(Placed::Orphan) => {
                self.pass_on(from, Message::Proposal { block: signed }, out);
                self.ask(from, out);
            }
            Err(error) => out.reject(from, error),
        }
    }

    fn received_vote(&mut self, from: NodeId, signed: &SignedVote, out: &mut Outbox) {
        let digest = signed.digest();
        if self.seen.contains_key(&digest) {
            return;
        }
        let vote = match signed.open(self.chain.genesis()) {
            Ok(vote) => vote,
            Err(error) => return out.reject(from, error),
        };
        match self.timely(vote.epoch) {
            Ok(true) => {}
            Ok(false) => return,
            Err(error) => return out.reject(from, error),
        }
        let statement = Statement::Vote {
            vote: signed.clone(),
        };
        if !self.remember(vote.epoch, vote.voter, vote.block, statement, out) {
            return;
        }
        self.seen.insert(digest, vote.epoch);
        match self.chain.add_vote(&vote) {
            Ok(true) => {
                let vote = signed.clone();
                self.pass_on(from, Message::Vote { vote }, out);
            }
            Ok(false) => {}
            Err(error) => out.reject(from, error),
        }
    }

    /// Notes for which block a witness stood in an epoch. Returns whether that
    /// is new and worth using: a witness stands for two blocks at most, and the
    /// second is reported.
    fn remember(
        &mut self,
        epoch: u64,
        witness: NodeId,
        block: BlockId,
        statement: Statement,
        out: &mut Outbox,
    ) -> bool {
        let said = self.said.entry((epoch, witness)).or_default();
        if said.iter().any(|(known, _)| *known == block) {
            // The proposal may come after a vote of the same witness for it.
            return matches!(statement, Statement::Proposal { .. });
        }
        if said.len() >= 2 {
            return false;
        }
        said.push((block, statement));
        if let [(_, first), (_, second)] = said.as_slice() {
            out.notices.push(Notice::Evidence(Box::new(Evidence {
                witness,
                epoch,
                first: first.clone(),
                second: second.clone(),
            })));
        }
        true
    }

    /// Sends something to every witness but the one it is from.
    fn pass_on(&self, from: NodeId, message: Message, out: &mut Outbox) {
        for witness in self.chain.genesis().witnesses() {
            if *witness != from && *witness != self.me {
                out.send(*witness, message.clone());
            }
        }
    }

    fn blocks(&mut self, from: NodeId, blocks: &[CertifiedBlock], more: bool, out: &mut Outbox) {
        let mut new = false;
        for certified in blocks {
            match self.chain.add_certified(certified) {
                Ok(added) => new |= added,
                Err(error) => {
                    out.reject(from, error);
                    break;
                }
            }
        }
        if new && more {
            self.asked.remove(&from);
            // What just came has to count before the next question.
            self.settle(out);
            self.ask(from, out);
        }
    }

    /// Another witness said how far it is. If it has something that is not here,
    /// it is asked.
    fn other_head(&mut self, from: NodeId, signed: &SignedHead, out: &mut Outbox) {
        match signed.open(self.chain.genesis()) {
            Ok((witness, head)) => {
                self.listen(witness, &head);
                let behind = head.final_height > self.chain.final_height();
                let height = self.chain.tip().1;
                if behind || (head.tip_height >= height && !self.chain.is_firm(&head.tip)) {
                    self.ask(from, out);
                }
            }
            Err(error) => out.reject(from, error),
        }
    }

    /// While this witness is silent: notes that another one said how far it is,
    /// if that was after the window and no notarized chain is missing here.
    fn listen(&mut self, witness: NodeId, head: &Head) {
        let after = self.chain.genesis().epoch_at(head.at) > self.votes.epoch;
        let known = self.chain.tip().1 >= head.tip_height;
        if self.votes.silent && after && known && witness != self.me {
            self.heard.insert(witness);
        }
    }

    /// Asks a witness for what is missing, once in an epoch.
    fn ask(&mut self, node: NodeId, out: &mut Outbox) {
        if node == self.me || self.asked.get(&node) == Some(&self.epoch) {
            return;
        }
        self.asked.insert(node, self.epoch);
        let after = self.chain.final_height();
        let tip = self.chain.tip().0;
        out.send(node, Message::GetBlocks { after, tip });
    }

    // ----- Operations ---------------------------------------------------

    /// Lets an operation wait for a block if it is valid now. Returns whether
    /// it is new. One that waits already is not verified again: with other
    /// signatures it is still the same operation.
    ///
    /// It waits until it is in a **final** block, or cannot be valid after one
    /// any more. A block that has it and is not final does not end that,
    /// because such a block can be given up.
    fn admit(&mut self, signed: SignedOperation) -> Result<bool, NamesError> {
        let id = signed.id();
        if self.waiting.contains_key(&id) {
            return Ok(false);
        }
        let verified = signed.verify()?;
        let at = self.time();
        let tip = self.chain.tip().0;
        let state = self
            .chain
            .state_after(&tip)
            .unwrap_or_else(|| self.chain.final_state());
        if let Err(error) = state.check(&verified, at) {
            // The longest chain is not final. If the operation is valid after
            // the last final block, it may yet be needed.
            self.chain
                .final_state()
                .check(&verified, at)
                .map_err(|_| error)?;
        }
        let same = self
            .waiting
            .values()
            .filter(|other| share_places(&other.verified, &verified))
            .count();
        if self.waiting.len() >= MAX_PENDING || same >= MAX_PENDING_PER_NAME {
            return Err(NamesError::new(
                NamesCode::PendingFull,
                format!("{} operations wait", self.waiting.len()),
            ));
        }
        self.arrivals += 1;
        let arrived = self.arrivals;
        self.waiting.insert(
            id,
            Waiting {
                arrived,
                signed,
                verified,
            },
        );
        Ok(true)
    }

    /// The operations for the next block after a state, first come first
    /// served, and the state after them.
    fn gather(&self, state: &State, at: u64, height: u64) -> (Vec<SignedOperation>, State) {
        let most = self.chain.genesis().body().max_ops as usize;
        let mut state = state.clone();
        let mut chosen: Vec<SignedOperation> = Vec::new();
        let mut bytes = 0usize;
        let mut queue: Vec<&Waiting> = self.waiting.values().collect();
        queue.sort_by_key(|waiting| waiting.arrived);
        for waiting in queue {
            if chosen.len() >= most {
                break;
            }
            // As it will be in the block, where its text is quoted once more.
            let size = serde_json::to_string(&waiting.signed).map_or(usize::MAX, |text| text.len());
            if bytes.saturating_add(size) > MAX_BLOCK_BYTES {
                continue;
            }
            if state.apply(&waiting.verified, at, height).is_ok() {
                bytes += size;
                chosen.push(waiting.signed.clone());
            }
        }
        (chosen, state)
    }

    // ----- Proposing and voting -----------------------------------------

    fn propose(&mut self, out: &mut Outbox) {
        let epoch = self.epoch;
        if self.votes.halted
            || self.votes.silent
            || self.votes.epoch >= epoch
            || self.chain.genesis().leader(epoch) != self.me
        {
            return;
        }
        let (tip, tip_height) = self.chain.tip();
        // A proposal is a vote, so what was forgotten counts here as well.
        if tip_height < self.votes.notarized_height {
            return;
        }
        let height = tip_height + 1;
        let Some(before) = self.chain.state_after(&tip) else {
            return;
        };
        let (ops, state) = self.gather(before, self.time(), height);
        if ops.is_empty() && !self.chain.needs_burial(&tip) {
            return;
        }
        let block = Block {
            v: 1,
            ledger: self.chain.genesis().ledger(),
            parent: tip,
            height,
            epoch,
            ops,
            state: state.hash(),
            proposer: self.me,
        };
        // It is treated like a block of anybody else: one that would be
        // refused, for example because the clock is behind, is not sent.
        let added = SignedBlock::sign(&self.secret, &block).and_then(|signed| {
            let open = OpenBlock::open(&signed, self.chain.genesis())?;
            self.chain.add_block(open)?;
            Ok(signed)
        });
        let signed = match added {
            Ok(signed) => signed,
            Err(error) => return out.reject(self.me, error),
        };
        let id = signed.id();
        self.votes.epoch = epoch;
        out.votes = true;
        self.first.entry(epoch).or_insert(id);
        let statement = Statement::Proposal {
            block: signed.clone(),
        };
        self.remember(epoch, self.me, id, statement, out);
        out.broadcast(Message::Proposal { block: signed });
    }

    /// Votes for the first proposal of the current epoch, if the rules allow
    /// it.
    fn vote(&mut self, out: &mut Outbox) {
        let epoch = self.epoch;
        if self.votes.halted || self.votes.silent || self.votes.epoch >= epoch {
            return;
        }
        let Some(&id) = self.first.get(&epoch) else {
            return;
        };
        // Not there: it was invalid, or its parent is missing.
        let Some(open) = self.chain.block(&id) else {
            return;
        };
        let (parent, height, leader) = (
            open.block().parent,
            open.block().height,
            open.block().proposer,
        );
        if !self.chain.is_firm(&parent) {
            // The leader knew enough votes for the parent.
            self.ask(leader, out);
            return;
        }
        if !self.chain.extends_longest(&id) || height <= self.votes.notarized_height {
            return;
        }
        let ledger = self.chain.genesis().ledger();
        let Ok(signed) = SignedVote::sign(&self.secret, ledger, epoch, id) else {
            return;
        };
        self.votes.epoch = epoch;
        out.votes = true;
        let vote = OpenVote {
            voter: self.me,
            epoch,
            block: id,
            signed: signed.clone(),
        };
        // The block is in the tree and has this epoch, so it is counted.
        let _ = self.chain.add_vote(&vote);
        let statement = Statement::Vote {
            vote: signed.clone(),
        };
        self.remember(epoch, self.me, id, statement, out);
        out.broadcast(Message::Vote { vote: signed });
    }
}

/// Whether two waiting operations count against each other in
/// [`MAX_PENDING_PER_NAME`]: both are for the same name, and both register it
/// or have a signer in common.
fn share_places(one: &VerifiedOperation, other: &VerifiedOperation) -> bool {
    // An announcement states no name.
    let name = &one.operation().name;
    if name.is_none() || *name != other.operation().name {
        return false;
    }
    let registers = |operation: &VerifiedOperation| {
        matches!(operation.operation().action, Change::Register { .. })
    };
    (registers(one) && registers(other))
        || one
            .signers()
            .iter()
            .any(|key| other.signers().contains(key))
}

impl std::fmt::Debug for Witness {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Witness")
            .field("id", &self.me)
            .field("epoch", &self.epoch)
            .field("final_height", &self.chain.final_height())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests;
