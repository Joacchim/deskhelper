//! The Guide: one session, as a state machine with no I/O (D34).
//! Decides what happens next; the runner executes its commands through the ports.

mod machine;

pub use machine::{Command, Event, Guide, State};
