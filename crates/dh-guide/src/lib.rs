//! The Guide: one session, as a state machine with no I/O (D34), and the runner that
//! executes its commands through the ports. It decides; the Step Checker judges targets.

mod answer;
mod end;
mod goal;
mod machine;
mod resume;
mod route;
mod runner;
mod step;
pub mod summary;
mod warn;

pub use answer::{asker, classify, command, Answer};
pub use machine::{Button, Command, Event, Guide, State, Text, MAX_REFUSALS, MAX_UNCONFIRMED_IN_ROW};
pub use runner::{Input, InputSource, Ports, Runner, RunnerError};
