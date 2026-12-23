// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The tree of blocks, which of them are notarized, and which are final.
//!
//! These are the rules of Streamlet (Chan and Shi, 2020), unchanged:
//!
//! * A block with votes of at least two thirds of the witnesses is
//!   **notarized**. The proposal is the vote of its proposer. A chain is
//!   notarized if all its blocks are.
//! * If a notarized chain has three adjacent blocks with consecutive epochs,
//!   the chain **up to and including the second of them is final**.
//!
//! A witness and a follower use the same [`Chain`]. It checks everything
//! itself: the signatures, the votes, the place of a block, every operation
//! and the state hash.
//!
//! # What is kept
//!
//! All final blocks with their votes, the state after the last one, and the
//! tree of what comes after it with the state after each block. When a block
//! becomes final, everything that does not descend from it is dropped from the
//! tree. Notarized blocks among that are kept in a small list of side
//! branches, for the one purpose of noticing the impossible:
//!
//! # Two final blocks that contradict each other
//!
//! If a third of the witnesses or more is dishonest, there can be two chains
//! that are both final. Then the chain keeps the proof ([`Conflict`]) and
//! refuses everything from then on, with [`NamesCode::LedgerHalted`].
//! It notices a contradiction only if somebody shows it both chains.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tur_network::NodeId;

use crate::block::{CertifiedBlock, Genesis, OpenBlock, OpenVote, SignedVote};
use crate::codes::{NamesCode, NamesError};
use crate::ids::{BlockId, OpId, StateHash};
use crate::state::State;

/// The most blocks that wait for their parent.
pub const MAX_ORPHANS: usize = 128;

/// The most votes of one witness that wait for their block.
pub const MAX_EARLY_VOTES: usize = 32;

/// The most notarized blocks beside the final chain that are remembered.
pub const MAX_SIDE: usize = 256;

/// The most blocks in one answer.
pub const MAX_BLOCKS: usize = 64;

/// The most bytes the blocks of one answer have as JSON, unless a single
/// block has more.
pub const MAX_BLOCKS_BYTES: usize = 512 * 1024;

/// Where a block is and what the names are after it.
#[derive(Debug, Clone)]
struct Point {
    id: BlockId,
    height: u64,
    epoch: u64,
    hash: StateHash,
    state: Arc<State>,
}

#[derive(Debug)]
struct Node {
    open: OpenBlock,
    state: Arc<State>,
    /// By voter. The proposer is not among them.
    votes: BTreeMap<NodeId, SignedVote>,
}

impl Node {
    fn height(&self) -> u64 {
        self.open.block().height
    }

    fn parent(&self) -> BlockId {
        self.open.block().parent
    }

    fn certified(&self) -> CertifiedBlock {
        CertifiedBlock {
            block: self.open.signed().clone(),
            votes: self.votes.values().cloned().collect(),
        }
    }
}

/// A notarized block that is not on the final chain.
#[derive(Debug)]
struct Side {
    parent: BlockId,
    height: u64,
    epoch: u64,
    certified: CertifiedBlock,
}

/// A block that became final.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinalBlock {
    /// The block.
    pub id: BlockId,
    /// Its height.
    pub height: u64,
    /// Its epoch.
    pub epoch: u64,
    /// Its operations, in order.
    pub operations: Vec<OpId>,
}

/// The proof that a third of the witnesses or more broke the rules: a block
/// that is final by the rule, and contradicts one that is final here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Conflict {
    /// The block that is final here.
    pub ours: BlockId,
    /// Its height.
    pub height: u64,
    /// The block that would be final as well.
    pub theirs: BlockId,
    /// That block and the one after it, with their votes. The epoch of the
    /// one before is the one before the epoch of the first.
    pub proof: Vec<CertifiedBlock>,
}

/// What happened to a block that was added.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placed {
    /// It is in the tree now.
    Attached,
    /// Its parent is not here, so it waits.
    Orphan,
    /// It was here already.
    Known,
}

