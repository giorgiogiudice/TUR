// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

use super::*;
use crate::op::Action as Change;
use crate::owner::OwnerSpec;
use crate::testing::{
    EPOCH_MS, block_after, certify, genesis, leader, name, owner, sign, site, witness,
};

/// An operation that is valid on an empty ledger.
fn registration(subject: &str) -> SignedOperation {
    let chain = Chain::new(genesis(4));
    registration_on(&chain, subject)
}

fn registration_on(chain: &Chain, subject: &str) -> SignedOperation {
    let action = Change::Register {
        owner: OwnerSpec::single(owner(1).key()),
        target: Some(site(1)),
    };
    sign(chain.final_state(), subject, action, &[&owner(1)])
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

fn fresh(number: u8) -> Witness {
    Witness::new(witness(number), genesis(4), &Saved::default()).expect("a witness")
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
    let mut alone =
        Witness::new(witness(0), Arc::clone(&genesis), &Saved::default()).expect("a witness");
    assert_eq!(proposals(&alone.handle(Event::Tick, 10 * EPOCH_MS)), 0);
    let operation = registration_on(alone.chain(), "example.tur");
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
    let record = alone.chain().final_state().record(&name("example.tur"));
    assert!(record.is_some());
    assert_eq!(alone.waiting(), 0);

    // All of it is on the disk.
    let again = Witness::new(witness(0), genesis, &saved).expect("restarted");
    assert_eq!(again.chain().final_id(), alone.chain().final_id());
    assert_eq!(again.chain().tip(), alone.chain().tip());
    assert_eq!(again.votes(), alone.votes());
}

#[test]
fn a_stranger_is_no_witness() {
    let error = Witness::new(witness(9), genesis(4), &Saved::default()).expect_err("a stranger");
    assert_eq!(error.code, NamesCode::NotAWitness);
}

#[test]
fn a_leader_proposes_once_in_its_epoch() {
    let mut leader = fresh(0);
    let epoch = epoch_of(0, 100);
    let before = (epoch - 1) * EPOCH_MS;
    leader.handle(Event::Submitted(registration("example.tur")), before);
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
    let operation = registration("example.tur");
    let root = voter.chain().final_id();
    let block = block_after(voter.chain(), root, 1, epoch, vec![operation]);
    let id = block.id();
    let actions = give(&mut voter, from, proposal(block), epoch);
    assert_eq!(votes(&actions), vec![id]);
    let stored = actions.iter().position(|action| {
        matches!(action, Action::Persist(Stored::Votes(votes)) if votes.epoch == epoch)
    });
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
    let make = |chain: &Chain, subject: &str| {
        block_after(chain, root, 1, epoch, vec![registration(subject)])
    };
    let first = make(voter.chain(), "one.tur");
    let second = make(voter.chain(), "two.tur");
    let third = make(voter.chain(), "three.tur");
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
    let first = block_after(voter.chain(), root, 1, epoch, vec![registration("one.tur")]);
    let second = block_after(voter.chain(), root, 1, epoch, vec![registration("two.tur")]);
    let mut saved = Saved::default();
    for action in give(&mut voter, from, proposal(first), epoch) {
        if let Action::Persist(stored) = action {
            saved.store(stored);
        }
    }
    let mut again = Witness::new(witness(0), genesis(4), &saved).expect("restarted");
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
        block_after(&chain, root, 1, epoch, vec![registration("one.tur")])
    };
    // It knew a notarized chain of one block, and only that is left of it.
    let mut saved = Saved::default();
    saved.votes.notarized_height = 1;
    let mut forgetful = Witness::new(witness(0), genesis(4), &saved).expect("restarted");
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
    let block = block_after(&chain, root, 1, epoch, vec![registration("one.tur")]);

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
    let operations = vec![registration("one.tur")];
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
    let block = block_after(voter.chain(), root, 1, epoch, vec![registration("one.tur")]);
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
        actions.iter().any(|action| {
            matches!(
                action,
                Action::Broadcast {
                    message: Message::Submit { .. }
                }
            )
        })
    };
    let actions = give(&mut voter, 9, submit(registration("one.tur")), 100);
    assert_eq!(result(&actions), Some(None));
    assert!(passed_on(&actions));
    // Another witness passed it on already.
    let actions = give(&mut voter, 1, submit(registration("two.tur")), 100);
    assert_eq!(result(&actions), None);
    assert!(!passed_on(&actions));
    assert_eq!(voter.waiting(), 2);
    let actions = give(&mut voter, 9, submit(registration("one.com")), 100);
    assert_eq!(result(&actions), Some(Some(NamesCode::SuffixClosed)));
    assert!(!passed_on(&actions));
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
    let [Message::Blocks { blocks, more: false }, Message::Head { head }] = to_asker.as_slice()
    else {
        panic!("{to_asker:?}");
    };
    assert!(blocks.is_empty());
    let (who, head) = head.open(&genesis(4)).expect("good");
    assert_eq!(who, witness(0).node_id());
    assert_eq!((head.epoch, head.final_height), (100, 0));
}

#[test]
fn a_clock_that_was_set_back_makes_nobody_sign() {
    let mut voter = fresh(0);
    let epoch = epoch_of_another(0, 100);
    voter.handle(Event::Tick, (epoch + 1) * EPOCH_MS);
    let from = leader(&genesis(4), epoch);
    let root = voter.chain().final_id();
    let block = block_after(voter.chain(), root, 1, epoch, vec![registration("one.tur")]);
    let actions = give(&mut voter, from, proposal(block), epoch);
    assert!(votes(&actions).is_empty());
}

#[test]
fn the_waiting_operations_for_one_name_are_bounded() {
    let mut voter = fresh(0);
    let chain = Chain::new(genesis(4));
    for number in 1..=9u8 {
        let action = Change::Register {
            owner: OwnerSpec::single(owner(number).key()),
            target: None,
        };
        let operation = sign(
            chain.final_state(),
            "one.tur",
            action,
            &[&owner(number)],
        );
        voter.handle(Event::Submitted(operation), 100 * EPOCH_MS);
    }
    assert_eq!(voter.waiting(), MAX_PENDING_PER_NAME);
}
