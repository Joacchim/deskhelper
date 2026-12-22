//! `routes.json`: learned routes and their scores (F14, F15). The Guide runner is its only writer.

use std::path::{Path, PathBuf};

use dh_types::{LearnedRoute, Versioned};
use serde::{Deserialize, Serialize};

use crate::{read_versioned, write_versioned, Error};

pub const ROUTES_FILE: &str = "routes.json";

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

    /// Adds one failure; a route that was never stored is ignored.
    pub fn record_failure(&self, goal_kind: &str, route_id: &str, today: &str) -> Result<(), Error> {
        let mut file = self.load()?;
        let Some(stored) = file.routes.iter_mut().find(|r| same(r, goal_kind, route_id)) else { return Ok(()) };
        stored.failures += 1;
        stored.last_failure_at = Some(today.to_string());
        self.save(&file)
    }
}