/// The blocks of one ledger as one computer knows them.
#[derive(Debug)]
pub struct Chain {
    genesis: Arc<Genesis>,
    /// From height 1.
    finals: Vec<CertifiedBlock>,
    /// The identifier and epoch of each final block, from height 0.
    places: Vec<(BlockId, u64)>,
    /// The last final block.
    root: Point,
    /// Valid blocks that descend from the root.
    tree: BTreeMap<BlockId, Node>,
    /// The blocks of the tree that are the end of a notarized chain.
    firm: BTreeSet<BlockId>,
    orphans: BTreeMap<BlockId, OpenBlock>,
    early_votes: BTreeMap<(NodeId, u64, BlockId), SignedVote>,
    side: BTreeMap<BlockId, Side>,
    conflict: Option<Conflict>,
    /// The last epoch that is not in the future.
    horizon: u64,
}

fn halted() -> NamesError {
    NamesError::new(
        NamesCode::LedgerHalted,
        "two final blocks contradict each other",
    )
}

fn misplaced(detail: &str) -> NamesError {
    NamesError::new(NamesCode::BlockWrongPlace, detail)
}

impl Chain {
    /// A ledger with nothing but its genesis document.
    pub fn new(genesis: Arc<Genesis>) -> Chain {
        let state = State::new(&genesis);
        let root = Point {
            id: genesis.ledger().genesis_block(),
            height: 0,
            epoch: 0,
            hash: state.hash(),
            state: Arc::new(state),
        };
        Chain {
            genesis,
            finals: Vec::new(),
            places: vec![(root.id, 0)],
            root,
            tree: BTreeMap::new(),
            firm: BTreeSet::new(),
            orphans: BTreeMap::new(),
            early_votes: BTreeMap::new(),
            side: BTreeMap::new(),
            conflict: None,
            horizon: u64::MAX,
        }
    }

    /// Sets the last epoch a notarized block may have. One from a later epoch
    /// is refused until its time comes.
    ///
    /// The votes prove that a block is notarized, not that its time is right.
    /// Whoever controls enough witnesses could run through years of deadlines
    /// in a second.
    pub fn set_horizon(&mut self, epoch: u64) {
        self.horizon = epoch;
    }

    /// The chain from what was stored: the final blocks, oldest first, and
    /// the notarized blocks after them.
    ///
    /// Everything is checked again but one thing: that the last final block
    /// was final. What proved it is among the later blocks, which may have been
    /// lost.
    ///
    /// # Errors
    ///
    /// [`NamesCode::StateInvalid`] if a final block is not valid or not in its
    /// place. Later blocks that are not valid are left out.
    pub fn restore(
        genesis: Arc<Genesis>,
        finals: &[CertifiedBlock],
        open: &[CertifiedBlock],
    ) -> Result<Chain, NamesError> {
        let mut chain = Chain::new(genesis);
        for certified in finals {
            let damaged =
                |error: NamesError| NamesError::new(NamesCode::StateInvalid, error.to_string());
            let (block, _) = certified.open(&chain.genesis).map_err(damaged)?;
            if block.block().parent != chain.root.id {
                return Err(damaged(misplaced("a final block is missing")));
            }
            let state = chain.execute(&chain.root, &block).map_err(damaged)?;
            chain.advance_root(&block, state, certified.clone());
        }
        for certified in open {
            // Those that are final by now are known, and others may be too old.
            let _ = chain.add_certified(certified);
        }
        chain.settle()?;
        Ok(chain)
    }

    /// The genesis document.
    pub fn genesis(&self) -> &Arc<Genesis> {
        &self.genesis
    }

    /// The height of the last final block.
    pub fn final_height(&self) -> u64 {
        self.root.height
    }

    /// The last final block.
    pub fn final_id(&self) -> BlockId {
        self.root.id
    }

    /// The time of the ledger: that of the last final block, in Unix
    /// milliseconds.
    pub fn final_time(&self) -> u64 {
        self.genesis.time_of(self.root.epoch)
    }

