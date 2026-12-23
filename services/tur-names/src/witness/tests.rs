// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

use super::*;
use crate::ids::Commitment;
use crate::owner::OwnerSpec;
use crate::testing::{
    EPOCH_MS, announce, block_after, certify, genesis, leader, note, owner, register, sign, signed,
    witness,
};

/// Operation `number` of those that are valid on an empty ledger.
fn noted(number: u8) -> SignedOperation {
    note(&State::new(&genesis(4)), number)
}

/// The first epoch from one on that this witness does not lead.
fn epoch_of_another(number: u8, from: u64) -> u64 {
    let genesis = genesis(4);
    (from..)
        .find(|&epoch| leader(&genesis, epoch) != number)
        .expect("somebody else leads one day")
}

/// The first epoch from one on that this witness leads.
fn epoch_of(number: u8, from: u64) -> u64 {
    let genesis = genesis(4);
    (from..)
        .find(|&epoch| leader(&genesis, epoch) == number)
        .expect("it leads one day")
}

/// A witness that has stored nothing yet, because nothing happened.
fn fresh(number: u8) -> Witness {
    let nothing = Saved::default();
    Witness::new(witness(number), genesis(4), &nothing, Store::Restored).expect("a witness")
}

fn proposal(block: SignedBlock) -> Message {
    Message::Proposal { block }
}

/// Gives a witness a message of another one at the beginning of an epoch.
fn give(witness_under_test: &mut Witness, from: u8, message: Message, epoch: u64) -> Vec<Action> {
    let event = Event::Received {
        from: witness(from).node_id(),
        message,
    };
    witness_under_test.handle(event, epoch * EPOCH_MS)
}

/// The blocks a witness votes for in some actions.
fn votes(actions: &[Action]) -> Vec<BlockId> {
    let genesis = genesis(4);
    actions
        .iter()
        .filter_map(|action| match action {
            Action::Broadcast {
                message: Message::Vote { vote },
            } => Some(vote.open(&genesis).expect("a good vote").block),
            _ => None,
        })
        .collect()
}

fn proposals(actions: &[Action]) -> usize {
    actions
        .iter()
        .filter(|action| {
            matches!(
                action,
                Action::Broadcast {
                    message: Message::Proposal { .. }
                }
            )
        })
        .count()
}

