use serde::de::DeserializeOwned;
use serde::Deserialize;

use dh_ports::{ChatMessage, ChatRequest, ChatRole, ModelTransport, Part};
use dh_types::{Image, ModelRoles, Profile, Role, Route, RoutePlan, RouteProposal, Snapshot, StepProposal};

use crate::render::{data_block, png_bytes, snapshot_block};
use crate::Error;

const SYSTEM: &str = include_str!("../prompts/system.md");
const GOAL: &str = include_str!("../prompts/goal_question.md");
const ROUTES: &str = include_str!("../prompts/routes.md");
const PLAN: &str = include_str!("../prompts/plan.md");
const STEP: &str = include_str!("../prompts/step.md");

/// Goal questions allowed before the goal must be restated (F07).
pub const MAX_GOAL_QUESTIONS: usize = 3;

/// One line of the goal conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turn {
    pub from_person: bool,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GoalTurn {
    Ask(String),
    Goal { goal: String, goal_kind: String },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GoalReply {
    done: bool,
    #[serde(default)]
    question: Option<String>,
    #[serde(default)]
    goal: Option<String>,
    #[serde(default)]
    goal_kind: Option<String>,
}

/// What the step request needs.
#[derive(Debug, Clone, Copy)]
pub struct StepRequest<'a> {
    pub goal: &'a str,
    pub plan: &'a RoutePlan,
    pub index: usize,
    pub snapshot: &'a Snapshot,
    /// The redacted capture; sent only when the vision role passed its test (D7).
    pub image: Option<&'a Image>,
    /// Why the previous proposal for this step was refused, if it was.
    pub refused: Option<&'a str>,
}

pub struct Gateway<'a> {
    transport: &'a dyn ModelTransport,
    roles: &'a ModelRoles,
    provider: &'a str,
}

fn json_object(text: &str) -> &str {
    let start = text.find('{').unwrap_or(0);
    let end = text.rfind('}').map_or(text.len(), |e| e + 1);
    text.get(start..end).unwrap_or(text)
}

impl<'a> Gateway<'a> {
    pub fn new(transport: &'a dyn ModelTransport, roles: &'a ModelRoles) -> Self {
        Self { transport, roles, provider: "" }
    }

    /// Names the provider in the request log.
    pub fn with_provider(mut self, provider: &'a str) -> Self {
        self.provider = provider;
        self
    }

    fn model(&self, role: Role) -> Result<String, Error> {
        self.roles.usable(role).map(str::to_string).ok_or(Error::NoModel(role))
    }

    /// Sends the request and parses its reply; a malformed reply gets one retry carrying the
    /// parse error.
    fn ask<T: DeserializeOwned>(
        &self,
        kind: &'static str,
        model: String,
        user: Vec<Part>,
        validate: impl Fn(&T) -> Result<(), String>,
    ) -> Result<T, Error> {
        let mut messages =
            vec![ChatMessage::text(ChatRole::System, SYSTEM), ChatMessage { role: ChatRole::User, parts: user }];
        let mut last = String::new();
        for attempt in 0..2 {
            let started = std::time::Instant::now();
            let reply = self.transport.chat(&ChatRequest {
                kind,
                model: model.clone(),
                messages: messages.clone(),
                json: true,
            })?;
            let parsed = serde_json::from_str::<T>(json_object(&reply.text))
                .map_err(|e| e.to_string())
                .and_then(|v| validate(&v).map(|()| v));
            tracing::info!(
                kind,
                provider = self.provider,
                attempt,
                ms = started.elapsed().as_millis() as u64,
                ok = parsed.is_ok(),
                "model request"
            );
            match parsed {
                Ok(v) => return Ok(v),
                Err(e) => {
                    last = e.clone();
                    messages.push(ChatMessage::text(ChatRole::Assistant, reply.text));
                    messages.push(ChatMessage::text(
                        ChatRole::User,
                        format!("Your reply was invalid: {e}. Reply again with exactly the JSON shape asked for."),
                    ));
                }
            }
        }
        Err(Error::Malformed { kind, reason: last })
    }

