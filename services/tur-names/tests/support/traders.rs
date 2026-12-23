// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Six people who do things with three names, all through one follower, and
//! the check of what came of it.
//!
//! What they do is chosen by chance and by what the follower knows, which is
//! often old. So many of their operations are void when they arrive. The check
//! executes the final blocks again, one by one, without the chain of any node.

use std::collections::{BTreeMap, BTreeSet};

use tur_names::block::CertifiedBlock;
use tur_names::op::{Recovery, TargetChoice};
use tur_names::record::{Change, NameRecord};
use tur_names::{Action, OpId, OwnerSecret, OwnerSpec, SignedOperation, State};
use tur_network::NodeId;

use super::{Network, announcement, content, name, owner, registration, shows, single};

/// The names. The first is mostly traded, and the last mostly recovered.
pub const NAMES: [&str; 3] = ["trade.tur", "both.tur", "recover.tur"];

/// The numbers of the people begin here.
const FIRST: u8 = 101;

/// How many people there are.
const PEOPLE: u8 = 6;

/// The key that recovers every name.
const RECOVERY: u8 = 120;

/// The two answers to an offer that race with each other.
struct Race {
    subject: &'static str,
    accept: OpId,
    cancel: OpId,
}

/// What the follower said about a name once.
struct Report {
    subject: &'static str,
    height: u64,
    owner: Option<(OwnerSpec, u64)>,
}

/// The people.
pub struct Traders {
    follower: NodeId,
    /// What was submitted and is not decided, as a daemon keeps it.
    kept: Vec<SignedOperation>,
    begun: BTreeSet<&'static str>,
    /// How many names two people announced.
    contested: usize,
    races: BTreeMap<OpId, Race>,
    reports: Vec<Report>,
}

/// What became final, by the word of the operation, and how many names were
/// contested.
#[derive(Debug, Default)]
pub struct Tally {
    pub words: BTreeMap<&'static str, usize>,
    pub contested: usize,
}

impl Tally {
    /// Takes in the numbers of another schedule.
    pub fn add(&mut self, other: Tally) {
        for (word, count) in other.words {
            *self.words.entry(word).or_default() += count;
        }
        self.contested += other.contested;
    }
}

fn person(network: &mut Network) -> u8 {
    FIRST + network.random(u64::from(PEOPLE)) as u8
}

/// The person with this one key.
fn number_of(spec: &OwnerSpec) -> u8 {
    (FIRST..FIRST + PEOPLE)
        .find(|&number| single(number) == *spec)
        .expect("one of the people")
}

/// Somebody else.
fn next(number: u8) -> u8 {
    FIRST + (number - FIRST + 1) % PEOPLE
}

impl Traders {
    /// The people who use this follower.
    pub fn new(follower: NodeId) -> Traders {
        Traders {
            follower,
            kept: Vec::new(),
            begun: BTreeSet::new(),
            contested: 0,
            races: BTreeMap::new(),
            reports: Vec::new(),
        }
    }

    /// One round: they look at the names, and for some of them do something.
    pub fn act(&mut self, network: &mut Network) {
        self.submit_again(network);
        for subject in NAMES {
            if !network.is_up(self.follower) {
                return;
            }
            let answer = network.follower(self.follower).record(&name(subject));
            let height = answer.height;
            let record = answer.value.cloned();
            self.reports.push(Report {
                subject,
                height,
                owner: record
                    .as_ref()
                    .map(|record| (record.owner.clone(), record.epoch)),
            });
            let idle = network.random(2) == 0;
            match record {
                Some(_) if idle => {}
                Some(record) => self.change(network, subject, &record),
                None => self.begin(network, subject),
            }
        }
    }

    /// Submits what is not decided once more. The follower forgets it when it
    /// crashes.
    pub fn submit_again(&mut self, network: &mut Network) {
        let follower = self.follower;
        self.kept
            .retain(|operation| network.outcome(follower, operation.id()).is_none());
        for operation in &self.kept {
            network.submit(follower, operation.clone());
        }
    }

