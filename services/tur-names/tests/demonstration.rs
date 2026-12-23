// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The demonstration of the owner's brief (section H): Alice owns
//! `mycompany.ai` and transfers it to Bob, on a ledger that four independent
//! witnesses run. Alice, Bob and Carol are followers and not witnesses.

mod support;

use support::{Behaviour, DAY_MS, EPOCH_MS, Network, node, noted, owner, shows, single};
use tur_names::codes::NamesCode;
use tur_names::follower::Standing;
use tur_names::op::{Permission, TargetChoice};
use tur_names::record::Change;
use tur_names::{Action, OpId, OwnerKey, OwnerSecret};
use tur_network::NodeId;

/// The name in the owner's brief. It is here for that reason only: `.ai` belongs
/// to the internet, and no real ledger should offer it.
const NAME: &str = "mycompany.ai";

/// The same under a suffix that never belongs to the internet (RFC 9476).
const SAFE_NAME: &str = "mycompany.tur.alt";

/// Every step is shown with both.
const NAMES: [&str; 2] = [NAME, SAFE_NAME];

/// What is wrong with the first witness in a demonstration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    /// Nothing.
    None,
    /// It says nothing at all.
    Silent,
    /// It makes two blocks when it leads, and votes for everything.
    Equivocates,
}