    /// The names after the last final block.
    pub fn final_state(&self) -> &State {
        &self.root.state
    }

    /// The hash of the names after the last final block.
    pub fn final_state_hash(&self) -> StateHash {
        self.root.hash
    }

    /// The final block of a height. Height 0 is the genesis block.
    pub fn final_at(&self, height: u64) -> Option<BlockId> {
        self.place(height).map(|(id, _)| id)
    }

    /// The final blocks from height 1, with their votes.
    pub fn finals(&self) -> &[CertifiedBlock] {
        &self.finals
    }

    /// The proof of a contradiction, if there is one.
    pub fn conflict(&self) -> Option<&Conflict> {
        self.conflict.as_ref()
    }

    /// The names after a block, if it is the last final one or after it.
    pub fn state_after(&self, id: &BlockId) -> Option<&State> {
        self.point(id).map(|(_, _, state)| state.as_ref())
    }

    /// The hash of the names after a block, as [`Chain::state_after`].
    pub fn state_hash_after(&self, id: &BlockId) -> Option<StateHash> {
        if *id == self.root.id {
            return Some(self.root.hash);
        }
        self.tree.get(id).map(|node| node.open.block().state)
    }

    /// A block of the tree.
    pub fn block(&self, id: &BlockId) -> Option<&OpenBlock> {
        self.tree.get(id).map(|node| &node.open)
    }

    /// Whether a block is final, in the tree or waiting for its parent.
    pub fn knows(&self, id: &BlockId) -> bool {
        self.tree.contains_key(id)
            || self.orphans.contains_key(id)
            || self.side.contains_key(id)
            || self.places.iter().rev().any(|(known, _)| known == id)
    }

    /// Whether a block is the last final one or the end of a notarized chain
    /// after it.
    pub fn is_firm(&self, id: &BlockId) -> bool {
        *id == self.root.id || self.firm.contains(id)
    }

    /// The ends of notarized chains after the last final block, for whoever
    /// wants to notice a change.
    pub fn firm(&self) -> &BTreeSet<BlockId> {
        &self.firm
    }

    /// The end of a longest notarized chain, and its height. Of several, the
    /// one with the highest epoch, and then the lowest identifier.
    pub fn tip(&self) -> (BlockId, u64) {
        let mut best = (self.root.height, self.root.epoch, self.root.id);
        for id in &self.firm {
            let Some(node) = self.tree.get(id) else {
                continue;
            };
            let (height, epoch) = (node.height(), node.open.block().epoch);
            if (height, epoch) > (best.0, best.1) {
                best = (height, epoch, *id);
            }
        }
        (best.2, best.0)
    }

    /// Whether a block of the tree continues a longest notarized chain.
    pub fn extends_longest(&self, id: &BlockId) -> bool {
        let Some(node) = self.tree.get(id) else {
            return false;
        };
        self.is_firm(&node.parent()) && node.height() == self.tip().1 + 1
    }

    /// Whether there is an operation between the last final block and a block
    /// of the tree, which needs more blocks after it to become final.
    pub fn needs_burial(&self, tip: &BlockId) -> bool {
        let mut current = *tip;
        while let Some(node) = self.tree.get(&current) {
            if !node.open.operations().is_empty() {
                return true;
            }
            current = node.parent();
        }
        false
    }