    fn ask(
        &mut self,
        network: &mut Network,
        subject: &str,
        action: Action,
        signers: &[&OwnerSecret],
    ) -> OpId {
        // It may have crashed just now, and then nobody can sign with it.
        network.restart(self.follower);
        let operation = network.sign_on(self.follower, subject, action, signers);
        self.kept.push(operation.clone());
        network.submit(self.follower, operation)
    }

    /// Announces and registers a name, for one person or for two.
    fn begin(&mut self, network: &mut Network, subject: &'static str) {
        if !self.begun.insert(subject) {
            return;
        }
        let first = person(network);
        let mut people = vec![first];
        if network.random(2) == 0 {
            people.push(next(first));
            self.contested += 1;
        }
        for number in people {
            let secret = owner(number);
            let action = announcement(&network.genesis, subject, &single(number));
            self.ask(network, subject, action, &[&secret]);
            // The follower keeps it back until the announcement is old enough.
            let action = registration(single(number), Some(shows(number)));
            self.ask(network, subject, action, &[&secret]);
        }
    }

    fn change(&mut self, network: &mut Network, subject: &'static str, record: &NameRecord) {
        let present = number_of(&record.owner);
        let secret = owner(present);
        if let Some(offer) = &record.pending_transfer {
            if !self.races.contains_key(&offer.id) {
                self.race(network, subject, offer.id, present, number_of(&offer.to));
            }
            return;
        }
        if let Some(pending) = &record.pending_recovery {
            let recovery = pending.id;
            if network.now() >= pending.ready_at {
                let action = Action::RecoveryFinish { recovery };
                self.ask(network, subject, action, &[&owner(RECOVERY)]);
            } else if network.random(6) == 0 {
                let action = Action::RecoveryCancel { recovery };
                self.ask(network, subject, action, &[&secret]);
            }
            return;
        }
        let mut other = person(network);
        if other == present {
            other = next(present);
        }
        let choice = if subject == NAMES[2] {
            3 + network.random(5)
        } else {
            network.random(6)
        };
        match choice {
            0 | 1 => {
                let target = Some(shows(other));
                self.ask(network, subject, Action::SetTarget { target }, &[&secret]);
            }
            2 | 3 => {
                let action = Action::TransferStart {
                    to: single(other),
                    keep_target: true,
                    expires_at: network.now() + super::DAY_MS,
                    note_hash: None,
                };
                self.ask(network, subject, action, &[&secret]);
            }
            4 => {
                let new_owner = single(other);
                let action = Action::RotateOwner { new_owner };
                self.ask(network, subject, action, &[&secret, &owner(other)]);
            }
            _ if record.recovery.is_none() => {
                let delay_ms = network.genesis.body().min_recovery_delay_ms;
                let recovery = Some(Recovery::new(single(RECOVERY), delay_ms));
                let action = Action::SetRecovery { recovery };
                self.ask(network, subject, action, &[&secret]);
            }
            _ => {
                let new_owner = single(other);
                let action = Action::RecoveryStart { new_owner };
                self.ask(network, subject, action, &[&owner(RECOVERY), &owner(other)]);
            }
        }
    }

    /// The recipient accepts and the owner cancels, at the same moment and in
    /// some order.
    fn race(
        &mut self,
        network: &mut Network,
        subject: &'static str,
        transfer: OpId,
        from: u8,
        to: u8,
    ) {
        let accept = Action::TransferAccept {
            transfer,
            target: TargetChoice::Keep,
        };
        let cancel = Action::TransferCancel { transfer };
        let (giver, taker) = (owner(from), owner(to));
        let (accept, cancel) = if network.random(2) == 0 {
            let accept = self.ask(network, subject, accept, &[&taker]);
            (accept, self.ask(network, subject, cancel, &[&giver]))
        } else {
            let cancel = self.ask(network, subject, cancel, &[&giver]);
            (self.ask(network, subject, accept, &[&taker]), cancel)
        };
        let race = Race {
            subject,
            accept,
            cancel,
        };
        self.races.insert(transfer, race);
    }

