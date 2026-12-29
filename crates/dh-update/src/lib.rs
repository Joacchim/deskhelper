//! The Updater's decisions (D30, D41, D42): which release to install, whether a package is
//! ours, which roots to trust, and the `check` and `apply` runs. Windows calls stay behind ports.

mod choose;
mod dirs;
mod error;
mod github;
mod run;
mod trust;
mod verdict;

pub use choose::{choose, Candidate};
pub use dirs::UpdateDirs;
pub use error::Error;
pub use github::{parse_releases, GithubFeed};
pub use run::{apply, check, mark_noted, wait_until_noted, ApplyOutcome, CheckOutcome, Ports};
pub use trust::{apply_sync, remove_all_ours, trust_sync, SyncPlan, TrustList, OUR_SUBJECT_PREFIX};
pub use verdict::{verdict, Expected, Refusal, Verdict};
