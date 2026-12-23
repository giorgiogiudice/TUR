// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

use super::*;
use crate::block::CertifiedBlock;
use crate::op::Action as Change;
use crate::owner::OwnerSpec;
use crate::testing::{EPOCH_MS, block_after, certify, genesis, name, owner, sign, site, witness};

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

fn registration(subject: &str) -> SignedOperation {
    let action = Change::Register {
        owner: OwnerSpec::single(owner(1).key()),
        target: Some(site(1)),
    };
    let chain = Chain::new(genesis(4));
    sign(chain.final_state(), subject, action, &[&owner(1)])
}

/// Three notarized blocks in a row, with an operation in the first.
fn ledger(operation: SignedOperation) -> Vec<CertifiedBlock> {
    let genesis = genesis(4);
    let mut chain = Chain::new(Arc::clone(&genesis));
    let mut parent = chain.final_id();
    let mut blocks: Vec<CertifiedBlock> = Vec::new();
    let mut operations = vec![operation];
    for height in 1..=3 {
        let epoch = 50 + height;
        let ops = std::mem::take(&mut operations);
        let block = block_after(&chain, parent, height, epoch, ops);
        let certified = certify(&genesis, block, epoch, 2);
        assert_eq!(chain.add_certified(&certified), Ok(true));
        parent = certified.block.id();
        blocks.push(certified);
    }
    blocks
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
        epoch,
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
    let operation = registration("example.tur");
    let good = ledger(operation);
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
    assert_eq!(answer.value, Some(site(1)));
    assert_eq!((answer.height, answer.at), (2, 52 * EPOCH_MS));
    // One witness gave all of it, so nobody knows whether it is all.
    assert_eq!(answer.standing, Standing::Unconfirmed);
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
    // One that claims more can be lying. Two cannot both.
    give(&mut follower, 3, head(3, START, 1_000_000));
    assert_eq!(follower.standing(), Standing::Current { as_of });
    give(&mut follower, 2, head(2, START, 7));
    assert_eq!(follower.standing(), Standing::Behind { blocks: 7 });
    assert_eq!(follower.standing().code(), Some(NamesCode::Behind));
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
    let operation = registration("example.tur");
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
        let action = Change::Register {
            owner: OwnerSpec::single(owner(2).key()),
            target: None,
        };
        let state = follower.chain().final_state();
        sign(state, "example.tur", action, &[&owner(2)])
    };
    let id = mine.id();
    follower.handle(Event::Submit(mine), START * EPOCH_MS);
    let theirs = ledger(registration("example.tur"));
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
    let operation = registration("example.tur");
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
    for action in give(
        &mut follower,
        0,
        blocks(ledger(registration("example.tur"))),
    ) {
        if let Action::Persist(stored) = action {
            saved.store(stored);
        }
    }
    assert_eq!((saved.finals.len(), saved.open.len()), (2, 1));
    let again = Follower::new(genesis(4), everybody(), &saved).expect("restarted");
    assert_eq!(again.chain().final_id(), follower.chain().final_id());
    let answer = again.resolve(&name("example.tur"));
    assert_eq!(answer.value, Some(site(1)));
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
