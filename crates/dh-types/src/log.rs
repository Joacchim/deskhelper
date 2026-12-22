use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogEvent {
    Goal,
    RouteChosen,
    StepShown,
    StepDone,
    StepUnconfirmed,
    RouteFailed,
    AdminConfirmed,
    SafetyWarning,
    WarningOverridden,
    SessionEnd,
}

/// The latest session in the log, left before its goal was reached (F29).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unfinished {
    pub session: String,
    pub goal: String,
    pub goal_kind: String,
    /// The route it was on, if one was chosen.
    pub route_id: Option<String>,
    /// Steps done or answered on that route.
    pub steps_done: usize,
}

/// One line of the session log. Never a field value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogEntry {
    /// RFC 3339 timestamp.
    pub at: String,
    pub session: String,
    pub event: LogEvent,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route_id: Option<String>,
    /// On `goal` entries: the goal kind, so an interrupted session can resume (F29).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal_kind: Option<String>,
}
