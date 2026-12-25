use dh_types::{Element, Expectation, Filled, Selector, Snapshot};

use crate::{resolve, Resolved};

/// A change seen this soon after the box appeared happened before any action (D15).
pub const SETTLE_MS: u64 = 1_500;
/// Two observations of the change at least this far apart confirm it settled.
pub const CONFIRM_GAP_MS: u64 = 300;
/// After this long with no change, the Guide asks the person (F23).
pub const WAIT_LIMIT_MS: u64 = 60_000;
/// A field still focused this long after it first reported filled: the Guide asks whether the
/// person has finished (D46).
pub const ASK_FINISHED_MS: u64 = 6_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchState {
    Waiting,
    /// The expected change happened by itself: the step cannot be tested.
    NotTestable,
    Done,
    TimedOut,
    /// A typing step's field may be finished: the Guide asks the person (D46).
    AskFinished,
}

/// Watches for one step's expected change after its box appeared.
#[derive(Debug, Clone)]
pub struct Watcher {
    before: Snapshot,
    expect: Expectation,
    target: Selector,
    shown_at_ms: u64,
    first_met_ms: Option<u64>,
    /// A typing step's field held the focus since the box appeared.
    was_focused: bool,
}

impl Watcher {
    /// `target` is the step's target, which a `target_filled` expectation watches.
    pub fn new(before: Snapshot, expect: Expectation, target: Selector, shown_at_ms: u64) -> Self {
        Self { before, expect, target, shown_at_ms, first_met_ms: None, was_focused: false }
    }

    pub fn before(&self) -> &Snapshot {
        &self.before
    }

    /// Restarts the wait, keeping the before snapshot, after the person said it did not work.
    pub fn restart(&mut self, now_ms: u64) {
        self.shown_at_ms = now_ms;
        self.first_met_ms = None;
        self.was_focused = false;
    }

    pub fn observe(&mut self, after: &Snapshot, now_ms: u64) -> WatchState {
        let elapsed = now_ms.saturating_sub(self.shown_at_ms);
        if self.expect.target_filled {
            let field = match resolve(&self.target, after) {
                Resolved::Target(t) => Some(t.clone()),
                _ => None,
            };
            return self.observe_typing(field.as_ref(), elapsed, now_ms);
        }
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

    /// A typing step (D46): a filled field that lost the focus is done; one still focused
    /// `ASK_FINISHED_MS` after it first reported filled, or a field that cannot be read and
    /// lost the focus, is a question for the person.
    fn observe_typing(&mut self, field: Option<&Element>, elapsed: u64, now_ms: u64) -> WatchState {
        let waiting = if elapsed >= WAIT_LIMIT_MS { WatchState::TimedOut } else { WatchState::Waiting };
        let Some(field) = field else { return waiting };
        let was_focused = self.was_focused;
        self.was_focused |= field.focused;
        match field.filled {
            Filled::True if elapsed < SETTLE_MS => WatchState::NotTestable,
            Filled::True if !field.focused => WatchState::Done,
            Filled::True => {
                let first = *self.first_met_ms.get_or_insert(now_ms);
                if now_ms.saturating_sub(first) >= ASK_FINISHED_MS {
                    WatchState::AskFinished
                } else {
                    waiting
                }
            }
            Filled::Unknown if was_focused && !field.focused => WatchState::AskFinished,
            Filled::Unknown | Filled::False => {
                self.first_met_ms = None;
                waiting
            }
        }
    }
}
