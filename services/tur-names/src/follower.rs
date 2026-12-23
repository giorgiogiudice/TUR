// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! A follower: it fetches the ledger from witnesses, verifies all of it and
//! answers questions about names.
//!
//! It trusts no witness. A block counts only with the votes of two thirds of
//! the witnesses, each with a good signature; it is final only by the rule of
//! three consecutive epochs, applied here; and every operation is applied
//! again and the state hash compared. A witness can therefore keep things from
//! a follower, but it cannot make it believe anything that is not so.
//!
//! # Up to date or not
//!
//! What a follower knows was true at some time. Whether it still is, the
//! blocks alone do not say: a ledger where nothing happens has no new blocks,
//! and a witness that hides them looks the same. So every answer comes with a
//! [`Standing`]:
//!
//! * [`Standing::Current`]: two thirds of the witnesses said lately, with
//!   their signatures, that they have no final block beyond the last one here,
//!   and that theirs is one of these.
//! * [`Standing::Behind`]: more witnesses than can be dishonest say that there
//!   is more.
//! * [`Standing::Unconfirmed`]: neither. The answer may be old.
//!
//! It also comes with [`Follower::verified_as_of`]: the last time for which two
//! thirds of the witnesses confirmed what is here. Somebody who is cut off sees
//! that this time stands still.
//!
//! "Current" is not a proof that nothing newer is final anywhere at this
//! moment. A block becomes final when enough votes exist, which is a moment
//! before the witnesses have seen all of them.
//!
//! # The clock
//!
//! A block from a later time than this computer's clock allows is reported and
//! not used until its time comes ([`FUTURE_EPOCHS`]). Deadlines are counted in
//! the time of the ledger, and this keeps that time from running ahead.
//!
//! # Registering a name
//!
//! Whoever sees a registration knows the name. If the announcement is not yet
//! on the ledger for long enough, a witness can announce the same name and be
//! first. So a follower keeps a registration to itself until its announcement
//! is final and old enough, and sends it then ([`Tracked::is_held`]). Both can
//! be submitted at once. This is a rule for clients: the ledger cannot see
//! whether somebody was too early.
//!
//! What is held is **not stored** here. [`Follower::held`] lists it, so that the
//! surrounding program can keep it on its disk and submit it again after a
//! restart. It contains the salt, so it is as secret as the name.
//!
//! # What the surrounding program does
//!
//! What [`crate::witness`] says about time, order and storing holds here as
//! well. A follower needs no key.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use tur_network::NodeId;

use crate::block::{Genesis, Head, SignedHead};
use crate::chain::{Chain, Conflict, FinalBlock};
use crate::codes::{NamesCode, NamesError};
use crate::ids::{BlockId, OpId};
use crate::name::Name;
use crate::op::{Action as Change, SignedOperation, Target, VerifiedOperation};
use crate::owner::OwnerKey;
use crate::record::{HistoryEntry, Life, NameRecord};
use crate::snapshot::Snapshot;
use crate::state::{Below, State, Verdict};
use crate::wire::Message;
use crate::witness::{Saved, Stored};

/// How many epochs old a statement of a witness may be to count.
pub const FRESH_EPOCHS: u64 = 10;

/// How many epochs a block may be ahead of the clock of this computer.
pub const FUTURE_EPOCHS: u64 = 2;

/// After how many epochs an operation that is not final is sent again.
pub const RESEND_EPOCHS: u64 = 4;

/// The most operations that are tracked at once.
pub const MAX_TRACKED: usize = 256;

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
    /// The person wants an operation recorded.
    Submit(SignedOperation),
}

/// Something to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Send a message to a witness.
    Send {
        /// The witness.
        to: NodeId,
        /// The message.
        message: Message,
    },
    /// Write to the disk.
    Persist(Stored),
    /// Tell the person or the log.
    Notify(Notice),
}

/// What became of an operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// It is in the final block of this height.
    Final(u64),
    /// It can never be applied. This follows from final blocks, not from what
    /// a witness said.
    Refused(NamesError),
}

/// Something worth telling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// A block became final.
    Final(FinalBlock),
    /// It is decided what became of an operation that was submitted here.
    Decided {
        /// The operation.
        operation: OpId,
        /// What became of it.
        outcome: Outcome,
    },
    /// A witness sent something that is not usable or not true.
    Rejected {
        /// The witness.
        from: NodeId,
        /// Why.
        error: NamesError,
    },
    /// Two final blocks contradict each other. The follower stopped.
    Halted(Box<Conflict>),
}

