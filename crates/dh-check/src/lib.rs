//! The Step Checker: whether a target can be pointed at, how to reveal it, and whether the
//! person's action changed the screen the expected way. It only reads; it never proposes steps.

mod before;
mod watch;

pub use before::{before_check, box_visible, resolve, typing_refusal, Before, Refusal, Resolved, RevealHint};
pub use watch::{WatchState, Watcher, ASK_FINISHED_MS, CONFIRM_GAP_MS, SETTLE_MS, WAIT_LIMIT_MS};