    /// The next goal question, or the restated goal once it is clear or 3 questions were asked.
    pub fn goal_turn(&self, conversation: &[Turn]) -> Result<GoalTurn, Error> {
        let asked = conversation.iter().filter(|t| !t.from_person).count();
        let lines: Vec<String> = conversation
            .iter()
            .map(|t| format!("{}: {}", if t.from_person { "person" } else { "guide" }, t.text))
            .collect();
        let mut prompt = format!("{GOAL}\n{}", data_block("Conversation:", &lines));
        let must_stop = asked >= MAX_GOAL_QUESTIONS;
        if must_stop {
            prompt.push_str("\n3 questions were asked: reply with done true now.");
        }
        let reply: GoalReply =
            self.ask("goal_question", self.model(Role::Text)?, vec![Part::Text(prompt)], |r: &GoalReply| {
                match (r.done, &r.question, &r.goal, &r.goal_kind) {
                    (true, _, Some(g), Some(k)) if !g.trim().is_empty() && !k.trim().is_empty() => Ok(()),
                    (false, Some(q), _, _) if !must_stop && !q.trim().is_empty() => Ok(()),
                    (false, _, _, _) if must_stop => Err("done must be true after 3 questions".into()),
                    _ => Err("missing question, or goal and goal_kind".into()),
                }
            })?;
        Ok(match reply {
            GoalReply { done: true, goal: Some(goal), goal_kind: Some(goal_kind), .. } => {
                GoalTurn::Goal { goal, goal_kind }
            }
            GoalReply { question, .. } => GoalTurn::Ask(question.unwrap_or_default()),
        })
    }

    pub fn routes(&self, goal: &str, goal_kind: &str, profile: &Profile) -> Result<RouteProposal, Error> {
        let mut resources: Vec<String> = profile.devices.iter().map(|d| format!("device: {d}")).collect();
        resources.extend(profile.helpers.iter().map(|h| {
            format!("helper: {}{}", h.label, h.relation.as_ref().map(|r| format!(" ({r})")).unwrap_or_default())
        }));
        let prompt = format!("{ROUTES}\nGoal: {goal} ({goal_kind})\n{}", data_block("Profile:", &resources));
        self.ask("routes", self.model(Role::Text)?, vec![Part::Text(prompt)], |r: &RouteProposal| {
            r.validate().map_err(|e| e.to_string())
        })
    }

    pub fn plan(&self, goal: &str, route: &Route, snapshot: &Snapshot) -> Result<RoutePlan, Error> {
        let prompt = format!(
            "{PLAN}\nGoal: {goal}\nChosen route: {} — {}\n{}",
            route.id,
            route.summary,
            snapshot_block(snapshot)
        );
        let id = route.id.clone();
        self.ask("plan", self.model(Role::Text)?, vec![Part::Text(prompt)], move |p: &RoutePlan| {
            p.validate().map_err(|e| e.to_string())?;
            if p.route_id != id {
                return Err(format!("route_id must be {id}"));
            }
            Ok(())
        })
    }

    pub fn step(&self, req: &StepRequest<'_>) -> Result<StepProposal, Error> {
        let intents: Vec<String> =
            req.plan.steps.iter().enumerate().map(|(i, s)| format!("{}. {}", i + 1, s.intent)).collect();
        let mut prompt = format!(
            "{STEP}\nGoal: {}\nPlan:\n{}\nCurrent plan step: {}\n{}",
            req.goal,
            intents.join("\n"),
            req.index + 1,
            snapshot_block(req.snapshot)
        );
        if let Some(reason) = req.refused {
            prompt.push_str(&format!("\nYour previous proposal for this step was refused: {reason}. Propose another."));
        }
        let vision = self.roles.usable(Role::Vision);
        let mut parts = vec![Part::Text(prompt)];
        let model = match (vision, req.image) {
            (Some(model), Some(image)) => {
                parts.push(Part::Png(png_bytes(image).map_err(|reason| Error::Malformed { kind: "step", reason })?));
                model.to_string()
            }
            _ => self.model(Role::Text)?,
        };
        self.ask("step", model, parts, |p: &StepProposal| p.validate().map_err(|e| e.to_string()))
    }
}