/// How sure it is that nothing newer is missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// Two thirds of the witnesses confirmed the last final block.
    Current {
        /// The time of the oldest of these statements, in Unix milliseconds.
        as_of: u64,
    },
    /// At least one honest witness has more final blocks.
    Behind {
        /// The number of final blocks that are missing, at least.
        blocks: u64,
    },
    /// Too few witnesses said anything lately.
    Unconfirmed,
}

impl Standing {
    /// The code for it, or `None` if everything is well.
    pub fn code(self) -> Option<NamesCode> {
        match self {
            Standing::Current { .. } => None,
            Standing::Behind { .. } => Some(NamesCode::Behind),
            Standing::Unconfirmed => Some(NamesCode::Unconfirmed),
        }
    }
}

/// An answer, and what it is worth.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer<T> {
    /// The answer, true after the last final block that is known here.
    pub value: T,
    /// The height of that block.
    pub height: u64,
    /// Its time, in Unix milliseconds.
    pub at: u64,
    /// The time for which it is confirmed ([`Follower::verified_as_of`]).
    pub verified_as_of: Option<u64>,
    /// Whether something newer may be missing.
    pub standing: Standing,
}

/// The state of an operation that was submitted here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tracked {
    operation: SignedOperation,
    verified: VerifiedOperation,
    sent: u64,
    held: bool,
    /// The last thing a witness said about it. A hint, not a fact.
    pub witness_said: Option<NamesCode>,
}

impl Tracked {
    /// Whether it was not sent to anybody yet, because it is a registration
    /// whose announcement is not final or not old enough.
    pub fn is_held(&self) -> bool {
        self.held
    }
}

/// A follower of a ledger.
#[derive(Debug)]
pub struct Follower {
    chain: Chain,
    /// The witnesses it can reach.
    sources: Vec<NodeId>,
    /// What each witness said last.
    heads: BTreeMap<NodeId, Head>,
    /// The last time for which each witness confirmed what is here.
    confirmed: BTreeMap<NodeId, u64>,
    tracked: BTreeMap<OpId, Tracked>,
    epoch: u64,
    stored: BTreeSet<BlockId>,
    told: bool,
}

impl Follower {
    /// A follower that begins, or goes on with what it stored.
    ///
    /// `sources` are the witnesses it asks. The more there are, the harder it
    /// is to keep something from it; with fewer than two thirds of all
    /// witnesses it never knows that it is up to date.
    ///
    /// # Errors
    ///
    /// [`NamesCode::NotAWitness`] if a source is not in the genesis document;
    /// those of [`Chain::restore`].
    pub fn new(
        genesis: Arc<Genesis>,
        sources: Vec<NodeId>,
        saved: &Saved,
    ) -> Result<Follower, NamesError> {
        if let Some(stranger) = sources.iter().find(|node| !genesis.is_witness(node)) {
            return Err(NamesError::new(
                NamesCode::NotAWitness,
                format!("{stranger} is not in the genesis document"),
            ));
        }
        let chain = Chain::restore(genesis, &saved.finals, &saved.open)?;
        let stored = chain.firm().clone();
        Ok(Follower {
            chain,
            sources,
            heads: BTreeMap::new(),
            confirmed: BTreeMap::new(),
            tracked: BTreeMap::new(),
            epoch: 0,
            stored,
            told: false,
        })
    }

    /// The blocks it has verified.
    pub fn chain(&self) -> &Chain {
        &self.chain
    }

    /// The operations that are not decided yet.
    pub fn tracked(&self) -> &BTreeMap<OpId, Tracked> {
        &self.tracked
    }

    /// The registrations that wait for their announcement and were sent to
    /// nobody yet, in the order of their identifiers.
    ///
    /// Nothing here stores them. Whoever wants to keep them over a restart
    /// writes this list down whenever [`Event::Submit`] or [`Event::Tick`] was
    /// handled, and submits them again with [`Event::Submit`] afterwards.
    pub fn held(&self) -> Vec<&SignedOperation> {
        self.tracked
            .values()
            .filter(|tracked| tracked.held)
            .map(|tracked| &tracked.operation)
            .collect()
    }

    /// Takes in an event and says what is to be done. `now_ms` is the time in
    /// Unix milliseconds.
    pub fn handle(&mut self, event: Event, now_ms: u64) -> Vec<Action> {
        let mut actions: Vec<Action> = Vec::new();
        if self.chain.conflict().is_some() {
            return actions;
        }
        let epoch = self.chain.genesis().epoch_at(now_ms);
        let begins = epoch > self.epoch;
        if begins {
            self.epoch = epoch;
        }
        self.chain
            .set_horizon(self.epoch.saturating_add(FUTURE_EPOCHS));
        match event {
            Event::Tick => {}
            Event::Received { from, message } => self.receive(from, message, &mut actions),
            Event::Submit(operation) => self.submit(operation, &mut actions),
        }
        if begins {
            self.poll(&mut actions);
        }
        self.settle(&mut actions);
        self.confirm();
        actions
    }

