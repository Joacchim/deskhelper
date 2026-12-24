//! The contracts every deskhelper component exchanges, with their validation.
//! Holds data shapes only: no I/O and no decisions.

mod error;
mod log;
mod model;
mod panel;
mod profile;
mod route;
mod screen;
mod update;

pub use error::Error;
pub use log::{LogEntry, LogEvent, Unfinished};
pub use model::{
    Image, InstallFacts, InstallTarget, PictureHint, PlanStep, ProposalKind, Route, RoutePlan, RouteProposal,
    StepProposal, Verdict, VerdictKind,
};
pub use panel::Button;
pub use profile::{Assigned, Config, Helper, ModelRoles, Profile, ProviderConfig, Role, TextSize};
pub use route::{Expectation, LearnedRoute, LearnedStep, StepKind};
pub use screen::{ControlType, Element, Filled, Point, Rect, Selector, Snapshot};
pub use semver::Version;
pub use update::{parse_tag, Channel, ChannelFile, ReleaseManifest, UpdateReady};

/// The `schema_version` field every stored file carries (D38).
pub trait Versioned {
    const SCHEMA_VERSION: u32;
}
