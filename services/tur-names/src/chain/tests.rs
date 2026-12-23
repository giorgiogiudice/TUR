// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

use super::*;
use crate::block::SignedBlock;
use crate::ids::Commitment;
use crate::op::SignedOperation;
use crate::testing::{block_after, certify, genesis, note};

/// A chain, and the blocks a test has made for it.
struct Builder {
    chain: Chain,
}

impl Builder {
    fn new() -> Builder {
        Builder {
            chain: Chain::new(genesis(4)),
        }
    }

    fn root(&self) -> (BlockId, u64) {
        (self.chain.final_id(), self.chain.final_height())
    }

    /// Adds a notarized block and applies the finality rule. Returns the block
    /// and its height, and the heights that became final.
    fn add(&mut self, parent: (BlockId, u64), epoch: u64) -> ((BlockId, u64), Vec<u64>) {
        let certified = self.make(parent, epoch, Vec::new());
        let id = certified.block.id();
        assert_eq!(self.chain.add_certified(&certified), Ok(true));
        ((id, parent.1 + 1), self.settle())
    }

    fn make(
        &self,
        parent: (BlockId, u64),
        epoch: u64,
        ops: Vec<SignedOperation>,
    ) -> CertifiedBlock {
        let block = block_after(&self.chain, parent.0, parent.1 + 1, epoch, ops);
        certify(self.chain.genesis(), block, epoch, 2)
    }

    fn settle(&mut self) -> Vec<u64> {
        let finals = self.chain.settle().expect("no contradiction");
        finals.iter().map(|block| block.height).collect()
    }
}

#[test]
fn three_consecutive_epochs_make_two_blocks_final() {
    let mut builder = Builder::new();
    let root = builder.root();
    let (one, finals) = builder.add(root, 5);
    assert!(finals.is_empty());
    let (two, finals) = builder.add(one, 6);
    assert!(finals.is_empty());
    let (three, finals) = builder.add(two, 7);
    assert_eq!(finals, vec![1, 2]);
    assert_eq!(builder.chain.final_id(), two.0);
    assert_eq!(builder.chain.final_at(1), Some(one.0));
    assert_eq!(builder.chain.final_time(), 6000);
    assert_eq!(builder.chain.tip(), three);
    // One more in a row makes one more final.
    let (_, finals) = builder.add(three, 8);
    assert_eq!(finals, vec![3]);
}

#[test]
fn a_gap_between_epochs_makes_nothing_final() {
    let mut builder = Builder::new();
    let root = builder.root();
    let (one, _) = builder.add(root, 5);
    let (two, _) = builder.add(one, 6);
    let (three, finals) = builder.add(two, 8);
    assert!(finals.is_empty());
    let (four, finals) = builder.add(three, 9);
    assert!(finals.is_empty());
    // 8, 9 and 10 are consecutive, and everything up to 9 is final.
    let (_, finals) = builder.add(four, 10);
    assert_eq!(finals, vec![1, 2, 3, 4]);
}

#[test]
fn the_genesis_block_counts_as_the_first_of_three() {
    let mut builder = Builder::new();
    let root = builder.root();
    let (one, _) = builder.add(root, 1);
    let (_, finals) = builder.add(one, 2);
    assert_eq!(finals, vec![1]);
}

#[test]
fn a_block_without_enough_votes_does_not_count() {
    let mut builder = Builder::new();
    let root = builder.root();
    let (one, _) = builder.add(root, 5);
    let (two, _) = builder.add(one, 6);
    let third = builder.make(two, 7, Vec::new());
    let genesis = Arc::clone(builder.chain.genesis());

    let mut weak = third.clone();
    weak.votes.pop();
    let error = builder.chain.add_certified(&weak).expect_err("two votes");
    assert_eq!(error.code, NamesCode::BlockUncertified);

    let open = OpenBlock::open(&third.block, &genesis).expect("good");
    let id = open.id();
    assert_eq!(builder.chain.add_block(open), Ok(Placed::Attached));
    assert!(!builder.chain.is_firm(&id));
    let first = third.votes[0].open(&genesis).expect("good");
    assert_eq!(builder.chain.add_vote(&first), Ok(true));
    // The same vote again does not count twice.
    assert_eq!(builder.chain.add_vote(&first), Ok(false));
    assert!(!builder.chain.is_firm(&id));
    assert!(builder.settle().is_empty());
    let second = third.votes[1].open(&genesis).expect("good");
    assert_eq!(builder.chain.add_vote(&second), Ok(true));
    assert!(builder.chain.is_firm(&id));
    assert_eq!(builder.settle(), vec![1, 2]);
}

