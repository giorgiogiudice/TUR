// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

use super::*;
use crate::block::CertifiedBlock;
use crate::testing::{
    DAY_MS, EPOCH_MS, announce, block_after, certify, genesis, name, note, owner, register, shows,
    sign, sign_at, witness,
};

const START: u64 = 100;

fn everybody() -> Vec<NodeId> {
    (0..4).map(|number| witness(number).node_id()).collect()
}

fn fresh() -> Follower {
    let mut follower =
        Follower::new(genesis(4), everybody(), &Saved::default()).expect("a follower");
    follower.handle(Event::Tick, START * EPOCH_MS);
    follower
}

/// An operation that is valid on an empty ledger.
fn noted() -> SignedOperation {
    note(&State::new(&genesis(4)), 1)
}

/// Three notarized blocks in a row with these operations, beginning with an
/// epoch.
fn row(epoch: u64, operations: [Vec<SignedOperation>; 3]) -> Vec<CertifiedBlock> {
    let genesis = genesis(4);
    let mut chain = Chain::new(Arc::clone(&genesis));
    let mut parent = chain.final_id();
    let mut blocks: Vec<CertifiedBlock> = Vec::new();
    for (ops, offset) in operations.into_iter().zip(0..) {
        let epoch = epoch + offset;
        let block = block_after(&chain, parent, offset + 1, epoch, ops);
        let certified = certify(&genesis, block, epoch, 2);
        assert_eq!(chain.add_certified(&certified), Ok(true));
        parent = certified.block.id();
        blocks.push(certified);
    }
    blocks
}

/// Three blocks with an operation in the first.
fn ledger(operation: SignedOperation) -> Vec<CertifiedBlock> {
    row(51, [vec![operation], Vec::new(), Vec::new()])
}

/// Three blocks in which owner 1 gets `example.tur`, final with the third.
fn named() -> Vec<CertifiedBlock> {
    let empty = State::new(&genesis(4));
    let action = announce(&empty, "example.tur", 1);
    let first = sign(&empty, "", action, &[&owner(1)]);
    let second = sign(&empty, "example.tur", register(1), &[&owner(1)]);
    row(51, [vec![first], vec![second], Vec::new()])
}

fn give(follower: &mut Follower, from: u8, message: Message) -> Vec<Action> {
    let event = Event::Received {
        from: witness(from).node_id(),
        message,
    };
    follower.handle(event, START * EPOCH_MS)
}

fn blocks(blocks: Vec<CertifiedBlock>) -> Message {
    Message::Blocks {
        blocks,
        more: false,
    }
}

/// What a witness says about itself.
fn head(number: u8, epoch: u64, final_height: u64) -> Message {
    let ledger = genesis(4).ledger();
    let head = Head {
        v: 1,
        ledger,
        at: epoch * EPOCH_MS,
        final_height,
        final_block: ledger.genesis_block(),
        tip_height: final_height,
        tip: ledger.genesis_block(),
    };
    Message::Head {
        head: SignedHead::sign(&witness(number), &head).expect("signed"),
    }
}

fn rejected(actions: &[Action]) -> Option<NamesCode> {
    actions.iter().find_map(|action| match action {
        Action::Notify(Notice::Rejected { error, .. }) => Some(error.code),
        _ => None,
    })
}

#[test]
fn a_follower_believes_votes_and_not_words() {
    let good = named();
    let mut follower = fresh();
    assert_eq!(follower.resolve(&name("example.tur")).value, None);

    let mut weak = good.clone();
    weak[0].votes.pop();
    let actions = give(&mut follower, 0, blocks(weak));
    assert_eq!(rejected(&actions), Some(NamesCode::BlockUncertified));
    assert_eq!(follower.chain().final_height(), 0);

    // Two notarized blocks are not final yet.
    give(&mut follower, 0, blocks(good[..2].to_vec()));
    assert_eq!(follower.resolve(&name("example.tur")).value, None);
    give(&mut follower, 0, blocks(good[2..].to_vec()));
    let answer = follower.resolve(&name("example.tur"));
    assert_eq!(answer.value, Some(shows(1)));
    assert_eq!((answer.height, answer.at), (2, 52 * EPOCH_MS));
    // One witness gave all of it, so nobody knows whether it is all.
    assert_eq!(answer.standing, Standing::Unconfirmed);
    assert_eq!(answer.verified_as_of, None);
}

#[test]
fn two_thirds_of_the_witnesses_confirm_that_nothing_is_missing() {
    let mut follower = fresh();
    give(&mut follower, 0, head(0, START, 0));
    give(&mut follower, 1, head(1, START - 3, 0));
    assert_eq!(follower.standing(), Standing::Unconfirmed);
    // The same witness again is no other witness.
    give(&mut follower, 1, head(1, START - 3, 0));
    assert_eq!(follower.standing(), Standing::Unconfirmed);
    give(&mut follower, 2, head(2, START, 0));
    let as_of = (START - 3) * EPOCH_MS;
    assert_eq!(follower.standing(), Standing::Current { as_of });
    assert_eq!(follower.verified_as_of(), Some(as_of));
    // One that claims more can be lying. Two cannot both.
    give(&mut follower, 3, head(3, START, 1_000_000));
    assert_eq!(follower.standing(), Standing::Current { as_of });
    give(&mut follower, 2, head(2, START, 7));
    assert_eq!(follower.standing(), Standing::Behind { blocks: 7 });
    assert_eq!(follower.standing().code(), Some(NamesCode::Behind));
    // That does not undo what was confirmed before.
    assert_eq!(follower.verified_as_of(), Some(as_of));
}

