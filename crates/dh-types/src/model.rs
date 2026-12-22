use dh_text::TextKey;
use serde::{Deserialize, Serialize};

use crate::{ControlType, Error, Expectation, Rect, StepKind};

/// One way to reach the goal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Route {
    pub id: String,
    pub summary: String,
    pub stays_on_pc: bool,
    #[serde(default)]
    pub needs: Vec<String>,
}

/// The model's ranked routes for a goal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteProposal {
    pub goal_kind: String,
    pub routes: Vec<Route>,
}

impl RouteProposal {
    pub fn validate(&self) -> Result<(), Error> {
        if self.routes.is_empty() {
            return Err(Error::Invalid { field: "routes", reason: "at least one route".into() });
        }
        Ok(())
    }

    /// Routes that stay on the PC first, keeping the model's order otherwise (F10).
    pub fn ranked(&self) -> Vec<Route> {
        let mut routes = self.routes.clone();
        routes.sort_by_key(|r| !r.stays_on_pc);
        routes
    }
}

/// A program a plan step installs, and who must have signed it (D26).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstallTarget {
    pub name: String,
    pub publisher: String,
    /// winget package id, when the program is in the catalogue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub winget_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanStep {
    pub intent: String,
    pub kind: StepKind,
    #[serde(default, rename = "where")]
    pub place: String,
    pub needs_admin: bool,
    /// The area the step needs to read unblacked, as the model names it (D31).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reads: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install: Option<InstallTarget>,
}

/// The ordered intents of the chosen route, with no targets (D4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoutePlan {
    pub route_id: String,
    pub steps: Vec<PlanStep>,
}

impl RoutePlan {
    pub fn validate(&self) -> Result<(), Error> {
        if self.steps.is_empty() {
            return Err(Error::Invalid { field: "steps", reason: "at least one step".into() });
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposalKind {
    OnPc,
    OffPc,
    Reveal,
    Replan,
}

/// What the annotated picture of an off-PC step shows (F21).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PictureHint {
    /// The device drawn, e.g. `smartphone`.
    pub device: String,
    /// The French label written on the picture.
    pub label: String,
}

/// The model's next step against the live screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepProposal {
    pub kind: ProposalKind,
    #[serde(default)]
    pub say: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_ref: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_type: Option<ControlType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect: Option<Expectation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<PictureHint>,
    #[serde(default)]
    pub tags: Vec<String>,
}

impl StepProposal {
    pub fn validate(&self) -> Result<(), Error> {
        let missing = |field| Err(Error::Invalid { field, reason: "required for this kind".into() });
        match self.kind {
            ProposalKind::Replan => Ok(()),
            _ if self.say.trim().is_empty() => missing("say"),
            ProposalKind::OnPc => {
                if self.target_ref.is_none() {
                    return missing("target_ref");
                }
                if self.target_type.is_none() {
                    return missing("target_type");
                }
                match &self.expect {
                    Some(e) => e.validate(),
                    None => missing("expect"),
                }
            }
            ProposalKind::OffPc | ProposalKind::Reveal => Ok(()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerdictKind {
    Pass,
    Explain,
    CheckGoal,
    Warn,
}

/// The Safety Gate's rating of a route, a plan or a step. It never blocks (D10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Verdict {
    pub kind: VerdictKind,
    pub rule: Option<String>,
    pub say: Option<TextKey>,
}

impl Verdict {
    pub fn pass() -> Self {
        Self { kind: VerdictKind::Pass, rule: None, say: None }
    }
    pub fn of(kind: VerdictKind, rule: &str, say: TextKey) -> Self {
        Self { kind, rule: Some(rule.to_string()), say: Some(say) }
    }
    /// The most cautious of two verdicts: warn, then check_goal, then explain, then pass.
    pub fn max(self, other: Verdict) -> Verdict {
        let rank = |k: VerdictKind| match k {
            VerdictKind::Pass => 0,
            VerdictKind::Explain => 1,
            VerdictKind::CheckGoal => 2,
            VerdictKind::Warn => 3,
        };
        if rank(other.kind) > rank(self.kind) {
            other
        } else {
            self
        }
    }
}

/// An RGBA image, row-major, 4 bytes per pixel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    /// Screen position of the image's top-left pixel, in physical pixels.
    pub origin: crate::Point,
    pub rgba: Vec<u8>,
}

impl Image {
    pub fn filled(width: u32, height: u32, origin: crate::Point, rgba: [u8; 4]) -> Self {
        let rgba = rgba.repeat((width * height) as usize);
        Self { width, height, origin, rgba }
    }

    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let i = ((y * self.width + x) * 4) as usize;
        self.rgba.get(i..i + 4).and_then(|p| p.try_into().ok())
    }

    /// The image's area in screen coordinates.
    pub fn rect(&self) -> Rect {
        Rect {
            left: self.origin.x,
            top: self.origin.y,
            right: self.origin.x + self.width as i32,
            bottom: self.origin.y + self.height as i32,
        }
    }
}

/// What the PC found about an installer file (D26).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InstallFacts {
    pub from_store: bool,
    pub sha256: Option<String>,
    /// Installer digests the winget catalogue lists for the plan's program.
    pub winget_sha256: Vec<String>,
    /// Subject of a valid Authenticode signature.
    pub signer_subject: Option<String>,
}