#[test]
fn votes_that_come_first_wait_for_their_block() {
    let mut builder = Builder::new();
    let genesis = Arc::clone(builder.chain.genesis());
    let certified = builder.make(builder.root(), 5, Vec::new());
    for vote in &certified.votes {
        let vote = vote.open(&genesis).expect("good");
        assert_eq!(builder.chain.add_vote(&vote), Ok(true));
    }
    let open = OpenBlock::open(&certified.block, &genesis).expect("good");
    let id = open.id();
    assert_eq!(builder.chain.add_block(open), Ok(Placed::Attached));
    assert!(builder.chain.is_firm(&id));
}

#[test]
fn a_flood_of_votes_for_nothing_is_bounded() {
    let mut builder = Builder::new();
    let genesis = Arc::clone(builder.chain.genesis());
    let secret = crate::testing::witness(0);
    for number in 0..100u8 {
        let id = BlockId::from_bytes([number; 32]);
        let vote = SignedVote::sign(&secret, genesis.ledger(), 5 + u64::from(number), id)
            .and_then(|vote| vote.open(&genesis))
            .expect("signed");
        assert_eq!(builder.chain.add_vote(&vote), Ok(true));
    }
    assert_eq!(builder.chain.early_votes.len(), MAX_EARLY_VOTES);
}

#[test]
fn blocks_that_come_first_wait_for_their_parent() {
    // Built on a chain that has them, and given to another the other way
    // round.
    let mut source = Builder::new();
    let root = source.root();
    let mut blocks: Vec<CertifiedBlock> = Vec::new();
    let mut parent = root;
    for epoch in 5..=8 {
        let certified = source.make(parent, epoch, Vec::new());
        assert_eq!(source.chain.add_certified(&certified), Ok(true));
        parent = (certified.block.id(), parent.1 + 1);
        blocks.push(certified);
    }
    let mut late = Builder::new();
    for certified in blocks.iter().rev() {
        assert_eq!(late.chain.add_certified(certified), Ok(true));
    }
    assert_eq!(late.settle(), vec![1, 2, 3]);
    assert_eq!(late.chain.tip(), parent);
    assert!(late.chain.orphans.is_empty());
    // Nothing of it is new a second time.
    for certified in &blocks {
        assert_eq!(late.chain.add_certified(certified), Ok(false));
    }
}

#[test]
fn of_two_chains_the_longer_one_is_continued() {
    let mut builder = Builder::new();
    let root = builder.root();
    let (one, _) = builder.add(root, 5);
    let (other, _) = builder.add(root, 7);
    // Equally long: both may be continued, and the later one is preferred.
    assert_eq!(builder.chain.tip(), other);
    for (parent, epoch) in [(one, 8), (other, 9)] {
        let certified = builder.make(parent, epoch, Vec::new());
        let open = OpenBlock::open(&certified.block, builder.chain.genesis()).expect("good");
        let id = open.id();
        assert_eq!(builder.chain.add_block(open), Ok(Placed::Attached));
        assert!(builder.chain.extends_longest(&id));
    }
    // When one of them grows, the other is not continued any more.
    let (two, _) = builder.add(one, 10);
    assert_eq!(builder.chain.tip(), two);
    let certified = builder.make(other, 11, Vec::new());
    let open = OpenBlock::open(&certified.block, builder.chain.genesis()).expect("good");
    let id = open.id();
    assert_eq!(builder.chain.add_block(open), Ok(Placed::Attached));
    assert!(!builder.chain.extends_longest(&id));
}

#[test]
fn a_branch_ends_when_another_becomes_final() {
    let mut builder = Builder::new();
    let root = builder.root();
    let (other, _) = builder.add(root, 3);
    let after_other = builder.make(other, 9, Vec::new());
    let (one, _) = builder.add(root, 5);
    let (two, _) = builder.add(one, 6);
    let (_, finals) = builder.add(two, 7);
    assert_eq!(finals, vec![1, 2]);
    assert!(builder.chain.block(&other.0).is_none());
    // A proposal there is refused. A notarized block is no contradiction yet.
    let open = OpenBlock::open(&after_other.block, builder.chain.genesis()).expect("good");
    let error = builder.chain.add_block(open).expect_err("beside");
    assert_eq!(error.code, NamesCode::BlockWrongPlace);
    assert_eq!(builder.chain.add_certified(&after_other), Ok(true));
    assert!(builder.settle().is_empty());
    assert_eq!(builder.chain.conflict(), None);
}