fn evidence(actions: &[Action]) -> Vec<Evidence> {
    actions
        .iter()
        .filter_map(|action| match action {
            Action::Notify(Notice::Evidence(evidence)) => Some((**evidence).clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_witness_alone_finalises_and_then_rests() {
    let genesis = genesis(1);
    let nothing = Saved::default();
    let mut alone =
        Witness::new(witness(0), Arc::clone(&genesis), &nothing, Store::Restored).expect("one");
    assert_eq!(proposals(&alone.handle(Event::Tick, 10 * EPOCH_MS)), 0);
    let operation = note(alone.chain().final_state(), 1);
    let id = operation.id();
    let actions = alone.handle(Event::Submitted(operation), 10 * EPOCH_MS + 1);
    assert!(actions.contains(&Action::Notify(Notice::Accepted(id))));

    let mut saved = Saved::default();
    let mut proposed: Vec<usize> = Vec::new();
    for epoch in 11..=16 {
        let actions = alone.handle(Event::Tick, epoch * EPOCH_MS);
        proposed.push(proposals(&actions));
        for action in actions {
            if let Action::Persist(stored) = action {
                saved.store(stored);
            }
        }
    }
    // The operation, and two blocks that bury it.
    assert_eq!(proposed, vec![1, 1, 1, 0, 0, 0]);
    assert_eq!(alone.chain().final_height(), 2);
    let commitment = Commitment::from_bytes([1; 32]);
    let record = alone.chain().final_state().commitment(&commitment);
    assert!(record.is_some());
    assert_eq!(alone.waiting(), 0);

    // All of it is on the disk.
    let again = Witness::new(witness(0), genesis, &saved, Store::Restored).expect("restarted");
    assert_eq!(again.chain().final_id(), alone.chain().final_id());
    assert_eq!(again.chain().tip(), alone.chain().tip());
    assert_eq!(again.votes(), alone.votes());
}

#[test]
fn a_stranger_is_no_witness() {
    let error = Witness::new(witness(9), genesis(4), &Saved::default(), Store::New)
        .expect_err("a stranger");
    assert_eq!(error.code, NamesCode::NotAWitness);
}

#[test]
fn a_leader_proposes_once_in_its_epoch() {
    let mut leader = fresh(0);
    let epoch = epoch_of(0, 100);
    let before = (epoch - 1) * EPOCH_MS;
    leader.handle(Event::Submitted(noted(1)), before);
    let actions = leader.handle(Event::Tick, epoch * EPOCH_MS);
    assert_eq!(proposals(&actions), 1);
    assert_eq!(leader.votes().epoch, epoch);
    // The proposal is its vote, so there is none besides.
    assert!(votes(&actions).is_empty());
    let actions = leader.handle(Event::Tick, epoch * EPOCH_MS + 500);
    assert_eq!(proposals(&actions), 0);
}

#[test]
fn a_vote_is_stored_before_it_leaves() {
    let mut voter = fresh(0);
    let epoch = epoch_of_another(0, 100);
    let from = leader(&genesis(4), epoch);
    let operation = noted(1);
    let root = voter.chain().final_id();
    let block = block_after(voter.chain(), root, 1, epoch, vec![operation]);
    let id = block.id();
    let actions = give(&mut voter, from, proposal(block), epoch);
    assert_eq!(votes(&actions), vec![id]);
    let stored = actions.iter().position(
        |action| matches!(action, Action::Persist(Stored::Votes(votes)) if votes.epoch == epoch),
    );
    let sent = actions
        .iter()
        .position(|action| matches!(action, Action::Send { .. } | Action::Broadcast { .. }));
    assert!(stored.expect("stored") < sent.expect("sent"));
    // It is passed on to the two that are neither the sender nor itself.
    let passed_on = actions
        .iter()
        .filter(|action| {
            matches!(
                action,
                Action::Send {
                    message: Message::Proposal { .. },
                    ..
                }
            )
        })
        .count();
    assert_eq!(passed_on, 2);
}

#[test]
fn a_second_block_of_a_leader_gets_no_vote_and_is_reported() {
    let mut voter = fresh(0);
    let epoch = epoch_of_another(0, 100);
    let from = leader(&genesis(4), epoch);
    let root = voter.chain().final_id();
    let make = |chain: &Chain, number: u8| block_after(chain, root, 1, epoch, vec![noted(number)]);
    let first = make(voter.chain(), 1);
    let second = make(voter.chain(), 2);
    let third = make(voter.chain(), 3);
    let first_id = first.id();
    let actions = give(&mut voter, from, proposal(first), epoch);
    assert_eq!(votes(&actions), vec![first_id]);
    let actions = give(&mut voter, from, proposal(second), epoch);
    assert!(votes(&actions).is_empty());
    let found = evidence(&actions);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].witness, witness(from).node_id());
    assert_eq!(found[0].code(), NamesCode::BlockEquivocation);
    // More of the same is not even kept.
    let third_id = third.id();
    let actions = give(&mut voter, from, proposal(third), epoch);
    assert!(actions.is_empty(), "{actions:?}");
    assert!(!voter.chain().knows(&third_id));
}

#[test]
fn a_witness_that_votes_twice_is_reported() {
    let mut voter = fresh(0);
    let ledger = genesis(4).ledger();
    let vote = |number: u8| {
        let block = BlockId::from_bytes([number; 32]);
        let vote = SignedVote::sign(&witness(1), ledger, 100, block).expect("signed");
        Message::Vote { vote }
    };
    assert!(evidence(&give(&mut voter, 1, vote(1), 100)).is_empty());
    assert!(evidence(&give(&mut voter, 1, vote(1), 100)).is_empty());
    let found = evidence(&give(&mut voter, 2, vote(2), 100));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].code(), NamesCode::VoteEquivocation);
}

