// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Waiting between attempts, and the state of the connection to one peer.

/// Exponential backoff with full jitter.
///
/// After `n` failures the wait is a random time between nothing and
/// `base_ms · 2ⁿ`, but never above `max_ms`. The randomness spreads the
/// attempts of many nodes that lost the same connection at the same moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Backoff {
    /// The longest first wait, in milliseconds.
    pub base_ms: u64,
    /// The longest wait at all, in milliseconds.
    pub max_ms: u64,
}

impl Backoff {
    /// The longest wait after this many failures, in milliseconds.
    pub fn ceiling_ms(&self, failures: u32) -> u64 {
        // 2^32 times any useful base is above any useful maximum.
        let factor = 1u64 << failures.min(32);
        self.base_ms.saturating_mul(factor).min(self.max_ms)
    }

    /// The wait after this many failures, in milliseconds. `jitter` is any
    /// random number.
    pub fn delay_ms(&self, failures: u32, jitter: u64) -> u64 {
        match self.ceiling_ms(failures).checked_add(1) {
            Some(choices) => jitter % choices,
            None => jitter,
        }
    }
}

/// How the bytes of a connection travel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathKind {
    /// Straight from one node to the other.
    Direct,
    /// Through a relay, which cannot read them.
    Relayed,
    /// The transport does not say.
    Unknown,
}

/// The states of the connection to one peer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkState {
    /// There is none, and one may be made at once.
    Disconnected,
    /// An attempt is being made.
    Connecting,
    /// There is one.
    Connected {
        /// How its bytes travel.
        path: PathKind,
    },
    /// There is none, and the next attempt waits.
    Backoff {
        /// The time of the next attempt, in Unix milliseconds.
        until_ms: u64,
    },
}

/// The connection to one peer.
///
/// ```text
/// Disconnected ──connecting──▶ Connecting ──connected──▶ Connected
///       ▲                          │                         │
///       │                        failed                    lost
///     close                        ▼                         │
///  (from any)                   Backoff ◀────────────────────┘
///                                  └──connecting (when due)──▶ Connecting
/// ```
///
/// A connection the other node made leads from any state to `Connected`.
///
/// The failures are forgotten when the connection has proved useful
/// ([`PeerLink::settled`]), not when it is made: a node that accepts
/// connections and drops them at once is approached less and less often.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeerLink {
    state: LinkState,
    failures: u32,
}

impl Default for PeerLink {
    fn default() -> PeerLink {
        PeerLink {
            state: LinkState::Disconnected,
            failures: 0,
        }
    }
}

impl PeerLink {
    /// The state.
    pub fn state(&self) -> LinkState {
        self.state
    }

    /// How many attempts failed since the last useful connection.
    pub fn failures(&self) -> u32 {
        self.failures
    }

    /// Whether there is a connection.
    pub fn is_connected(&self) -> bool {
        matches!(self.state, LinkState::Connected { .. })
    }

    /// Whether an attempt should be made now.
    pub fn is_due(&self, now_ms: u64) -> bool {
        match self.state {
            LinkState::Disconnected => true,
            LinkState::Backoff { until_ms } => now_ms >= until_ms,
            LinkState::Connecting | LinkState::Connected { .. } => false,
        }
    }

    /// An attempt begins. Changes nothing if one is being made or there is a
    /// connection.
    pub fn connecting(&mut self) {
        if matches!(
            self.state,
            LinkState::Disconnected | LinkState::Backoff { .. }
        ) {
            self.state = LinkState::Connecting;
        }
    }

    /// There is a connection, whichever node made it.
    pub fn connected(&mut self, path: PathKind) {
        self.state = LinkState::Connected { path };
    }

    /// The connection has proved useful: the other node accepted something.
    pub fn settled(&mut self) {
        self.failures = 0;
    }

    /// The attempt failed. Changes nothing unless one is being made: the
    /// other node may have connected in the meantime.
    pub fn failed(&mut self, now_ms: u64, backoff: &Backoff, jitter: u64) {
        if self.state == LinkState::Connecting {
            self.wait(now_ms, backoff, jitter);
        }
    }

    /// The connection was lost. Changes nothing if there was none.
    pub fn lost(&mut self, now_ms: u64, backoff: &Backoff, jitter: u64) {
        if matches!(
            self.state,
            LinkState::Connected { .. } | LinkState::Connecting
        ) {
            self.wait(now_ms, backoff, jitter);
        }
    }

    /// Back to the beginning: this node closed the connection itself.
    pub fn close(&mut self) {
        *self = PeerLink::default();
    }

    fn wait(&mut self, now_ms: u64, backoff: &Backoff, jitter: u64) {
        let delay = backoff.delay_ms(self.failures, jitter);
        self.failures = self.failures.saturating_add(1);
        self.state = LinkState::Backoff {
            until_ms: now_ms.saturating_add(delay),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BACKOFF: Backoff = Backoff {
        base_ms: 1000,
        max_ms: 60_000,
    };

    #[test]
    fn the_wait_doubles_up_to_the_maximum() {
        let ceilings: Vec<u64> = (0..8).map(|n| BACKOFF.ceiling_ms(n)).collect();
        assert_eq!(
            ceilings,
            vec![1000, 2000, 4000, 8000, 16_000, 32_000, 60_000, 60_000]
        );
        assert_eq!(BACKOFF.ceiling_ms(u32::MAX), 60_000);
    }

    #[test]
    fn the_jitter_covers_the_whole_wait_and_no_more() {
        assert_eq!(BACKOFF.delay_ms(0, 0), 0);
        assert_eq!(BACKOFF.delay_ms(0, 1000), 1000);
        assert_eq!(BACKOFF.delay_ms(0, 1001), 0);
        for jitter in [1, 77, 123_456_789, u64::MAX] {
            assert!(BACKOFF.delay_ms(3, jitter) <= 8000);
        }
        let endless = Backoff {
            base_ms: u64::MAX,
            max_ms: u64::MAX,
        };
        assert_eq!(endless.delay_ms(0, u64::MAX), u64::MAX);
    }

    #[test]
    fn a_link_goes_through_the_whole_cycle() {
        let mut link = PeerLink::default();
        assert_eq!(link.state(), LinkState::Disconnected);
        assert!(link.is_due(0));

        link.connecting();
        assert_eq!(link.state(), LinkState::Connecting);
        assert!(!link.is_due(10));

        link.failed(10, &BACKOFF, 500);
        assert_eq!(link.state(), LinkState::Backoff { until_ms: 510 });
        assert_eq!(link.failures(), 1);
        assert!(!link.is_due(509));
        assert!(link.is_due(510));

        link.connecting();
        link.connected(PathKind::Relayed);
        assert!(link.is_connected());
        assert!(!link.is_due(u64::MAX));
        // Connected is not yet useful.
        assert_eq!(link.failures(), 1);
        link.settled();
        assert_eq!(link.failures(), 0);

        link.lost(1000, &BACKOFF, 7);
        assert_eq!(link.state(), LinkState::Backoff { until_ms: 1007 });
        link.close();
        assert_eq!(link, PeerLink::default());
    }

    #[test]
    fn events_out_of_place_change_nothing() {
        let mut link = PeerLink::default();
        link.failed(5, &BACKOFF, 1);
        link.lost(5, &BACKOFF, 1);
        assert_eq!(link, PeerLink::default());

        // The other node connected while this one was trying.
        link.connecting();
        link.connected(PathKind::Direct);
        link.failed(5, &BACKOFF, 1);
        link.connecting();
        let connected = LinkState::Connected {
            path: PathKind::Direct,
        };
        assert_eq!(link.state(), connected);
    }
}