    /// Once in an epoch: asks every source for what is new, and sends again
    /// what was not recorded.
    fn poll(&mut self, actions: &mut Vec<Action>) {
        for source in &self.sources {
            actions.push(self.question(*source));
        }
        let epoch = self.epoch;
        let now = self.chain.genesis().time_of(epoch);
        let state = self.chain.final_state();
        for tracked in self.tracked.values_mut() {
            let in_time = now <= tracked.verified.operation().valid_until;
            let due = if tracked.held {
                may_be_seen(state, &tracked.verified, now)
            } else {
                epoch >= tracked.sent.saturating_add(RESEND_EPOCHS)
            };
            if in_time && due {
                tracked.held = false;
                tracked.sent = epoch;
                for source in &self.sources {
                    actions.push(Action::Send {
                        to: *source,
                        message: Message::Submit {
                            operation: tracked.operation.clone(),
                        },
                    });
                }
            }
        }
    }

    fn question(&self, to: NodeId) -> Action {
        Action::Send {
            to,
            message: Message::GetBlocks {
                after: self.chain.final_height(),
                tip: self.chain.tip().0,
            },
        }
    }

    fn receive(&mut self, from: NodeId, message: Message, actions: &mut Vec<Action>) {
        let result = match message {
            Message::Blocks { blocks, more } => {
                let mut new = false;
                let mut result = Ok(());
                for certified in &blocks {
                    match self.chain.add_certified(certified) {
                        Ok(added) => new |= added,
                        Err(error) => {
                            result = Err(error);
                            break;
                        }
                    }
                }
                if new && more {
                    // What just came has to count before the next question.
                    self.settle(actions);
                    actions.push(self.question(from));
                }
                result
            }
            Message::Head { head } => self.said(from, &head),
            Message::SubmitResult { operation, refused } => {
                if let Some(tracked) = self.tracked.get_mut(&operation) {
                    tracked.witness_said = refused;
                }
                Ok(())
            }
            // Nobody asks a follower anything.
            Message::Proposal { .. }
            | Message::Vote { .. }
            | Message::GetBlocks { .. }
            | Message::Submit { .. } => Ok(()),
        };
        if let Err(error) = result {
            actions.push(Action::Notify(Notice::Rejected { from, error }));
        }
    }

    /// Takes in what a witness says about itself.
    fn said(&mut self, from: NodeId, head: &SignedHead) -> Result<(), NamesError> {
        let (witness, head) = head.open(self.chain.genesis())?;
        if witness != from {
            return Err(NamesError::new(
                NamesCode::MessageInvalid,
                "a statement of another witness",
            ));
        }
        // A statement for later would count longer than it is true.
        let epoch = self.chain.genesis().epoch_at(head.at);
        if epoch > self.epoch + 1 {
            return Err(NamesError::new(
                NamesCode::BlockFuture,
                format!("for epoch {epoch}, and it is {}", self.epoch),
            ));
        }
        let older = self
            .heads
            .get(&witness)
            .is_some_and(|known| known.at > head.at);
        if !older {
            self.heads.insert(witness, head);
        }
        Ok(())
    }

    fn submit(&mut self, operation: SignedOperation, actions: &mut Vec<Action>) {
        let id = operation.id();
        if self.tracked.contains_key(&id) {
            return;
        }
        let refused = |error: NamesError| {
            Action::Notify(Notice::Decided {
                operation: id,
                outcome: Outcome::Refused(error),
            })
        };
        let verified = match operation.verify() {
            Ok(verified) => verified,
            Err(error) => return actions.push(refused(error)),
        };
        if let Some(outcome) = self.outcome(&verified) {
            return actions.push(Action::Notify(Notice::Decided {
                operation: id,
                outcome,
            }));
        }
        if self.tracked.len() >= MAX_TRACKED {
            return actions.push(refused(NamesError::new(
                NamesCode::PendingFull,
                "too many operations are not decided",
            )));
        }
        let now = self.chain.genesis().time_of(self.epoch);
        let held = !may_be_seen(self.chain.final_state(), &verified, now);
        if !held {
            for source in &self.sources {
                actions.push(Action::Send {
                    to: *source,
                    message: Message::Submit {
                        operation: operation.clone(),
                    },
                });
            }
        }
        self.tracked.insert(
            id,
            Tracked {
                operation,
                verified,
                sent: self.epoch,
                held,
                witness_said: None,
            },
        );
    }