#[test]
fn a_restarted_witness_does_not_vote_twice() {
    let mut voter = fresh(0);
    let epoch = epoch_of_another(0, 100);
    let from = leader(&genesis(4), epoch);
    let root = voter.chain().final_id();
    let first = block_after(voter.chain(), root, 1, epoch, vec![noted(1)]);
    let second = block_after(voter.chain(), root, 1, epoch, vec![noted(2)]);
    let mut saved = Saved::default();
    for action in give(&mut voter, from, proposal(first), epoch) {
        if let Action::Persist(stored) = action {
            saved.store(stored);
        }
    }
    let mut again =
        Witness::new(witness(0), genesis(4), &saved, Store::Restored).expect("restarted");
    let actions = give(&mut again, from, proposal(second), epoch);
    assert!(votes(&actions).is_empty());
}

#[test]
fn a_witness_that_forgot_a_chain_does_not_help_a_shorter_one() {
    let epoch = epoch_of_another(0, 100);
    let from = leader(&genesis(4), epoch);
    let block = || {
        let chain = Chain::new(genesis(4));
        let root = chain.final_id();
        block_after(&chain, root, 1, epoch, vec![noted(1)])
    };
    // It knew a notarized chain of one block, and only that is left of it.
    let saved = Saved {
        votes: VoteRecord {
            notarized_height: 1,
            ..VoteRecord::default()
        },
        ..Saved::default()
    };
    let mut forgetful =
        Witness::new(witness(0), genesis(4), &saved, Store::Restored).expect("restarted");
    let actions = give(&mut forgetful, from, proposal(block()), epoch);
    assert!(votes(&actions).is_empty());
    // The same without that memory votes.
    let actions = give(&mut fresh(0), from, proposal(block()), epoch);
    assert_eq!(votes(&actions).len(), 1);
}

#[test]
fn only_the_current_epoch_gets_a_vote() {
    let epoch = epoch_of_another(0, 100);
    let from = leader(&genesis(4), epoch);
    let chain = Chain::new(genesis(4));
    let root = chain.final_id();
    let block = block_after(&chain, root, 1, epoch, vec![noted(1)]);

    let mut late = fresh(0);
    let actions = give(&mut late, from, proposal(block.clone()), epoch + 1);
    assert!(votes(&actions).is_empty());

    // Early by one epoch: it waits for its time.
    let mut early = fresh(0);
    let actions = give(&mut early, from, proposal(block.clone()), epoch - 1);
    assert!(votes(&actions).is_empty());
    let actions = early.handle(Event::Tick, epoch * EPOCH_MS);
    assert_eq!(votes(&actions).len(), 1);

    // Much too early.
    let mut earlier = fresh(0);
    let actions = give(&mut earlier, from, proposal(block), epoch - 2);
    assert!(actions.iter().any(|action| matches!(
        action,
        Action::Notify(Notice::Rejected { error, .. }) if error.code == NamesCode::BlockFuture
    )));
}

#[test]
fn a_witness_fetches_the_parent_and_votes_then() {
    // The parent in one epoch, and the next block in a later one.
    let first_epoch = 100;
    let epoch = epoch_of_another(0, first_epoch + 1);
    let from = leader(&genesis(4), epoch);
    let mut source = Chain::new(genesis(4));
    let root = source.final_id();
    let operations = vec![noted(1)];
    let parent = block_after(&source, root, 1, first_epoch, operations);
    let parent = certify(&genesis(4), parent, first_epoch, 2);
    assert_eq!(source.add_certified(&parent), Ok(true));
    let child = block_after(&source, parent.block.id(), 2, epoch, Vec::new());
    let child_id = child.id();

    let mut voter = fresh(0);
    let actions = give(&mut voter, from, proposal(child), epoch);
    assert!(votes(&actions).is_empty());
    let asked = actions.iter().any(|action| {
        matches!(
            action,
            Action::Send {
                to,
                message: Message::GetBlocks { after: 0, .. }
            } if *to == witness(from).node_id()
        )
    });
    assert!(asked);
    let answer = Message::Blocks {
        blocks: vec![parent],
        more: false,
    };
    let actions = give(&mut voter, from, answer, epoch);
    assert_eq!(votes(&actions), vec![child_id]);
}

#[test]
fn what_only_witnesses_say_is_not_taken_from_others() {
    let mut voter = fresh(0);
    let epoch = epoch_of_another(0, 100);
    let root = voter.chain().final_id();
    let block = block_after(voter.chain(), root, 1, epoch, vec![noted(1)]);
    let id = block.id();
    let actions = give(&mut voter, 9, proposal(block), epoch);
    assert!(votes(&actions).is_empty());
    assert!(!voter.chain().knows(&id));
    assert!(actions.iter().any(|action| matches!(
        action,
        Action::Notify(Notice::Rejected { error, .. }) if error.code == NamesCode::NotAWitness
    )));
}

