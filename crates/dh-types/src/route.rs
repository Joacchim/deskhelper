use serde::{Deserialize, Serialize};

use crate::{Error, Selector, Snapshot};

/// What should differ after the person acts (Contracts: Expectation).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expectation {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub appears: Vec<Selector>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disappears: Vec<Selector>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub window_changes: bool,
    /// The step's target, an editable field, will hold text (D46). The Step Checker watches it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub target_filled: bool,
}

impl Expectation {
    pub fn validate(&self) -> Result<(), Error> {
        let others = !self.appears.is_empty() || !self.disappears.is_empty() || self.window_changes;
        if !others && !self.target_filled {
            return Err(Error::Invalid { field: "expect", reason: "at least one field must be set".into() });
        }
        if others && self.target_filled {
            return Err(Error::Invalid { field: "expect", reason: "target_filled is the only field when set".into() });
        }
        self.appears.iter().chain(&self.disappears).try_for_each(Selector::validate)
    }

    /// Whether `after` differs from `before` the expected way. A `target_filled` expectation
    /// depends on the target, so only the Step Checker's watcher can tell.
    pub fn met(&self, before: &Snapshot, after: &Snapshot) -> bool {
        if self.target_filled {
            return false;
        }
        let present = |s: &Selector, snap: &Snapshot| !s.find(snap).is_empty();
        self.appears.iter().all(|s| present(s, after) && !present(s, before))
            && self.disappears.iter().all(|s| present(s, before) && !present(s, after))
            && (!self.window_changes
                || before.window_title != after.window_title
                || before.process_name != after.process_name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    OnPc,
    OffPc,
}

/// One step of a learned route; no personal data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LearnedStep {
    pub kind: StepKind,
    pub say: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<Selector>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect: Option<Expectation>,
    /// The plan step this step came from, for its administrator and install facts and for a
    /// proposed step when the learned target no longer matches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_step: Option<crate::PlanStep>,
}

/// A route that reached its goal at least once; the M2 scenarios use the same shape.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LearnedRoute {
    pub route_id: String,
    pub goal_kind: String,
    pub app_key: String,
    pub steps: Vec<LearnedStep>,
    pub successes: u32,
    pub failures: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_failure_at: Option<String>,
}

impl LearnedRoute {
    /// Ranking score in 0..1: a failure lowers it and never removes the route (F14).
    pub fn score(&self) -> f64 {
        (f64::from(self.successes) + 1.0) / (f64::from(self.successes) + f64::from(self.failures) + 2.0)
    }

    pub fn validate(&self) -> Result<(), Error> {
        if self.steps.is_empty() {
            return Err(Error::Invalid { field: "steps", reason: "at least one step".into() });
        }
        for step in &self.steps {
            if step.kind == StepKind::OnPc {
                let target = step
                    .target
                    .as_ref()
                    .ok_or(Error::Invalid { field: "target", reason: "required for on_pc".into() })?;
                target.validate()?;
                step.expect
                    .as_ref()
                    .ok_or(Error::Invalid { field: "expect", reason: "required for on_pc".into() })?
                    .validate()?;
            }
        }
        Ok(())
    }
}
