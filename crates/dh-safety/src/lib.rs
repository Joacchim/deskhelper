//! The Safety Gate: fixed local rules that rate routes, plans and steps (D10, D25, D26, D27).
//! It warns and explains; it never blocks, and it never asks the model.

mod rules;
mod step;

pub use dh_types::InstallFacts;
pub use rules::{RuleSet, RulesError};
pub use step::{install_verified, RemoteAsker, StepFacts};