#[test]
fn a_confirmation_is_for_the_same_blocks() {
    let good = named();
    let ledger = genesis(4).ledger();
    let says = |number: u8, final_block: BlockId| {
        let head = Head {
            v: 1,
            ledger,
            at: START * EPOCH_MS,
            final_height: 2,
            final_block,
            tip_height: 2,
            tip: final_block,
        };
        Message::Head {
            head: SignedHead::sign(&witness(number), &head).expect("signed"),
        }
    };
    let mut follower = fresh();
    let second = good[1].block.id();
    // The statements come before the blocks they are about.
    for number in 0..3 {
        give(&mut follower, number, says(number, second));
    }
    assert_eq!(follower.verified_as_of(), None);
    assert_eq!(follower.standing(), Standing::Behind { blocks: 2 });
    give(&mut follower, 0, blocks(good.clone()));
    assert_eq!(follower.verified_as_of(), Some(START * EPOCH_MS));

    // The same height with another block confirms nothing.
    let mut follower = fresh();
    give(&mut follower, 0, blocks(good));
    for number in 0..3 {
        give(&mut follower, number, says(number, ledger.genesis_block()));
    }
    assert_eq!(follower.verified_as_of(), None);
    assert_eq!(follower.standing(), Standing::Unconfirmed);
}

#[test]
fn blocks_from_the_future_wait_for_their_time() {
    let early = row(START + 1, [vec![noted()], Vec::new(), Vec::new()]);
    let mut follower = fresh();
    // The third is three epochs ahead, and it would make the first final.
    let actions = give(&mut follower, 0, blocks(early.clone()));
    assert_eq!(rejected(&actions), Some(NamesCode::BlockFuture));
    assert_eq!(follower.chain().final_height(), 0);
    let event = Event::Received {
        from: witness(0).node_id(),
        message: blocks(early[2..].to_vec()),
    };
    let actions = follower.handle(event, (START + 1) * EPOCH_MS);
    assert_eq!(rejected(&actions), None);
    assert_eq!(follower.chain().final_height(), 2);
}

#[test]
fn old_statements_do_not_count() {
    let mut follower = fresh();
    for number in 0..3 {
        give(&mut follower, number, head(number, START, 0));
    }
    assert!(matches!(follower.standing(), Standing::Current { .. }));
    let later = (START + FRESH_EPOCHS) * EPOCH_MS;
    follower.handle(Event::Tick, later);
    assert!(matches!(follower.standing(), Standing::Current { .. }));
    follower.handle(Event::Tick, later + EPOCH_MS);
    assert_eq!(follower.standing(), Standing::Unconfirmed);
}

#[test]
fn a_statement_has_to_be_ones_own_and_of_this_time() {
    let mut follower = fresh();
    let actions = give(&mut follower, 0, head(1, START, 0));
    assert_eq!(rejected(&actions), Some(NamesCode::MessageInvalid));
    let actions = give(&mut follower, 0, head(9, START, 0));
    assert_eq!(rejected(&actions), Some(NamesCode::NotAWitness));
    let actions = give(&mut follower, 0, head(0, START + 2, 0));
    assert_eq!(rejected(&actions), Some(NamesCode::BlockFuture));
    assert!(follower.heads.is_empty());
}

#[test]
fn an_operation_is_tracked_until_it_is_final() {
    let operation = noted();
    let id = operation.id();
    let mut follower = fresh();
    let actions = follower.handle(Event::Submit(operation.clone()), START * EPOCH_MS);
    let sent = actions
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
        .count();
    assert_eq!(sent, 4);

    // A witness can say what it wants.
    let refused = Message::SubmitResult {
        operation: id,
        refused: Some(NamesCode::NameTaken),
    };
    give(&mut follower, 0, refused);
    assert_eq!(
        follower.tracked()[&id].witness_said,
        Some(NamesCode::NameTaken)
    );

    let actions = give(&mut follower, 0, blocks(ledger(operation.clone())));
    let decided = Action::Notify(Notice::Decided {
        operation: id,
        outcome: Outcome::Final(1),
    });
    assert!(actions.contains(&decided));
    assert!(follower.tracked().is_empty());
    // Submitted again, the answer is there at once.
    let actions = follower.handle(Event::Submit(operation), START * EPOCH_MS);
    assert_eq!(actions, vec![decided]);
}