#[test]
fn a_submitted_operation_gets_an_answer_and_is_passed_on() {
    let mut voter = fresh(0);
    let submit = |operation: SignedOperation| Message::Submit { operation };
    let result = |actions: &[Action]| {
        actions.iter().find_map(|action| match action {
            Action::Send {
                message: Message::SubmitResult { refused, .. },
                ..
            } => Some(*refused),
            _ => None,
        })
    };
    let passed_on = |actions: &[Action]| {
        actions
            .iter()
            .filter(|action| {
                matches!(
                    action,
                    Action::Send {
                        message: Message::Submit { .. },
                        ..
                    }
                )
            })
            .count()
    };
    let actions = give(&mut voter, 9, submit(noted(1)), 100);
    assert_eq!(result(&actions), Some(None));
    assert_eq!(passed_on(&actions), 3);
    // From another witness as well: it may have told nobody else.
    let actions = give(&mut voter, 1, submit(noted(2)), 100);
    assert_eq!(result(&actions), None);
    assert_eq!(passed_on(&actions), 2);
    // But only once.
    for from in [1, 2, 9] {
        let actions = give(&mut voter, from, submit(noted(2)), 100);
        assert_eq!(passed_on(&actions), 0);
    }
    assert_eq!(voter.waiting(), 2);
    let empty = State::new(&genesis(4));
    let closed = sign(&empty, "one.com", register(1), &[&owner(1)]);
    let actions = give(&mut voter, 9, submit(closed), 100);
    assert_eq!(result(&actions), Some(Some(NamesCode::SuffixClosed)));
    assert_eq!(passed_on(&actions), 0);
}

#[test]
fn an_operation_waits_until_it_is_final() {
    let genesis = genesis(4);
    let mut voter = fresh(0);
    voter.handle(Event::Submitted(noted(1)), 99 * EPOCH_MS);
    assert_eq!(voter.waiting(), 1);
    let mut source = Chain::new(Arc::clone(&genesis));
    let mut parent = source.final_id();
    let mut operations = vec![noted(1)];
    for (height, epoch, waiting) in [(1, 100, 1), (2, 101, 1), (3, 102, 0)] {
        let ops = std::mem::take(&mut operations);
        let block = block_after(&source, parent, height, epoch, ops);
        let certified = certify(&genesis, block, epoch, 2);
        assert_eq!(source.add_certified(&certified), Ok(true));
        parent = certified.block.id();
        let blocks = Message::Blocks {
            blocks: vec![certified],
            more: false,
        };
        give(&mut voter, 1, blocks, 110);
        assert_eq!(voter.waiting(), waiting, "{height}");
    }
}

#[test]
fn a_question_is_answered_with_blocks_and_a_statement() {
    let mut voter = fresh(0);
    let tip = voter.chain().tip().0;
    let actions = give(&mut voter, 9, Message::GetBlocks { after: 0, tip }, 100);
    let to_asker: Vec<&Message> = actions
        .iter()
        .filter_map(|action| match action {
            Action::Send { to, message } if *to == witness(9).node_id() => Some(message),
            _ => None,
        })
        .collect();
    let [
        Message::Blocks {
            blocks,
            more: false,
        },
        Message::Head { head },
    ] = to_asker.as_slice()
    else {
        panic!("{to_asker:?}");
    };
    assert!(blocks.is_empty());
    let (who, head) = head.open(&genesis(4)).expect("good");
    assert_eq!(who, witness(0).node_id());
    assert_eq!((head.at, head.final_height), (100 * EPOCH_MS, 0));
}

#[test]
fn a_clock_that_was_set_back_makes_nobody_sign() {
    let mut voter = fresh(0);
    let epoch = epoch_of_another(0, 100);
    voter.handle(Event::Tick, (epoch + 1) * EPOCH_MS);
    let from = leader(&genesis(4), epoch);
    let root = voter.chain().final_id();
    let block = block_after(voter.chain(), root, 1, epoch, vec![noted(1)]);
    let actions = give(&mut voter, from, proposal(block), epoch);
    assert!(votes(&actions).is_empty());
}