#[test]
fn two_final_chains_stop_everything() {
    // This takes three witnesses that sign both.
    let mut other = Builder::new();
    let mut parent = other.root();
    let mut fork: Vec<CertifiedBlock> = Vec::new();
    for epoch in 10..=12 {
        let certified = other.make(parent, epoch, Vec::new());
        assert_eq!(other.chain.add_certified(&certified), Ok(true));
        parent = (certified.block.id(), parent.1 + 1);
        fork.push(certified);
    }

    let mut builder = Builder::new();
    let root = builder.root();
    let (one, _) = builder.add(root, 5);
    let (two, _) = builder.add(one, 6);
    builder.add(two, 7);
    assert_eq!(builder.chain.add_certified(&fork[0]), Ok(true));
    assert_eq!(builder.chain.add_certified(&fork[1]), Ok(true));
    let error = builder.chain.add_certified(&fork[2]).expect_err("final");
    assert_eq!(error.code, NamesCode::LedgerHalted);
    let conflict = builder.chain.conflict().expect("the proof");
    assert_eq!((conflict.height, conflict.ours), (2, two.0));
    assert_eq!(conflict.theirs, fork[1].block.id());
    assert_eq!(conflict.proof, fork[1..].to_vec());
    // Nothing is taken in after that, and the final blocks stay.
    let error = builder.chain.settle().expect_err("halted");
    assert_eq!(error.code, NamesCode::LedgerHalted);
    assert_eq!(builder.chain.final_id(), two.0);
}

#[test]
fn two_final_chains_that_arrive_together_are_noticed_as_well() {
    let mut builder = Builder::new();
    let root = builder.root();
    let mut one = root;
    let mut other = root;
    for (first, second) in [(5, 10), (6, 11), (7, 12)] {
        for (parent, epoch) in [(&mut one, first), (&mut other, second)] {
            let certified = builder.make(*parent, epoch, Vec::new());
            assert_eq!(builder.chain.add_certified(&certified), Ok(true));
            *parent = (certified.block.id(), parent.1 + 1);
        }
    }
    let error = builder.chain.settle().expect_err("both are final");
    assert_eq!(error.code, NamesCode::LedgerHalted);
    assert!(builder.chain.conflict().is_some());
    assert_eq!(builder.chain.final_height(), 0);
}

#[test]
fn a_block_has_to_fit_after_its_parent() {
    let mut builder = Builder::new();
    let root = builder.root();
    let (one, _) = builder.add(root, 5);
    for (height, epoch) in [(1, 6), (3, 6), (2, 5), (2, 4)] {
        let block = block_after(&builder.chain, one.0, height, epoch, Vec::new());
        let open = OpenBlock::open(&block, builder.chain.genesis()).expect("good");
        let error = builder.chain.add_block(open).expect_err("misplaced");
        assert_eq!(error.code, NamesCode::BlockWrongPlace, "{height} {epoch}");
    }
}

#[test]
fn the_operations_of_a_block_are_applied() {
    let mut builder = Builder::new();
    let operation = note(builder.chain.final_state(), 1);
    let first = builder.make(builder.root(), 5, vec![operation.clone()]);
    let id = first.block.id();
    assert_eq!(builder.chain.add_certified(&first), Ok(true));
    assert!(builder.chain.needs_burial(&id));
    let noted = Commitment::from_bytes([1; 32]);
    let state = builder.chain.state_after(&id).expect("in the tree");
    assert!(state.commitment(&noted).is_some());
    assert_eq!(builder.chain.final_state().commitment(&noted), None);
    let (two, _) = builder.add((id, 1), 6);
    let certified = builder.make(two, 7, Vec::new());
    assert_eq!(builder.chain.add_certified(&certified), Ok(true));
    let finals = builder.chain.settle().expect("no contradiction");
    assert_eq!(finals[0].operations, vec![operation.id()]);
    let record = builder.chain.final_state().commitment(&noted);
    let record = record.expect("final");
    assert_eq!((record.at, record.height), (5000, 1));
    // What is not final yet has no operation, so nothing has to follow it.
    let tip = builder.chain.tip().0;
    assert!(!builder.chain.needs_burial(&tip));
}