    /// Adds a block that somebody proposed.
    ///
    /// # Errors
    ///
    /// [`NamesCode::BlockWrongPlace`], [`NamesCode::BlockInvalidOperation`],
    /// [`NamesCode::BlockStateMismatch`]; [`NamesCode::LedgerHalted`].
    pub fn add_block(&mut self, open: OpenBlock) -> Result<Placed, NamesError> {
        if self.conflict.is_some() {
            return Err(halted());
        }
        let id = open.id();
        if self.knows(&id) {
            return Ok(Placed::Known);
        }
        if open.block().height <= self.root.height {
            return Err(misplaced("it is not after the last final block"));
        }
        let parent = open.block().parent;
        if self.point(&parent).is_none() {
            let older = open.block().height == self.root.height + 1
                || self.side.contains_key(&parent)
                || self.places.iter().rev().any(|(known, _)| *known == parent);
            if older {
                return Err(misplaced("it is on a branch beside the final chain"));
            }
            self.keep_orphan(open);
            return Ok(Placed::Orphan);
        }
        self.attach(open)?;
        // Whoever waited for it can be attached now, and so on.
        let mut arrived = vec![id];
        while let Some(parent) = arrived.pop() {
            let waiting: Vec<BlockId> = self
                .orphans
                .values()
                .filter(|orphan| orphan.block().parent == parent)
                .map(OpenBlock::id)
                .collect();
            for id in waiting {
                if let Some(orphan) = self.orphans.remove(&id)
                    && self.attach(orphan).is_ok()
                {
                    arrived.push(id);
                }
            }
        }
        self.refresh();
        Ok(Placed::Attached)
    }

    /// Adds a vote. Returns whether it is new and for a block that is not
    /// final yet. A vote for a block that is not here waits for it.
    ///
    /// # Errors
    ///
    /// [`NamesCode::VoteInvalid`] if the block has another epoch;
    /// [`NamesCode::LedgerHalted`].
    pub fn add_vote(&mut self, vote: &OpenVote) -> Result<bool, NamesError> {
        if self.conflict.is_some() {
            return Err(halted());
        }
        if let Some(node) = self.tree.get_mut(&vote.block) {
            let block = node.open.block();
            if block.epoch != vote.epoch {
                return Err(NamesError::new(
                    NamesCode::VoteInvalid,
                    format!("for epoch {}, the block has {}", vote.epoch, block.epoch),
                ));
            }
            // The proposal was the vote of the proposer.
            if block.proposer == vote.voter || node.votes.contains_key(&vote.voter) {
                return Ok(false);
            }
            node.votes.insert(vote.voter, vote.signed.clone());
            self.refresh();
            return Ok(true);
        }
        if vote.epoch <= self.root.epoch {
            return Ok(false);
        }
        let key = (vote.voter, vote.epoch, vote.block);
        let new = self.early_votes.insert(key, vote.signed.clone()).is_none();
        let of_voter = (vote.voter, 0, BlockId::from_bytes([0; 32]))
            ..=(vote.voter, u64::MAX, BlockId::from_bytes([255; 32]));
        let mut waiting = self.early_votes.range(of_voter).map(|(key, _)| *key);
        let oldest = waiting.next();
        // One was the oldest, so this many more are too many.
        if waiting.count() >= MAX_EARLY_VOTES
            && let Some(oldest) = oldest
        {
            self.early_votes.remove(&oldest);
        }
        Ok(new)
    }

    /// Adds a block together with the proof that it is notarized. Nothing of
    /// it is believed before all of it is checked. Returns whether anything of
    /// it was new.
    ///
    /// # Errors
    ///
    /// Those of [`CertifiedBlock::open`] and [`Chain::add_block`], and
    /// [`NamesCode::BlockFuture`] beyond [`Chain::set_horizon`].
    pub fn add_certified(&mut self, certified: &CertifiedBlock) -> Result<bool, NamesError> {
        if self.conflict.is_some() {
            return Err(halted());
        }
        let id = certified.block.id();
        if self.firm.contains(&id)
            || self.side.contains_key(&id)
            || self.places.iter().rev().any(|(known, _)| *known == id)
        {
            return Ok(false);
        }
        let (block, votes) = certified.open(&self.genesis)?;
        let epoch = block.block().epoch;
        if epoch > self.horizon {
            return Err(NamesError::new(
                NamesCode::BlockFuture,
                format!(
                    "for epoch {epoch}, and {} is the last to count",
                    self.horizon
                ),
            ));
        }
        let parent = block.block().parent;
        let height = block.block().height;
        let on_final =
            height > 0 && height <= self.root.height && self.final_at(height - 1) == Some(parent);
        let beside = on_final || self.side.contains_key(&parent);
        if beside {
            self.add_side(&block, certified.clone())?;
            return Ok(true);
        }
        self.add_block(block)?;
        let mut new = false;
        for vote in &votes {
            new |= self.add_vote(vote)?;
        }
        Ok(new)
    }

