//! `routes.json`: learned routes and their scores (F14, F15). The Guide runner is its only writer.

use std::path::{Path, PathBuf};

use dh_types::{LearnedRoute, Versioned};
use serde::{Deserialize, Serialize};

use crate::{read_versioned, write_versioned, Error};

pub const ROUTES_FILE: &str = "routes.json";
/// Largest routes file accepted for import.
pub const MAX_IMPORT_BYTES: u64 = 1024 * 1024;

/// What an import did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportReport {
    /// Routes added, each with its own score.
    pub added: usize,
    /// Routes already stored, kept as they were.
    pub kept: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoutesFile {
    pub schema_version: u32,
    pub routes: Vec<LearnedRoute>,
}

impl Versioned for RoutesFile {
    const SCHEMA_VERSION: u32 = 1;
}

#[derive(Debug, Clone)]
pub struct RouteStore {
    path: PathBuf,
}

fn same(a: &LearnedRoute, goal_kind: &str, route_id: &str) -> bool {
    a.goal_kind == goal_kind && a.route_id == route_id
}

/// Best first: higher score, then fewer failures, then `route_id`.
pub fn rank(routes: &mut [LearnedRoute]) {
    routes.sort_by(|a, b| {
        b.score().total_cmp(&a.score()).then(a.failures.cmp(&b.failures)).then_with(|| a.route_id.cmp(&b.route_id))
    });
}

impl RouteStore {
    pub fn new(dir: &Path) -> Self {
        Self { path: dir.join(ROUTES_FILE) }
    }

    pub fn load(&self) -> Result<RoutesFile, Error> {
        Ok(read_versioned(&self.path)?
            .unwrap_or(RoutesFile { schema_version: RoutesFile::SCHEMA_VERSION, routes: vec![] }))
    }

    pub fn save(&self, file: &RoutesFile) -> Result<(), Error> {
        write_versioned(&self.path, file)
    }

    /// The learned routes for a goal kind, best first.
    pub fn best(&self, goal_kind: &str) -> Result<Vec<LearnedRoute>, Error> {
        let mut routes: Vec<_> = self.load()?.routes.into_iter().filter(|r| r.goal_kind == goal_kind).collect();
        rank(&mut routes);
        Ok(routes)
    }

    /// Adds one success to the route, merged by goal kind and route id, and keeps its new steps.
    pub fn record_success(&self, route: &LearnedRoute) -> Result<(), Error> {
        route.validate().map_err(|source| Error::Invalid { path: self.path.clone(), source })?;
        let mut file = self.load()?;
        match file.routes.iter_mut().find(|r| same(r, &route.goal_kind, &route.route_id)) {
            Some(stored) => {
                stored.successes += 1;
                stored.steps = route.steps.clone();
                stored.app_key = route.app_key.clone();
            }
            None => {
                file.routes.push(LearnedRoute { successes: 1, failures: 0, last_failure_at: None, ..route.clone() })
            }
        }
        self.save(&file)
    }

    /// Writes every learned route to `path`, in the shape of `routes.json` (D12).
    pub fn export(&self, path: &Path) -> Result<usize, Error> {
        let file = self.load()?;
        write_versioned(path, &file)?;
        Ok(file.routes.len())
    }

    /// Merges a routes file into the store by goal kind and route id. A stored route is kept as
    /// it is; the whole file is refused when any of it is invalid, leaving the store unchanged.
    pub fn import(&self, path: &Path) -> Result<ImportReport, Error> {
        let refused = |reason: String| Error::Refused { path: path.to_path_buf(), reason };
        let size = std::fs::metadata(path).map_err(|source| Error::Io { path: path.to_path_buf(), source })?.len();
        if size > MAX_IMPORT_BYTES {
            return Err(refused(format!("{size} bytes, more than {MAX_IMPORT_BYTES}")));
        }
        let incoming: RoutesFile = read_versioned(path)
            .map_err(|e| refused(e.to_string()))?
            .ok_or_else(|| refused("written by a newer deskhelper".into()))?;
        for route in &incoming.routes {
            route.validate().map_err(|e| refused(format!("route {}: {e}", route.route_id)))?;
        }
        let mut file = self.load()?;
        let mut report = ImportReport { added: 0, kept: 0 };
        for route in incoming.routes {
            if file.routes.iter().any(|r| same(r, &route.goal_kind, &route.route_id)) {
                report.kept += 1;
            } else {
                file.routes.push(route);
                report.added += 1;
            }
        }
        if report.added > 0 {
            self.save(&file)?;
        }
        tracing::info!(added = report.added, kept = report.kept, "routes imported");
        Ok(report)
    }

    /// Adds one failure; a route that was never stored is ignored.
    pub fn record_failure(&self, goal_kind: &str, route_id: &str, today: &str) -> Result<(), Error> {
        let mut file = self.load()?;
        let Some(stored) = file.routes.iter_mut().find(|r| same(r, goal_kind, route_id)) else { return Ok(()) };
        stored.failures += 1;
        stored.last_failure_at = Some(today.to_string());
        self.save(&file)
    }
}