#[test]
fn a_thief_does_not_take_the_places_of_others_in_the_queue() {
    let empty = State::new(&genesis(4));
    let by = |number: u8, subject: &str, action: Change| {
        signed(&empty, subject, action, &[&owner(number)])
    };
    let recovery = || Change::RecoveryStart {
        new_owner: OwnerSpec::single(owner(3).key()),
    };
    let first = by(1, "one.tur", Change::Renew);
    assert!(share_places(
        &first,
        &by(1, "one.tur", Change::SetTarget { target: None })
    ));
    assert!(!share_places(&first, &by(3, "one.tur", recovery())));
    assert!(!share_places(&first, &by(1, "two.tur", Change::Renew)));
    // For registrations everybody can make keys, so they count together.
    let registration = by(1, "one.tur", register(1));
    assert!(share_places(&registration, &by(2, "one.tur", register(2))));
    assert!(!share_places(&registration, &by(3, "one.tur", recovery())));
    // An announcement says nothing about its name.
    let announcement = by(1, "", announce(&empty, "one.tur", 1));
    let another = by(1, "", announce(&empty, "two.tur", 1));
    assert!(!share_places(&announcement, &another));
}

#[test]
fn the_waiting_operations_for_one_name_are_bounded() {
    let mut voter = fresh(0);
    let empty = State::new(&genesis(4));
    // Nine people announced the same name, and none knows of the others.
    let announcements = (1..=9u8)
        .map(|number| {
            let action = announce(&empty, "one.tur", number);
            sign(&empty, "", action, &[&owner(number)])
        })
        .collect();
    let root = voter.chain().final_id();
    let block = block_after(voter.chain(), root, 1, 90, announcements);
    let blocks = Message::Blocks {
        blocks: vec![certify(&genesis(4), block, 90, 2)],
        more: false,
    };
    give(&mut voter, 1, blocks, 100);
    for number in 1..=9u8 {
        let operation = sign(&empty, "one.tur", register(number), &[&owner(number)]);
        voter.handle(Event::Submitted(operation), 100 * EPOCH_MS);
    }
    assert_eq!(voter.waiting(), MAX_PENDING_PER_NAME);
}

/// What is on the disk after some actions.
fn on_disk(actions: &[Action]) -> Saved {
    let mut saved = Saved::default();
    for action in actions {
        if let Action::Persist(stored) = action {
            saved.store(stored.clone());
        }
    }
    saved
}

#[test]
fn a_crash_after_any_action_does_not_lead_to_two_votes() {
    let epoch = epoch_of_another(0, 100);
    let from = leader(&genesis(4), epoch);
    let root = Chain::new(genesis(4)).final_id();
    let make = |number: u8| {
        let chain = Chain::new(genesis(4));
        block_after(&chain, root, 1, epoch, vec![noted(number)])
    };
    let actions = give(&mut fresh(0), from, proposal(make(1)), epoch);
    assert_eq!(votes(&actions).len(), 1);
    let mut given = [0, 0];
    for done in 0..=actions.len() {
        let (carried_out, _) = actions.split_at(done);
        let saved = on_disk(carried_out);
        let mut again =
            Witness::new(witness(0), genesis(4), &saved, Store::Restored).expect("restarted");
        let before = votes(carried_out).len();
        let after = votes(&give(&mut again, from, proposal(make(2)), epoch)).len();
        assert!(before + after <= 1, "after {done} actions");
        given[0] += before;
        given[1] += after;
    }
    // Both happened: the first vote had left, and it was not even stored.
    assert!(given[0] > 0 && given[1] > 0, "{given:?}");
}

/// What another witness says in an epoch: that it has nothing, or a notarized
/// chain of this height.
fn head(number: u8, epoch: u64, tip_height: u64) -> Message {
    let genesis = genesis(4);
    let nothing = genesis.ledger().genesis_block();
    let head = Head {
        v: 1,
        ledger: genesis.ledger(),
        at: epoch * EPOCH_MS,
        final_height: 0,
        final_block: nothing,
        tip_height,
        tip: nothing,
    };
    let head = SignedHead::sign(&witness(number), &head).expect("signed");
    Message::Head { head }
}