    /// Applies the finality rule. Returns the blocks that became final, oldest
    /// first.
    ///
    /// Whoever adds blocks or votes calls this afterwards.
    ///
    /// # Errors
    ///
    /// [`NamesCode::LedgerHalted`] if two final blocks contradict each other.
    pub fn settle(&mut self) -> Result<Vec<FinalBlock>, NamesError> {
        if self.conflict.is_some() {
            return Err(halted());
        }
        // The second of three blocks, and the third.
        let mut decided: Vec<(BlockId, BlockId)> = Vec::new();
        for third in &self.firm {
            let Some(last) = self.tree.get(third) else {
                continue;
            };
            let second = last.parent();
            let Some(middle) = self.tree.get(&second) else {
                // The root, which is final already.
                continue;
            };
            let Some((_, first_epoch, _)) = self.point(&middle.parent()) else {
                continue;
            };
            let epoch = middle.open.block().epoch;
            if first_epoch + 1 == epoch && epoch + 1 == last.open.block().epoch {
                decided.push((second, *third));
            }
        }
        let highest = decided
            .iter()
            .max_by_key(|(second, _)| self.tree.get(second).map_or(0, Node::height))
            .copied();
        let Some((best, _)) = highest else {
            return Ok(Vec::new());
        };
        // From the block to the root, and then the other way round.
        let mut path: Vec<BlockId> = Vec::new();
        let mut current = best;
        while let Some(node) = self.tree.get(&current) {
            path.push(current);
            current = node.parent();
        }
        path.reverse();
        if let Some(&(second, third)) = decided.iter().find(|(second, _)| !path.contains(second)) {
            let proof: Vec<CertifiedBlock> = [second, third]
                .iter()
                .filter_map(|id| self.tree.get(id).map(Node::certified))
                .collect();
            let height = self.tree.get(&second).map_or(0, Node::height);
            return Err(self.halt(second, height, best, proof));
        }

        let mut finals: Vec<FinalBlock> = Vec::new();
        for id in &path {
            let Some(node) = self.tree.remove(id) else {
                continue;
            };
            let certified = node.certified();
            finals.push(FinalBlock {
                id: *id,
                height: node.height(),
                epoch: node.open.block().epoch,
                operations: node
                    .open
                    .operations()
                    .iter()
                    .map(|operation| operation.id())
                    .collect(),
            });
            self.advance_root(&node.open, node.state, certified);
        }
        self.prune()?;
        self.refresh();
        Ok(finals)
    }

    /// Forgets proposals of epochs before this one that nobody continued and
    /// that did not get enough votes, and old votes that wait for a block.
    ///
    /// If one of them was notarized after all, it comes back with its votes
    /// from whoever knows that.
    pub fn forget_before(&mut self, epoch: u64) {
        let parents: BTreeSet<BlockId> = self.tree.values().map(Node::parent).collect();
        let firm = &self.firm;
        self.tree.retain(|id, node| {
            node.open.block().epoch >= epoch || firm.contains(id) || parents.contains(id)
        });
        self.orphans
            .retain(|_, orphan| orphan.block().epoch >= epoch);
        self.early_votes.retain(|key, _| key.1 >= epoch);
    }

    /// The notarized blocks after the last final one, parents first.
    pub fn open_blocks(&self) -> Vec<CertifiedBlock> {
        self.firm_nodes().map(Node::certified).collect()
    }

