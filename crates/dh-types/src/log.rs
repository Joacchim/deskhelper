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
}