#[test]
fn an_operation_that_lost_is_refused_for_good() {
    let mut follower = fresh();
    let mine = {
        let state = follower.chain().final_state();
        let last = START * EPOCH_MS + DAY_MS;
        sign_at(state, 0, "example.tur", register(2), last, &[&owner(2)])
    };
    let id = mine.id();
    follower.handle(Event::Submit(mine), START * EPOCH_MS);
    let theirs = named();
    let actions = give(&mut follower, 0, blocks(theirs));
    let refused = actions.iter().any(|action| {
        matches!(
            action,
            Action::Notify(Notice::Decided {
                operation,
                outcome: Outcome::Refused(error),
            }) if *operation == id && error.code == NamesCode::NameTaken
        )
    });
    assert!(refused, "{actions:?}");
}

#[test]
fn an_undecided_operation_is_sent_again() {
    let mut follower = fresh();
    let operation = noted();
    follower.handle(Event::Submit(operation), START * EPOCH_MS);
    let mut sent = |epoch: u64| {
        follower
            .handle(Event::Tick, epoch * EPOCH_MS)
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
    assert_eq!(sent(START + 1), 0);
    assert_eq!(sent(START + RESEND_EPOCHS), 4);
    assert_eq!(sent(START + RESEND_EPOCHS + 1), 0);
}

#[test]
fn a_follower_goes_on_where_it_stopped() {
    let mut follower = fresh();
    let mut saved = Saved::default();
    for action in give(&mut follower, 0, blocks(named())) {
        if let Action::Persist(stored) = action {
            saved.store(stored);
        }
    }
    assert_eq!((saved.finals.len(), saved.open.len()), (2, 1));
    let again = Follower::new(genesis(4), everybody(), &saved).expect("restarted");
    assert_eq!(again.chain().final_id(), follower.chain().final_id());
    let answer = again.resolve(&name("example.tur"));
    assert_eq!(answer.value, Some(shows(1)));
    let read = Snapshot::read(&again.snapshot().to_text().expect("written")).expect("read");
    assert_eq!(read.state, *follower.chain().final_state());
    assert_eq!(read.height, 2);
}

#[test]
fn a_source_has_to_be_a_witness() {
    let stranger = vec![witness(9).node_id()];
    let error = Follower::new(genesis(4), stranger, &Saved::default()).expect_err("a stranger");
    assert_eq!(error.code, NamesCode::NotAWitness);
}

#[test]
fn a_registration_is_kept_back_until_its_announcement_is_old_enough() {
    let mut follower = fresh();
    let empty = State::new(&genesis(4));
    let action = announce(&empty, "example.tur", 1);
    let announced = sign(&empty, "", action, &[&owner(1)]);
    let mine = sign(&empty, "example.tur", register(1), &[&owner(1)]);
    let shows_name = |actions: &[Action]| {
        actions.iter().any(|action| {
            matches!(
                action,
                Action::Send {
                    message: Message::Submit { operation },
                    ..
                } if operation.id() == mine.id()
            )
        })
    };
    let actions = follower.handle(Event::Submit(mine.clone()), START * EPOCH_MS);
    assert!(!shows_name(&actions));
    assert!(follower.tracked()[&mine.id()].is_held());
    // Whoever writes down what is held can go on with it after a restart.
    let kept: Vec<SignedOperation> = follower.held().into_iter().cloned().collect();
    assert_eq!(kept, std::slice::from_ref(&mine));
    let mut follower = fresh();
    assert!(follower.held().is_empty());
    for operation in kept {
        let actions = follower.handle(Event::Submit(operation), START * EPOCH_MS);
        assert!(!shows_name(&actions));
    }
    assert_eq!(follower.held(), [&mine]);
    for epoch in START + 1..START + 9 {
        let actions = follower.handle(Event::Tick, epoch * EPOCH_MS);
        assert!(!shows_name(&actions), "nobody announced it");
    }
    // The announcement is final now, and it was in a block long ago.
    let blocks = blocks(ledger(announced));
    let event = Event::Received {
        from: witness(0).node_id(),
        message: blocks,
    };
    follower.handle(event, (START + 9) * EPOCH_MS);
    let actions = follower.handle(Event::Tick, (START + 10) * EPOCH_MS);
    assert!(shows_name(&actions));
    assert!(!follower.tracked()[&mine.id()].is_held());
    assert!(follower.held().is_empty());
}

#[test]
fn a_name_expires_although_no_block_comes() {
    let mut follower = fresh();
    give(&mut follower, 0, blocks(named()));
    let subject = name("example.tur");
    assert_eq!(follower.resolve(&subject).value, Some(shows(1)));
    assert!(follower.renewable_by(&owner(1).key()).value.is_empty());
    let registered = 52 * EPOCH_MS;
    for (days, life, shown) in [
        (30, Life::Active, Some(shows(1))),
        (36, Life::Grace, None),
        (37, Life::Free, None),
    ] {
        follower.handle(Event::Tick, registered + days * DAY_MS);
        assert_eq!(follower.life(&subject).value, Some(life));
        assert_eq!(follower.resolve(&subject).value, shown);
        let renewable = follower.renewable_by(&owner(1).key()).value.len();
        assert_eq!(renewable, usize::from(life != Life::Free));
    }
}