    /// What became of an operation, if the final blocks decide it.
    fn outcome(&self, operation: &VerifiedOperation) -> Option<Outcome> {
        let state = self.chain.final_state();
        let applied = match (&operation.operation().name, &operation.operation().action) {
            (Some(name), _) => state.applied_at(name, &operation.id()),
            // The commitment may be there by another operation. That is as
            // good, because the first one counts.
            (None, Change::RegisterCommit { commitment }) => {
                let by_itself = state.spent_at(&operation.id());
                by_itself.or_else(|| state.commitment(commitment).map(|one| one.height))
            }
            (None, _) => None,
        };
        if let Some(height) = applied {
            return Some(Outcome::Final(height));
        }
        match state.judge(operation, self.chain.final_time()) {
            Verdict::Never(error) => Some(Outcome::Refused(error)),
            Verdict::Valid | Verdict::NotYet(_) => None,
        }
    }

    /// Finds out what is final now, stores it and tells about it.
    fn settle(&mut self, actions: &mut Vec<Action>) {
        let before = self.chain.finals().len();
        let finals = match self.chain.settle() {
            Ok(finals) => finals,
            Err(_) => {
                if let Some(conflict) = self.chain.conflict()
                    && !self.told
                {
                    let notice = Notice::Halted(Box::new(conflict.clone()));
                    actions.push(Action::Notify(notice));
                    self.told = true;
                }
                return;
            }
        };
        if !finals.is_empty() {
            let new = self.chain.finals().iter().skip(before).cloned().collect();
            actions.push(Action::Persist(Stored::Final(new)));
        }
        if self.stored != *self.chain.firm() {
            self.stored = self.chain.firm().clone();
            actions.push(Action::Persist(Stored::Open(self.chain.open_blocks())));
        }
        if finals.is_empty() {
            return;
        }
        for block in finals {
            for &operation in &block.operations {
                if self.tracked.remove(&operation).is_some() {
                    let outcome = Outcome::Final(block.height);
                    actions.push(Action::Notify(Notice::Decided { operation, outcome }));
                }
            }
            actions.push(Action::Notify(Notice::Final(block)));
        }
        let decided: Vec<(OpId, Outcome)> = self
            .tracked
            .iter()
            .filter_map(|(id, tracked)| Some((*id, self.outcome(&tracked.verified)?)))
            .collect();
        for (operation, outcome) in decided {
            self.tracked.remove(&operation);
            actions.push(Action::Notify(Notice::Decided { operation, outcome }));
        }
    }

    /// Notes which witnesses confirm what is here: those whose last final
    /// block is one of the final blocks here.
    fn confirm(&mut self) {
        for (witness, head) in &self.heads {
            if self.chain.final_at(head.final_height) == Some(head.final_block) {
                let at = self.confirmed.entry(*witness).or_insert(head.at);
                *at = head.at.max(*at);
            }
        }
    }

    // ----- Questions ----------------------------------------------------

    /// The last time, in Unix milliseconds and by the clocks of the
    /// witnesses, for which at least two thirds of them confirmed that they had
    /// no final block that is not here. `None` if that never happened since the
    /// follower was started.
    pub fn verified_as_of(&self) -> Option<u64> {
        let mut times: Vec<u64> = self.confirmed.values().copied().collect();
        times.sort_unstable();
        times.reverse();
        // The newest two thirds are enough, and the oldest of them counts.
        times.get(self.chain.genesis().quorum() - 1).copied()
    }

    /// How sure it is that nothing newer is missing.
    pub fn standing(&self) -> Standing {
        let genesis = self.chain.genesis();
        let here = self.chain.final_height();
        let oldest = self.epoch.saturating_sub(FRESH_EPOCHS);
        // Sorted from the highest: so many may lie, and the next one is honest
        // or not higher than an honest one.
        let mut heights: Vec<u64> = self
            .heads
            .values()
            .filter(|head| genesis.epoch_at(head.at) >= oldest)
            .map(|head| head.final_height)
            .collect();
        heights.sort_unstable();
        heights.reverse();
        if let Some(&height) = heights.get(genesis.tolerated())
            && height > here
        {
            return Standing::Behind {
                blocks: height - here,
            };
        }
        match self.verified_as_of() {
            Some(as_of) if genesis.epoch_at(as_of) >= oldest => Standing::Current { as_of },
            _ => Standing::Unconfirmed,
        }
    }