    /// What somebody who has the final blocks up to a height is missing, in
    /// the order in which it can be added, and whether there is more.
    pub fn blocks_after(&self, height: u64) -> (Vec<CertifiedBlock>, bool) {
        let start = usize::try_from(height).unwrap_or(usize::MAX);
        let finals = self.finals.iter().skip(start).cloned();
        let open = self.firm_nodes().map(Node::certified);
        let mut blocks: Vec<CertifiedBlock> = Vec::new();
        let mut bytes = 0usize;
        for certified in finals.chain(open) {
            let size = serde_json::to_string(&certified).map_or(0, |text| text.len());
            bytes = bytes.saturating_add(size);
            if !blocks.is_empty() && (blocks.len() >= MAX_BLOCKS || bytes > MAX_BLOCKS_BYTES) {
                return (blocks, true);
            }
            blocks.push(certified);
        }
        (blocks, false)
    }

    /// The nodes of notarized chains, lower ones first.
    fn firm_nodes(&self) -> impl Iterator<Item = &Node> {
        let mut nodes: Vec<&Node> = self
            .firm
            .iter()
            .filter_map(|id| self.tree.get(id))
            .collect();
        nodes.sort_by_key(|node| node.height());
        nodes.into_iter()
    }

    fn place(&self, height: u64) -> Option<(BlockId, u64)> {
        let index = usize::try_from(height).ok()?;
        self.places.get(index).copied()
    }

    /// The height, epoch and state of the root or a block of the tree.
    fn point(&self, id: &BlockId) -> Option<(u64, u64, &Arc<State>)> {
        if *id == self.root.id {
            return Some((self.root.height, self.root.epoch, &self.root.state));
        }
        self.tree
            .get(id)
            .map(|node| (node.height(), node.open.block().epoch, &node.state))
    }

    fn keep_orphan(&mut self, open: OpenBlock) {
        if self.orphans.len() >= MAX_ORPHANS {
            let oldest = self
                .orphans
                .values()
                .min_by_key(|orphan| orphan.block().epoch)
                .map(OpenBlock::id);
            if let Some(oldest) = oldest {
                self.orphans.remove(&oldest);
            }
        }
        self.orphans.insert(open.id(), open);
    }

    /// The state after a block, if the block is valid after its parent.
    fn execute(&self, parent: &Point, open: &OpenBlock) -> Result<Arc<State>, NamesError> {
        let block = open.block();
        if block.height != parent.height + 1 {
            return Err(misplaced("its height is not one more than its parent's"));
        }
        if block.epoch <= parent.epoch {
            return Err(misplaced("its epoch is not after its parent's"));
        }
        let mismatch = || {
            NamesError::new(
                NamesCode::BlockStateMismatch,
                format!("block {} states another result", open.id()),
            )
        };
        if open.operations().is_empty() {
            return if block.state == parent.hash {
                Ok(Arc::clone(&parent.state))
            } else {
                Err(mismatch())
            };
        }
        let at = self.genesis.time_of(block.epoch);
        let mut state = State::clone(&parent.state);
        for operation in open.operations() {
            state.apply(operation, at, block.height).map_err(|error| {
                NamesError::new(NamesCode::BlockInvalidOperation, error.to_string())
            })?;
        }
        if state.hash() != block.state {
            return Err(mismatch());
        }
        Ok(Arc::new(state))
    }

    /// Puts a block whose parent is here into the tree, if it is valid, with
    /// the votes that waited for it.
    fn attach(&mut self, open: OpenBlock) -> Result<(), NamesError> {
        let parent = open.block().parent;
        let (Some((height, epoch, state)), Some(hash)) =
            (self.point(&parent), self.state_hash_after(&parent))
        else {
            return Err(misplaced("its parent is not known"));
        };
        let point = Point {
            id: parent,
            height,
            epoch,
            hash,
            state: Arc::clone(state),
        };
        let state = self.execute(&point, &open)?;
        let (id, epoch, proposer) = (open.id(), open.block().epoch, open.block().proposer);
        let mut votes: BTreeMap<NodeId, SignedVote> = BTreeMap::new();
        for witness in self.genesis.witnesses() {
            if let Some(vote) = self.early_votes.remove(&(*witness, epoch, id))
                && *witness != proposer
            {
                votes.insert(*witness, vote);
            }
        }
        self.tree.insert(id, Node { open, state, votes });
        Ok(())
    }

