// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! How much a trusted node may ask of this one.
//!
//! Trust says what another node may do and not how often. A computer of a
//! friend can be broken into like any other, so each trusted node has a budget
//! for what costs this computer something: messages, open streams, bytes of
//! blobs, and questions about sites. The numbers for nodes of other people are
//! in the settings ([`crate::settings::Settings`]); the nodes of the same
//! person have [`OWN_NODE_FACTOR`] times as much, which is a lot and still has
//! an end.
//!
//! What a node uses is counted in windows of a fixed length that begin with
//! its first request. So in the worst case it gets twice its budget in a short
//! time, at the end of one window and the beginning of the next. A budget that
//! is used up is reported once in each window, however often the node goes on
//! asking.
//!
//! This is about nodes that are trusted. What unknown nodes may do is in
//! [`crate::admission`].

use std::collections::BTreeMap;

use crate::codes::NetworkCode;
use crate::identity::NodeId;

/// How many times the budget of another person's node a node of the same person
/// has.
pub const OWN_NODE_FACTOR: u64 = 10;

const MINUTE_MS: u64 = 60 * 1000;

/// Something a trusted node has a budget for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Budget {
    /// Messages in a minute, repeated ones included.
    Messages,
    /// Streams of one protocol that are open at the same time.
    Streams,
    /// Bytes of blobs served in an hour.
    BlobBytes,
    /// Requests about sites and hosting in a minute.
    SiteQuestions,
}

impl Budget {
    /// The code for a request that is over this budget.
    pub fn code(self) -> NetworkCode {
        match self {
            Budget::Messages => NetworkCode::MessagesOverBudget,
            Budget::Streams => NetworkCode::StreamsOverBudget,
            Budget::BlobBytes => NetworkCode::BlobsOverBudget,
            Budget::SiteQuestions => NetworkCode::QuestionsOverBudget,
        }
    }

    /// The budget that this code is about, if it is about one.
    pub fn of_code(code: NetworkCode) -> Option<Budget> {
        match code {
            NetworkCode::MessagesOverBudget => Some(Budget::Messages),
            NetworkCode::StreamsOverBudget => Some(Budget::Streams),
            NetworkCode::BlobsOverBudget => Some(Budget::BlobBytes),
            NetworkCode::QuestionsOverBudget => Some(Budget::SiteQuestions),
            _ => None,
        }
    }

    /// The length of a window, in milliseconds. Streams are not counted over
    /// time; for them it is only how often they are reported.
    pub fn window_ms(self) -> u64 {
        match self {
            Budget::Messages | Budget::Streams | Budget::SiteQuestions => MINUTE_MS,
            Budget::BlobBytes => 60 * MINUTE_MS,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Usage {
    since_ms: u64,
    used: u64,
    reported: bool,
}

impl Usage {
    fn new(now_ms: u64) -> Usage {
        Usage {
            since_ms: now_ms,
            used: 0,
            reported: false,
        }
    }
}

/// What the trusted nodes have used of their budgets. It is not kept across a
/// restart.
#[derive(Debug, Clone, Default)]
pub struct Budgets {
    usage: BTreeMap<(NodeId, Budget), Usage>,
}

impl Budgets {
    /// Uses up this much of the budget of a node. Returns whether there was
    /// enough; if not, nothing is used up.
    pub fn spend(
        &mut self,
        peer: &NodeId,
        budget: Budget,
        amount: u64,
        limit: u64,
        now_ms: u64,
    ) -> bool {
        let usage = self.usage(peer, budget, now_ms);
        let used = usage.used.saturating_add(amount);
        if used > limit {
            return false;
        }
        usage.used = used;
        true
    }

    /// Whether to tell the person that a node is over its budget: yes for the
    /// first time in each window.
    pub fn report(&mut self, peer: &NodeId, budget: Budget, now_ms: u64) -> bool {
        let usage = self.usage(peer, budget, now_ms);
        !std::mem::replace(&mut usage.reported, true)
    }

    /// Forgets a node that is not trusted any more.
    pub fn forget(&mut self, peer: &NodeId) {
        self.usage.retain(|(node, _), _| node != peer);
    }

    /// The window that is open now.
    fn usage(&mut self, peer: &NodeId, budget: Budget, now_ms: u64) -> &mut Usage {
        let usage = self
            .usage
            .entry((*peer, budget))
            .or_insert_with(|| Usage::new(now_ms));
        // A clock that was set back must not make a window longer.
        let is_over = now_ms < usage.since_ms || now_ms - usage.since_ms >= budget.window_ms();
        if is_over {
            *usage = Usage::new(now_ms);
        }
        usage
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::secret;

    const NOW_MS: u64 = 1_800_000_000_000;

    fn node(number: u8) -> NodeId {
        secret(number).node_id()
    }

    #[test]
    fn a_budget_is_used_up_and_comes_back() {
        let mut budgets = Budgets::default();
        let mut spend = |number: u8, amount: u64, now_ms: u64| {
            budgets.spend(&node(number), Budget::BlobBytes, amount, 10, now_ms)
        };
        assert!(spend(1, 6, NOW_MS));
        assert!(!spend(1, 5, NOW_MS + 1));
        // What was refused was not counted.
        assert!(spend(1, 4, NOW_MS + 2));
        assert!(!spend(1, 1, NOW_MS + 60 * MINUTE_MS - 1));
        // Another node has a budget of its own.
        assert!(spend(2, 10, NOW_MS));
        assert!(spend(1, 10, NOW_MS + 60 * MINUTE_MS));
        // Setting the clock back begins a new window and not an endless one.
        assert!(spend(1, 10, NOW_MS));
    }

    #[test]
    fn a_node_over_its_budget_is_reported_once_in_a_window() {
        let mut budgets = Budgets::default();
        let budget = Budget::Messages;
        assert!(budgets.report(&node(1), budget, NOW_MS));
        assert!(!budgets.report(&node(1), budget, NOW_MS + MINUTE_MS - 1));
        assert!(budgets.report(&node(1), Budget::Streams, NOW_MS));
        assert!(budgets.report(&node(2), budget, NOW_MS));
        assert!(budgets.report(&node(1), budget, NOW_MS + MINUTE_MS));
        budgets.forget(&node(1));
        assert!(budgets.report(&node(1), budget, NOW_MS + MINUTE_MS));
        assert!(!budgets.report(&node(2), budget, NOW_MS + 1));
    }

    #[test]
    fn every_budget_has_a_code_of_its_own() {
        for budget in [
            Budget::Messages,
            Budget::Streams,
            Budget::BlobBytes,
            Budget::SiteQuestions,
        ] {
            assert_eq!(Budget::of_code(budget.code()), Some(budget));
        }
        assert_eq!(Budget::of_code(NetworkCode::RateLimited), None);
    }
}