    fn answer<T>(&self, value: T) -> Answer<T> {
        Answer {
            value,
            height: self.chain.final_height(),
            at: self.chain.final_time(),
            verified_as_of: self.verified_as_of(),
            standing: self.standing(),
        }
    }

    /// The time by which lifetimes are judged: the clock of this computer, but
    /// not before the last final block. A ledger where nothing happens has no
    /// new blocks, and its names expire nevertheless.
    fn now(&self) -> u64 {
        let clock = self.chain.genesis().time_of(self.epoch);
        clock.max(self.chain.final_time())
    }

    /// What a name shows. `None` if the name is not registered, shows no site
    /// or has expired ([`Follower::life`]).
    pub fn resolve(&self, name: &Name) -> Answer<Option<Target>> {
        self.answer(self.chain.final_state().resolve(name, self.now()))
    }

    /// Whether the lifetime of a name is over. `None` if it does not exist.
    pub fn life(&self, name: &Name) -> Answer<Option<Life>> {
        self.answer(self.chain.final_state().life(name, self.now()))
    }

    /// The names of a key that can be renewed now, because their lifetime ends
    /// soon or is over.
    pub fn renewable_by(&self, key: &OwnerKey) -> Answer<Vec<&NameRecord>> {
        let state = self.chain.final_state();
        let now = self.now();
        let names = state
            .records()
            .filter(|record| record.owner.contains(key) && state.is_renewable(record, now))
            .collect();
        self.answer(names)
    }

    /// The record of a name.
    pub fn record(&self, name: &Name) -> Answer<Option<&NameRecord>> {
        self.answer(self.chain.final_state().record(name))
    }

    /// The names below a name: those that a transfer of it includes, and those
    /// that have an owner of their own. Whoever is offered a name looks here
    /// before accepting it.
    pub fn below(&self, name: &Name) -> Answer<Below<'_>> {
        self.answer(self.chain.final_state().below(name))
    }

    /// What happened to a name, oldest first. Empty if it never existed.
    pub fn history(&self, name: &Name) -> Answer<&[HistoryEntry]> {
        self.answer(self.chain.final_state().history(name).unwrap_or(&[]))
    }

    /// The names that are offered to a key and can still be accepted, by the
    /// time of the ledger and by this computer's clock.
    pub fn offers_to(&self, key: &OwnerKey, now_ms: u64) -> Answer<Vec<&NameRecord>> {
        let now = now_ms.max(self.chain.final_time());
        let state = self.chain.final_state();
        let names = state
            .records()
            .filter(|record| state.life(&record.name, now) == Some(Life::Active))
            .filter(|record| {
                record
                    .open_transfer(now)
                    .is_some_and(|transfer| transfer.to.contains(key))
            })
            .collect();
        self.answer(names)
    }

    /// The names of a key that somebody is recovering. If that is not the
    /// person's own doing, they have until `ready_at` to cancel it.
    pub fn recoveries_of(&self, key: &OwnerKey) -> Answer<Vec<&NameRecord>> {
        let names = self
            .chain
            .final_state()
            .records()
            .filter(|record| record.pending_recovery.is_some() && record.owner.contains(key))
            .collect();
        self.answer(names)
    }

    /// The names with a guarded change that waits, for which a key is one of the
    /// recovery keys or of the owner. If that change is not wanted, they can
    /// veto it until it takes effect.
    pub fn guarded_by(&self, key: &OwnerKey) -> Answer<Vec<&NameRecord>> {
        let concerns = |record: &NameRecord| {
            let keys = record.recovery.as_ref();
            record.owner.contains(key) || keys.is_some_and(|keys| keys.by.contains(key))
        };
        let names = self
            .chain
            .final_state()
            .records()
            .filter(|record| record.pending_guarded.is_some() && concerns(record))
            .collect();
        self.answer(names)
    }

    /// The verified state, to be written to a file.
    pub fn snapshot(&self) -> Snapshot {
        Snapshot::of(&self.chain)
    }
}

/// Whether an operation can be shown to a witness. A registration tells the
/// name, so it waits until its announcement is final and old enough: from then
/// on nobody can be first with an announcement of their own.
fn may_be_seen(state: &State, operation: &VerifiedOperation, now: u64) -> bool {
    let registers = matches!(operation.operation().action, Change::Register { .. });
    let ready_at = state.ready_at(operation, now);
    !registers || ready_at.is_some_and(|ready_at| now >= ready_at)
}

#[cfg(test)]
mod tests;
