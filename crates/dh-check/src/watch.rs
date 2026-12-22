use dh_types::{Expectation, Snapshot};

/// A change seen this soon after the box appeared happened before any action (D15).
pub const SETTLE_MS: u64 = 1_500;
/// Two observations of the change at least this far apart confirm it settled.
pub const CONFIRM_GAP_MS: u64 = 300;
/// After this long with no change, the Guide asks the person (F23).
pub const WAIT_LIMIT_MS: u64 = 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchState {
    Waiting,
    /// The expected change happened by itself: the step cannot be tested.
    NotTestable,
    Done,
    TimedOut,
}

/// Watches for one step's expected change after its box appeared.
#[derive(Debug, Clone)]
pub struct Watcher {
    before: Snapshot,
    expect: Expectation,
    shown_at_ms: u64,
    first_met_ms: Option<u64>,
}

impl Watcher {
    pub fn new(before: Snapshot, expect: Expectation, shown_at_ms: u64) -> Self {
        Self { before, expect, shown_at_ms, first_met_ms: None }
    }

    pub fn before(&self) -> &Snapshot {
        &self.before
    }

    /// Restarts the wait, keeping the before snapshot, after the person said it did not work.
    pub fn restart(&mut self, now_ms: u64) {
        self.shown_at_ms = now_ms;
        self.first_met_ms = None;
    }

    pub fn observe(&mut self, after: &Snapshot, now_ms: u64) -> WatchState {
        let elapsed = now_ms.saturating_sub(self.shown_at_ms);
        if !self.expect.met(&self.before, after) {
            self.first_met_ms = None;
            return if elapsed >= WAIT_LIMIT_MS { WatchState::TimedOut } else { WatchState::Waiting };
        }
        if elapsed < SETTLE_MS {
            return WatchState::NotTestable;
        }
        match self.first_met_ms {
            None => {
                self.first_met_ms = Some(now_ms);
                WatchState::Waiting
            }
            Some(first) if now_ms.saturating_sub(first) >= CONFIRM_GAP_MS => WatchState::Done,
            Some(_) => WatchState::Waiting,
        }
    }
}