    /// Finds out again which blocks are the end of a notarized chain.
    fn refresh(&mut self) {
        let quorum = self.genesis.quorum();
        let mut nodes: Vec<(&BlockId, &Node)> = self.tree.iter().collect();
        nodes.sort_by_key(|(_, node)| node.height());
        let mut firm: BTreeSet<BlockId> = BTreeSet::new();
        for (id, node) in nodes {
            let parent = node.parent();
            let grounded = parent == self.root.id || firm.contains(&parent);
            // The proposer and those who voted.
            if grounded && node.votes.len() + 1 >= quorum {
                firm.insert(*id);
            }
        }
        self.firm = firm;
    }

    fn advance_root(&mut self, open: &OpenBlock, state: Arc<State>, certified: CertifiedBlock) {
        let block = open.block();
        self.root = Point {
            id: open.id(),
            height: block.height,
            epoch: block.epoch,
            hash: block.state,
            state,
        };
        self.places.push((open.id(), block.epoch));
        self.finals.push(certified);
    }

    /// Drops what does not descend from the root. What was notarized goes to
    /// the side branches.
    fn prune(&mut self) -> Result<(), NamesError> {
        let mut order: Vec<(u64, BlockId)> = self
            .tree
            .iter()
            .map(|(id, node)| (node.height(), *id))
            .collect();
        order.sort_unstable();
        let mut kept: BTreeSet<BlockId> = BTreeSet::from([self.root.id]);
        for (_, id) in order {
            let Some(parent) = self.tree.get(&id).map(Node::parent) else {
                continue;
            };
            if kept.contains(&parent) {
                kept.insert(id);
            } else if let Some(node) = self.tree.remove(&id)
                && self.firm.contains(&id)
            {
                self.add_side(&node.open, node.certified())?;
            }
        }
        let (height, epoch) = (self.root.height, self.root.epoch);
        self.orphans
            .retain(|_, orphan| orphan.block().height > height);
        self.early_votes.retain(|key, _| key.1 > epoch);
        Ok(())
    }

    /// Remembers a notarized block beside the final chain, and looks whether
    /// it makes the one before it final.
    fn add_side(&mut self, open: &OpenBlock, certified: CertifiedBlock) -> Result<(), NamesError> {
        if self.side.len() >= MAX_SIDE {
            let lowest = self
                .side
                .iter()
                .min_by_key(|(_, side)| side.height)
                .map(|(id, _)| *id);
            if let Some(lowest) = lowest {
                self.side.remove(&lowest);
            }
        }
        let block = open.block();
        let side = Side {
            parent: block.parent,
            height: block.height,
            epoch: block.epoch,
            certified,
        };
        self.side.insert(open.id(), side);

        let Some(middle) = self.side.get(&block.parent) else {
            return Ok(());
        };
        let before = self.side.get(&middle.parent).map(|first| first.epoch);
        let before = before.or_else(|| {
            self.place(middle.height.saturating_sub(1))
                .filter(|(id, _)| *id == middle.parent)
                .map(|(_, epoch)| epoch)
        });
        let consecutive = before.is_some_and(|first| first + 1 == middle.epoch)
            && middle.epoch + 1 == block.epoch;
        if !consecutive {
            return Ok(());
        }
        let theirs = block.parent;
        let height = middle.height;
        let proof: Vec<CertifiedBlock> = [&theirs, &open.id()]
            .into_iter()
            .filter_map(|id| self.side.get(id).map(|side| side.certified.clone()))
            .collect();
        // Beyond the last final block, the two chains parted before it.
        let ours = self.final_at(height).unwrap_or(self.root.id);
        Err(self.halt(theirs, height, ours, proof))
    }

    fn halt(
        &mut self,
        theirs: BlockId,
        height: u64,
        ours: BlockId,
        proof: Vec<CertifiedBlock>,
    ) -> NamesError {
        self.conflict = Some(Conflict {
            ours,
            height,
            theirs,
            proof,
        });
        halted()
    }
}

#[cfg(test)]
mod tests;