#[test]
fn a_block_with_an_invalid_operation_or_result_is_refused() {
    let mut builder = Builder::new();
    let genesis = Arc::clone(builder.chain.genesis());
    let operation = note(builder.chain.final_state(), 1);
    let good = builder.make(builder.root(), 5, vec![operation.clone()]);
    let block = OpenBlock::open(&good.block, &genesis).expect("good");
    let secret = crate::testing::witness(crate::testing::leader(&genesis, 5));
    let mut content = block.block().clone();

    // The same operation twice.
    content.ops.push(operation);
    let twice = SignedBlock::sign(&secret, &content).expect("signed");
    let open = OpenBlock::open(&twice, &genesis).expect("good signatures");
    let error = builder.chain.add_block(open).expect_err("twice");
    assert_eq!(error.code, NamesCode::BlockInvalidOperation);

    // Another result, with and without operations.
    content.ops.pop();
    content.state = builder.chain.final_state_hash();
    let wrong = SignedBlock::sign(&secret, &content).expect("signed");
    let open = OpenBlock::open(&wrong, &genesis).expect("good signatures");
    let error = builder.chain.add_block(open).expect_err("another result");
    assert_eq!(error.code, NamesCode::BlockStateMismatch);
    content.ops.clear();
    content.state = StateHash::from_bytes([1; 32]);
    let wrong = SignedBlock::sign(&secret, &content).expect("signed");
    let open = OpenBlock::open(&wrong, &genesis).expect("good signatures");
    let error = builder.chain.add_block(open).expect_err("another result");
    assert_eq!(error.code, NamesCode::BlockStateMismatch);
}

#[test]
fn a_chain_is_restored_from_what_was_stored() {
    let mut builder = Builder::new();
    let operation = note(builder.chain.final_state(), 1);
    let first = builder.make(builder.root(), 5, vec![operation]);
    assert_eq!(builder.chain.add_certified(&first), Ok(true));
    let mut parent = (first.block.id(), 1);
    for epoch in 6..=9 {
        parent = builder.add(parent, epoch).0;
    }
    let chain = &builder.chain;
    assert_eq!((chain.final_height(), chain.tip().1), (4, 5));
    let genesis = Arc::clone(chain.genesis());
    let restored = Chain::restore(Arc::clone(&genesis), chain.finals(), &chain.open_blocks())
        .expect("restored");
    assert_eq!(restored.final_id(), chain.final_id());
    assert_eq!(restored.final_state_hash(), chain.final_state_hash());
    assert_eq!(restored.tip(), chain.tip());

    // One final block is missing.
    let error = Chain::restore(genesis, &chain.finals()[1..], &[]).expect_err("a gap");
    assert_eq!(error.code, NamesCode::StateInvalid);
}

#[test]
fn an_answer_has_what_is_missing_and_no_more() {
    let mut builder = Builder::new();
    let mut parent = builder.root();
    for epoch in 1..=70 {
        parent = builder.add(parent, epoch).0;
    }
    assert_eq!(builder.chain.final_height(), 69);
    let (blocks, more) = builder.chain.blocks_after(0);
    assert!(more);
    assert_eq!(blocks.len(), MAX_BLOCKS);
    let (blocks, more) = builder.chain.blocks_after(60);
    assert!(!more);
    assert_eq!(blocks.len(), 10);
    assert_eq!(blocks[9].block.id(), parent.0);
    assert_eq!(builder.chain.blocks_after(69).0.len(), 1);
    assert_eq!(builder.chain.blocks_after(u64::MAX).0.len(), 1);
}

#[test]
fn old_proposals_that_nobody_wanted_are_forgotten() {
    let mut builder = Builder::new();
    let root = builder.root();
    let (one, _) = builder.add(root, 5);
    let certified = builder.make(one, 7, Vec::new());
    let open = OpenBlock::open(&certified.block, builder.chain.genesis()).expect("good");
    let id = open.id();
    assert_eq!(builder.chain.add_block(open), Ok(Placed::Attached));
    builder.chain.forget_before(7);
    assert!(builder.chain.block(&id).is_some());
    builder.chain.forget_before(8);
    assert!(builder.chain.block(&id).is_none());
    // What is notarized stays, and what was forgotten can come back.
    assert!(builder.chain.is_firm(&one.0));
    assert_eq!(builder.chain.add_certified(&certified), Ok(true));
    assert!(builder.chain.is_firm(&id));
}

#[test]
fn a_notarized_block_from_the_future_waits_for_its_time() {
    let mut builder = Builder::new();
    let certified = builder.make(builder.root(), 9, Vec::new());
    let id = certified.block.id();
    builder.chain.set_horizon(8);
    let error = builder.chain.add_certified(&certified).expect_err("early");
    assert_eq!(error.code, NamesCode::BlockFuture);
    assert!(!builder.chain.knows(&id));
    builder.chain.set_horizon(9);
    assert_eq!(builder.chain.add_certified(&certified), Ok(true));
    assert!(builder.chain.is_firm(&id));
}