/// A witness with a new store, and the first epoch after its window.
fn forgetful() -> (Witness, u64, Vec<Action>) {
    let mut voter =
        Witness::new(witness(0), genesis(4), &Saved::default(), Store::New).expect("a witness");
    let actions = voter.handle(Event::Tick, 100 * EPOCH_MS);
    (voter, 100 + SILENT_EPOCHS, actions)
}

/// Whether a witness votes for a good block of another one, in the first epoch
/// from one on that it does not lead.
fn helps(voter: &mut Witness, from: u64) -> bool {
    let epoch = epoch_of_another(0, from);
    let root = voter.chain().final_id();
    let block = block_after(voter.chain(), root, 1, epoch, vec![noted(1)]);
    let by = leader(&genesis(4), epoch);
    !votes(&give(voter, by, proposal(block), epoch)).is_empty()
}

#[test]
fn a_witness_with_a_new_store_is_silent_until_it_has_heard_a_quorum() {
    let (mut voter, first, actions) = forgetful();
    assert!(voter.votes().silent);
    // It says how far it is all the same. Else nobody could begin.
    assert!(actions.iter().any(|action| matches!(
        action,
        Action::Broadcast {
            message: Message::Head { .. }
        }
    )));
    assert!(!helps(&mut voter, 101));
    // What the others say before the window is over does not count.
    for number in 1..=3 {
        give(&mut voter, number, head(number, first - 1, 0), first - 1);
    }
    voter.handle(Event::Tick, first * EPOCH_MS);
    assert!(voter.votes().silent);
    // Two are not a quorum, and nobody counts twice.
    for number in [1, 2, 2] {
        give(&mut voter, number, head(number, first, 0), first);
    }
    assert!(voter.votes().silent);
    let actions = give(&mut voter, 3, head(3, first, 0), first);
    assert!(!voter.votes().silent);
    assert!(!on_disk(&actions).votes.silent);
    assert!(helps(&mut voter, first + 1));
}

#[test]
fn a_witness_with_a_new_store_does_not_lead_either() {
    let (mut voter, first, _) = forgetful();
    let epoch = epoch_of(0, 101);
    assert!(epoch < first, "it leads one of many epochs");
    voter.handle(Event::Submitted(noted(1)), (epoch - 1) * EPOCH_MS);
    let actions = voter.handle(Event::Tick, epoch * EPOCH_MS);
    assert_eq!(proposals(&actions), 0);
}

#[test]
fn a_statement_counts_only_when_its_blocks_are_known() {
    let (mut voter, first, _) = forgetful();
    voter.handle(Event::Tick, first * EPOCH_MS);
    for number in 1..=3 {
        give(&mut voter, number, head(number, first, 1), first);
    }
    assert!(voter.votes().silent);
    // Now it gets the block, and they say it again.
    let root = voter.chain().final_id();
    let block = block_after(voter.chain(), root, 1, 90, vec![noted(1)]);
    let blocks = Message::Blocks {
        blocks: vec![certify(&genesis(4), block, 90, 2)],
        more: false,
    };
    give(&mut voter, 1, blocks, first);
    assert!(voter.votes().silent);
    for number in 1..=3 {
        give(&mut voter, number, head(number, first, 1), first);
    }
    assert!(!voter.votes().silent);
}

#[test]
fn another_restart_does_not_end_the_silence() {
    let (_, first, actions) = forgetful();
    let saved = on_disk(&actions);
    assert!(saved.votes.silent);
    assert_eq!(saved.votes.epoch, first - 1);
    let mut again =
        Witness::new(witness(0), genesis(4), &saved, Store::Restored).expect("restarted");
    assert!(!helps(&mut again, 110));
    again.handle(Event::Tick, first * EPOCH_MS);
    assert!(again.votes().silent);
    for number in 1..=3 {
        give(&mut again, number, head(number, first, 0), first);
    }
    assert!(!again.votes().silent);
    // A record that was written before there was such a silence is read.
    let old = r#"{"epoch":7,"notarized_height":3,"halted":false}"#;
    let old: VoteRecord = serde_json::from_str(old).expect("read");
    assert!(!old.silent);
}
