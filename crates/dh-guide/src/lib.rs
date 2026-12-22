//! The Guide: one session, as a state machine with no I/O (D34), and the runner that
//! executes its commands through the ports. It decides; the Step Checker judges targets.

mod machine;
mod runner;

pub use machine::{Button, Command, Event, Guide, State, Text, MAX_REFUSALS, MAX_UNCONFIRMED_IN_ROW};
pub use runner::{ButtonSource, Runner, RunnerError};