    /// Whether it is known what became of every race.
    pub fn is_decided(&self, network: &Network) -> bool {
        let known = |id: OpId| network.outcome(self.follower, id).is_some();
        self.races
            .values()
            .all(|race| known(race.accept) && known(race.cancel))
    }

    /// Checks everything that was done against the final blocks of a network
    /// that is quiet. Every honest node has the same ones.
    pub fn check(self, network: &Network) -> Tally {
        let chain = network.follower(self.follower).chain();
        let (heights, words) = replay(network, chain.finals());
        let state = heights.last().expect("the beginning");
        assert_eq!(state.hash(), chain.final_state_hash());

        // Whoever owned a name in some epoch owned it for all of that epoch.
        let mut owners: BTreeMap<(&str, u64), OwnerSpec> = BTreeMap::new();
        for subject in NAMES {
            let mut last = 0;
            for state in &heights {
                let Some((owner, epoch)) = owner_in(state, subject) else {
                    assert_eq!(last, 0, "{subject} is gone");
                    continue;
                };
                assert!(epoch >= last, "{subject} went back");
                last = epoch;
                let known = owners.entry((subject, epoch)).or_insert(owner.clone());
                assert_eq!(*known, owner, "two owners of {subject} in epoch {epoch}");
            }
        }

        // The follower never said anything that was not so at that height.
        for report in &self.reports {
            let state = &heights[report.height as usize];
            let owner = owner_in(state, report.subject);
            assert_eq!(
                report.owner, owner,
                "{} at {}",
                report.subject, report.height
            );
        }

        for (transfer, race) in &self.races {
            self.check_race(network, state, *transfer, race);
        }
        for subject in NAMES {
            let history = state.history(&name(subject)).unwrap_or_default();
            let begun = |change: &Change| matches!(change, Change::Registered { .. });
            let count = history.iter().filter(|entry| begun(&entry.change)).count();
            assert!(count <= 1, "{subject} was registered {count} times");
        }
        let mut tally = Tally {
            words: BTreeMap::new(),
            contested: self.contested,
        };
        for word in words {
            *tally.words.entry(word).or_default() += 1;
        }
        tally
    }

    /// Exactly one thing ended an offer: the acceptance, the cancellation, or
    /// a recovery of the name. The follower said the same.
    fn check_race(&self, network: &Network, state: &State, id: OpId, race: &Race) {
        let history = state.history(&name(race.subject)).expect("it was offered");
        let (mut accepted, mut cancelled, mut recovered) = (0, 0, 0);
        for entry in history {
            match &entry.change {
                Change::Transferred { transfer, .. } if transfer.id == id => accepted += 1,
                Change::TransferCancelled { transfer } if *transfer == id => cancelled += 1,
                Change::Recovered {
                    transfer_removed: Some(transfer),
                    ..
                } if *transfer == id => recovered += 1,
                _ => {}
            }
        }
        let ends = (accepted, cancelled, recovered);
        assert_eq!(accepted + cancelled + recovered, 1, "{id}: {ends:?}");
        assert_eq!(network.is_final(self.follower, race.accept), accepted == 1);
        assert_eq!(network.is_final(self.follower, race.cancel), cancelled == 1);
    }
}

fn owner_in(state: &State, subject: &str) -> Option<(OwnerSpec, u64)> {
    let record = state.record(&name(subject))?;
    Some((record.owner.clone(), record.epoch))
}

/// The state after every height, beginning with nothing, and the words of all
/// operations.
fn replay(network: &Network, finals: &[CertifiedBlock]) -> (Vec<State>, Vec<&'static str>) {
    let mut state = State::new(&network.genesis);
    let mut heights = vec![state.clone()];
    let mut words = Vec::new();
    for certified in finals {
        let block = content(&certified.block).expect("a block");
        assert_eq!(block.height as usize, heights.len());
        let at = network.genesis.time_of(block.epoch);
        for operation in &block.ops {
            let verified = operation.verify().expect("good signatures");
            state
                .apply(&verified, at, block.height)
                .expect("valid in a final block");
            words.push(verified.operation().action.word());
        }
        assert_eq!(block.state, state.hash());
        heights.push(state.clone());
    }
    (heights, words)
}
