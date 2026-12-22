//! The Stores: deskhelper's files, written whole and versioned (D38), and dated logs pruned.
//! Holds no decision about what the files mean.

mod error;
mod json;
mod prune;
mod routes;
mod session_log;
mod settings;

pub use error::Error;
pub use json::{read_versioned, write_atomic, write_versioned};
pub use prune::{prune_dated, RETENTION_DAYS};
pub use routes::{rank, ImportReport, RouteStore, RoutesFile, MAX_IMPORT_BYTES, ROUTES_FILE};
pub use session_log::SessionLog;
pub use settings::{remove_provider, Settings, CONFIG_FILE, PROFILE_FILE};