/// The steps, each with its own beginning.
const STEPS: [fn(&'static str, Fault) -> Story; 6] = [
    show_step_1_alice_owns_the_name,
    show_steps_2_and_3_bob_sees_the_offer_and_only_he_can_accept,
    show_steps_4_and_5_every_node_says_that_bob_is_the_owner,
    show_step_6_what_alice_and_her_administrator_sign_has_no_effect,
    show_steps_7_and_8_the_site_stays_until_bob_changes_it,
    show_step_9_everybody_reads_the_same_history,
];

/// The nodes and the keys of the people.
struct Story {
    name: &'static str,
    network: Network,
    alice: NodeId,
    bob: NodeId,
    carol: NodeId,
}

fn alice_key() -> OwnerSecret {
    owner(101)
}

fn bob_key() -> OwnerSecret {
    owner(102)
}

fn admin_key() -> OwnerSecret {
    owner(103)
}

fn target(number: u8) -> Action {
    Action::SetTarget {
        target: Some(shows(number)),
    }
}

impl Story {
    fn new(name: &'static str) -> Story {
        Story::begin(name, Fault::None)
    }

    /// With one witness that is not as it should be, from the beginning.
    fn begin(name: &'static str, fault: Fault) -> Story {
        let mut network = Network::new(4, 7);
        match fault {
            Fault::None => {}
            Fault::Silent => network.corrupt(node(1), Behaviour::Silent),
            Fault::Equivocates => network.corrupt(node(1), Behaviour::Equivocates),
        }
        let alice = network.add_follower(11);
        let bob = network.add_follower(12);
        let carol = network.add_follower(13);
        network.epochs(1);
        Story {
            name,
            network,
            alice,
            bob,
            carol,
        }
    }

    /// Step 1: Alice owns the name, and has an administrator.
    fn registered(name: &'static str) -> Story {
        Story::with(name, Fault::None)
    }

    /// The same with one witness that is not as it should be.
    fn with(name: &'static str, fault: Fault) -> Story {
        let mut story = Story::begin(name, fault);
        story.register();
        story
    }

    /// Waits until every follower is sure that it misses nothing.
    fn settle(&mut self) {
        let followers = self.followers();
        let sure = self.network.until(20, |network| {
            followers.iter().all(|id| {
                let standing = network.follower(*id).standing();
                matches!(standing, Standing::Current { .. })
            })
        });
        assert!(sure.is_some());
    }

    fn register(&mut self) {
        self.network.register(self.alice, self.name, 101, shows(1));
        self.by_alice(Action::SetAdmin {
            key: admin_key().key(),
            permissions: vec![Permission::Target],
            until: self.network.now() + DAY_MS,
        });
    }

    fn by_alice(&mut self, action: Action) -> OpId {
        self.network
            .done(self.alice, self.name, action, &[&alice_key()])
    }

    fn by_bob(&mut self, action: Action) -> OpId {
        self.network
            .done(self.bob, self.name, action, &[&bob_key()])
    }

    fn offer(&self, to: u8) -> Action {
        Action::TransferStart {
            to: single(to),
            keep_target: true,
            expires_at: self.network.now() + DAY_MS,
            note_hash: None,
        }
    }

    /// Steps 2 to 4: the offer and the acceptance. Returns both operations.
    fn transfer(&mut self) -> (OpId, OpId) {
        let start = self.by_alice(self.offer(102));
        let accept = self.by_bob(Action::TransferAccept {
            transfer: start,
            target: TargetChoice::Keep,
        });
        (start, accept)
    }

    /// Whether each honest witness has the proof that the first one made two
    /// blocks, and that it voted for two. Nobody has a proof against another.
    fn is_found_out(&self) -> bool {
        (2..=4).all(|number| {
            let evidence = self.network.evidence_at(node(number));
            assert!(evidence.iter().all(|found| found.witness == node(1)));
            [NamesCode::BlockEquivocation, NamesCode::VoteEquivocation]
                .iter()
                .all(|code| evidence.iter().any(|found| found.code() == *code))
        })
    }

    fn followers(&self) -> [NodeId; 3] {
        [self.alice, self.bob, self.carol]
    }

    fn assert_owner(&self, number: u8, epoch: u64) {
        for id in self.network.nodes() {
            let record = self.network.record(id, self.name);
            assert_eq!(record.owner, single(number));
            assert_eq!(record.epoch, epoch);
        }
        self.network.assert_consistent();
    }
}

#[test]
fn step_1_alice_owns_the_name() {
    for subject in NAMES {
        show_step_1_alice_owns_the_name(subject, Fault::None);
    }
}

fn show_step_1_alice_owns_the_name(subject: &'static str, fault: Fault) -> Story {
    let mut story = Story::with(subject, fault);
    story.settle();
    story.assert_owner(101, 1);
    for follower in story.followers() {
        let answer = story
            .network
            .follower(follower)
            .resolve(&support::name(subject));
        assert_eq!(answer.value, Some(shows(1)));
        assert!(matches!(answer.standing, Standing::Current { .. }));
    }
    story
}

#[test]
fn steps_2_and_3_bob_sees_the_offer_and_only_he_can_accept() {
    for subject in NAMES {
        show_steps_2_and_3_bob_sees_the_offer_and_only_he_can_accept(subject, Fault::None);
    }
}

fn show_steps_2_and_3_bob_sees_the_offer_and_only_he_can_accept(
    subject: &'static str,
    fault: Fault,
) -> Story {
    let mut story = Story::with(subject, fault);
    let start = story.by_alice(story.offer(102));
    let bob = bob_key().key();
    let now = story.network.now();
    let offers = story.network.follower(story.bob).offers_to(&bob, now).value;
    assert_eq!(offers.len(), 1);
    assert_eq!(offers[0].name.as_str(), subject);
    // From whom it is, for Bob to compare with what Alice tells him.
    let from: &OwnerKey = &offers[0].owner.keys()[0];
    assert_eq!(from.fingerprint(), alice_key().key().fingerprint());
    let nobody = admin_key().key();
    let others = story.network.follower(story.bob).offers_to(&nobody, now);
    assert!(others.value.is_empty());
    // Until he accepts, the name is Alice's.
    story.assert_owner(101, 1);

    let accept = Action::TransferAccept {
        transfer: start,
        target: TargetChoice::Keep,
    };
    let carol = story.carol;
    let id = story.network.ask(carol, subject, accept, &[&owner(104)]);
    assert_eq!(
        story.network.refusal(carol, id),
        Some(NamesCode::NotAuthorised)
    );
    story
}

#[test]
fn steps_4_and_5_every_node_says_that_bob_is_the_owner() {
    for subject in NAMES {
        show_steps_4_and_5_every_node_says_that_bob_is_the_owner(subject, Fault::None);
    }
}

fn show_steps_4_and_5_every_node_says_that_bob_is_the_owner(
    subject: &'static str,
    fault: Fault,
) -> Story {
    let mut story = Story::with(subject, fault);
    story.transfer();
    story.assert_owner(102, 2);
    story
}

#[test]
fn step_6_what_alice_and_her_administrator_sign_has_no_effect() {
    for subject in NAMES {
        show_step_6_what_alice_and_her_administrator_sign_has_no_effect(subject, Fault::None);
    }
}

fn show_step_6_what_alice_and_her_administrator_sign_has_no_effect(
    subject: &'static str,
    fault: Fault,
) -> Story {
    let mut story = Story::with(subject, fault);
    let alice = story.alice;
    // Both signed something before the transfer and kept it.
    let kept_by_alice = story
        .network
        .sign_on(alice, subject, target(9), &[&alice_key()]);
    let kept_by_admin = story
        .network
        .sign_on(alice, subject, target(9), &[&admin_key()]);
    story.transfer();
    for kept in [kept_by_alice, kept_by_admin] {
        let id = story.network.submit(alice, kept);
        assert_eq!(
            story.network.refusal(alice, id),
            Some(NamesCode::OpWrongEpoch)
        );
    }
    for secret in [alice_key(), admin_key()] {
        let id = story.network.ask(alice, subject, target(9), &[&secret]);
        assert_eq!(
            story.network.refusal(alice, id),
            Some(NamesCode::NotAuthorised)
        );
    }
    story.network.epochs(5);
    assert_eq!(
        story.network.record(story.carol, subject).target,
        Some(shows(1))
    );
    story
}

#[test]
fn steps_7_and_8_the_site_stays_until_bob_changes_it() {
    for subject in NAMES {
        show_steps_7_and_8_the_site_stays_until_bob_changes_it(subject, Fault::None);
    }
}

fn show_steps_7_and_8_the_site_stays_until_bob_changes_it(
    subject: &'static str,
    fault: Fault,
) -> Story {
    let mut story = Story::with(subject, fault);
    story.transfer();
    for follower in story.followers() {
        let answer = story
            .network
            .follower(follower)
            .resolve(&support::name(subject));
        assert_eq!(answer.value, Some(shows(1)));
    }
    story.by_bob(target(2));
    for follower in story.followers() {
        let answer = story
            .network
            .follower(follower)
            .resolve(&support::name(subject));
        assert_eq!(answer.value, Some(shows(2)));
    }
    story
}

#[test]
fn step_9_everybody_reads_the_same_history() {
    for subject in NAMES {
        show_step_9_everybody_reads_the_same_history(subject, Fault::None);
    }
}

fn show_step_9_everybody_reads_the_same_history(subject: &'static str, fault: Fault) -> Story {
    let mut story = Story::with(subject, fault);
    let (start, accept) = story.transfer();
    let name = support::name(subject);
    let history = story.network.follower(story.alice).history(&name).value;
    for follower in story.followers() {
        assert_eq!(
            story.network.follower(follower).history(&name).value,
            history
        );
    }
    assert_eq!(history.len(), 4);
    assert!(matches!(history[0].change, Change::Registered { .. }));
    assert!(matches!(history[1].change, Change::AdminSet { .. }));
    assert_eq!(history[2].operation, start);
    assert_eq!(history[2].signers, vec![alice_key().key()]);
    assert_eq!(history[3].operation, accept);
    assert_eq!(history[3].signers, vec![bob_key().key()]);
    let Change::Transferred {
        transfer,
        previous,
        admins_removed,
        ..
    } = &history[3].change
    else {
        panic!("{:?}", history[3].change);
    };
    assert_eq!((transfer.id, &transfer.to), (start, &single(102)));
    assert_eq!(*previous, single(101));
    assert_eq!(admins_removed[0].key, admin_key().key());
    assert_eq!(history[3].epoch, 2);
    for pair in history.windows(2) {
        assert!(pair[0].at < pair[1].at);
        assert!(pair[0].height < pair[1].height);
    }
    story
}

#[test]
fn every_step_is_the_same_with_a_witness_that_says_nothing() {
    for subject in NAMES {
        for step in STEPS {
            let mut story = step(subject, Fault::Silent);
            story.settle();
            story.network.assert_consistent();
            assert!(!story.network.has_spoken(node(1)));
        }
    }
}

#[test]
fn every_step_is_the_same_with_a_witness_that_makes_two_blocks_and_votes_for_all() {
    for subject in NAMES {
        for step in STEPS {
            let mut story = step(subject, Fault::Equivocates);
            // It has to lead once more in some of them.
            let carol = story.carol;
            for number in 110..150u8 {
                if story.is_found_out() {
                    break;
                }
                story
                    .network
                    .done(carol, "", noted(number), &[&owner(number)]);
            }
            assert!(story.is_found_out());
            story.network.assert_consistent();
        }
    }
}

#[test]
fn it_works_with_one_witness_down_all_the_time() {
    let mut story = Story::new(NAME);
    story.network.crash(node(3));
    story.register();
    story.transfer();
    story.by_bob(target(2));
    assert_eq!(story.network.record(story.carol, NAME).owner, single(102));
    story.network.assert_consistent();
}

#[test]
fn a_leader_that_makes_two_blocks_is_found_out() {
    let mut story = Story::new(NAME);
    story.network.corrupt(node(1), Behaviour::TwoBlocks);
    story.register();
    story.transfer();
    let mut rounds = 0u8;
    while story.network.evidence().is_empty() && rounds < 40 {
        rounds += 1;
        story.by_bob(target(rounds));
    }
    let evidence = story.network.evidence();
    assert!(!evidence.is_empty());
    for found in evidence {
        assert_eq!(found.witness, node(1));
        assert_eq!(found.code(), NamesCode::BlockEquivocation);
    }
    story.network.epochs(5);
    story.assert_owner(102, 2);
}

#[test]
fn of_a_cancellation_and_an_acceptance_exactly_one_counts() {
    for round in 0..6 {
        let mut story = Story::registered(NAME);
        // Another epoch, so another leader decides.
        story.network.epochs(round);
        let transfer = story.by_alice(story.offer(102));
        let (alice, bob) = (story.alice, story.bob);
        let cancel = Action::TransferCancel { transfer };
        let accept = Action::TransferAccept {
            transfer,
            target: TargetChoice::Keep,
        };
        let (cancel, accept) = if round % 2 == 0 {
            let cancel = story.network.ask(alice, NAME, cancel, &[&alice_key()]);
            let accept = story.network.ask(bob, NAME, accept, &[&bob_key()]);
            (cancel, accept)
        } else {
            let accept = story.network.ask(bob, NAME, accept, &[&bob_key()]);
            let cancel = story.network.ask(alice, NAME, cancel, &[&alice_key()]);
            (cancel, accept)
        };
        let decided = story.network.until(50, |network| {
            network.outcome(alice, cancel).is_some() && network.outcome(bob, accept).is_some()
        });
        assert!(decided.is_some());
        story.network.epochs(5);
        let bob_has_it = story.network.is_final(bob, accept);
        assert_ne!(bob_has_it, story.network.is_final(alice, cancel));
        if bob_has_it {
            story.assert_owner(102, 2);
            let refused = story.network.refusal(alice, cancel);
            assert_eq!(refused, Some(NamesCode::OpWrongEpoch));
        } else {
            story.assert_owner(101, 1);
            let refused = story.network.refusal(bob, accept);
            assert_eq!(refused, Some(NamesCode::TransferNone));
        }
    }
}

#[test]
fn an_offer_that_runs_out_of_time_changes_nothing() {
    let mut story = Story::registered(NAME);
    let expires_at = story.network.now() + 20 * EPOCH_MS;
    let transfer = story.by_alice(Action::TransferStart {
        to: single(102),
        keep_target: true,
        expires_at,
        note_hash: None,
    });
    story.network.epochs(25);
    let now = story.network.now();
    let bob = story.bob;
    let bobs = story.network.follower(bob).offers_to(&bob_key().key(), now);
    assert!(bobs.value.is_empty());
    let accept = Action::TransferAccept {
        transfer,
        target: TargetChoice::Keep,
    };
    let late = story.network.ask(bob, NAME, accept, &[&bob_key()]);
    story.network.epochs(10);
    // The witnesses refuse it. For the follower that is a hint and no proof,
    // because no block is later than the offer's last moment.
    let tracked = &story.network.follower(bob).tracked()[&late];
    assert_eq!(tracked.witness_said, Some(NamesCode::TransferExpired));
    story.assert_owner(101, 1);
    // The name is free for Alice again, and with that it is decided.
    story.by_alice(target(3));
    story.network.epochs(2);
    assert_eq!(
        story.network.refusal(bob, late),
        Some(NamesCode::TransferExpired)
    );
}

#[test]
fn a_name_is_offered_to_one_person_at_a_time() {
    let mut story = Story::registered(NAME);
    let alice = story.alice;
    // Two offers for the same version of the record, at the same moment.
    let to_bob = story.offer(102);
    let to_dave = story.offer(104);
    let to_bob = story.network.ask(alice, NAME, to_bob, &[&alice_key()]);
    let to_dave = story.network.ask(alice, NAME, to_dave, &[&alice_key()]);
    let decided = story.network.until(50, |network| {
        network.outcome(alice, to_bob).is_some() && network.outcome(alice, to_dave).is_some()
    });
    assert!(decided.is_some());
    let bob_first = story.network.is_final(alice, to_bob);
    assert_ne!(bob_first, story.network.is_final(alice, to_dave));
    let (first, second, recipient) = if bob_first {
        (to_bob, to_dave, 102)
    } else {
        (to_dave, to_bob, 104)
    };
    assert_eq!(
        story.network.refusal(alice, second),
        Some(NamesCode::OpWrongVersion)
    );

    // A second offer that knows of the first is refused while that is pending.
    let again = story.offer(105);
    let again = story.network.ask(alice, NAME, again, &[&alice_key()]);
    // For good: the end of the first offer raises the version.
    assert_eq!(
        story.network.refusal(alice, again),
        Some(NamesCode::TransferPending)
    );
    let accept = Action::TransferAccept {
        transfer: first,
        target: TargetChoice::Keep,
    };
    let bob = story.bob;
    story.network.done(bob, NAME, accept, &[&owner(recipient)]);
    story.network.epochs(2);
    story.assert_owner(recipient, 2);
}

#[test]
fn a_follower_that_was_away_catches_up_by_itself() {
    let mut story = Story::new(NAME);
    let carol = story.carol;
    story.network.crash(carol);
    story.register();
    story.transfer();
    for number in 1..=22 {
        story.by_bob(target(number));
    }
    // More than one answer can hold.
    let bob = story.bob;
    let height = story.network.follower(bob).chain().final_height();
    assert!(height > 64, "{height}");
    story.network.restart(carol);
    assert_eq!(
        story.network.follower(carol).standing(),
        Standing::Unconfirmed
    );
    let caught_up = story.network.until(5, |network| {
        network.follower(carol).chain().final_height() >= height
    });
    assert!(caught_up.is_some());
    story.network.epochs(2);
    story.assert_owner(102, 2);
    let carol = story.network.follower(carol);
    assert!(matches!(carol.standing(), Standing::Current { .. }));
    assert_eq!(
        carol.chain().final_state(),
        story.network.follower(bob).chain().final_state()
    );
}

#[test]
fn with_three_of_four_witnesses_down_nothing_happens_and_nothing_wrong() {
    let mut story = Story::registered(NAME);
    let height = story.network.assert_consistent();
    for number in 1..=3 {
        story.network.crash(node(number));
    }
    let alice = story.alice;
    let waiting = story.network.ask(alice, NAME, target(5), &[&alice_key()]);
    story.network.epochs(30);
    assert_eq!(story.network.assert_consistent(), height);
    assert_eq!(story.network.outcome(alice, waiting), None);
    let answer = story.network.follower(alice).resolve(&support::name(NAME));
    assert_eq!(answer.value, Some(shows(1)));
    assert_eq!(answer.standing, Standing::Unconfirmed);

    // When they come back, it goes on.
    for number in 1..=3 {
        story.network.restart(node(number));
    }
    let after = story
        .network
        .until(20, |network| network.is_final(alice, waiting));
    assert!(after.is_some());
    story.network.epochs(2);
    assert_eq!(
        story.network.record(story.carol, NAME).target,
        Some(shows(5))
    );
    story.network.assert_consistent();
}
