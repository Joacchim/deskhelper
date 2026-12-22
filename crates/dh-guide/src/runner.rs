use std::collections::VecDeque;
use std::time::{Duration, SystemTime};

use dh_model::{Gateway, StepRequest};
use dh_ports::{
    BoxDrawer, Captions, Clock, InstallInspector, ModelTransport, PortError, ScreenCapture, ScreenReader, SpeechIn,
    SpeechOut,
};
use dh_store::{RouteStore, SessionLog};
use dh_types::{InstallFacts, LogEntry, LogEvent, ModelRoles, Role};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

use crate::{Button, Command, Event, Guide, Text};

/// How long the microphone waits for an answer.
const LISTEN_TIMEOUT: Duration = Duration::from_secs(8);

/// Something the person did on the panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    Button(Button),
    /// Text typed in the panel instead of speaking.
    Text(String),
}

/// Where the person's panel input comes from.
pub trait InputSource {
    /// An input waiting to be handled, if any.
    fn poll(&mut self, now_ms: u64) -> Option<Input>;
}

#[derive(Debug, thiserror::Error)]
pub enum RunnerError {
    #[error(transparent)]
    Port(#[from] PortError),
    #[error(transparent)]
    Store(#[from] dh_store::Error),
}

/// Every port the runner drives.
pub struct Ports<'a> {
    pub screen: &'a dyn ScreenReader,
    pub capture: Option<&'a dyn ScreenCapture>,
    pub boxes: &'a mut dyn BoxDrawer,
    pub captions: &'a mut dyn Captions,
    pub speech_out: Option<&'a mut dyn SpeechOut>,
    pub speech_in: Option<&'a mut dyn SpeechIn>,
    pub inputs: &'a mut dyn InputSource,
    pub log: &'a mut SessionLog,
    pub clock: &'a dyn Clock,
    pub model: Option<(&'a dyn ModelTransport, &'a ModelRoles)>,
    /// The active provider's id, for the request log.
    pub provider_id: &'a str,
    pub installs: Option<&'a dyn InstallInspector>,
    pub routes: Option<&'a RouteStore>,
}

/// Executes the Guide's commands through the ports and feeds results back as events. The only
/// writer of the session log.
pub struct Runner<'a> {
    pub guide: Guide,
    pub ports: Ports<'a>,
    pub session_id: String,
    /// How long one listen waits for speech or typed text.
    pub listen_timeout: Duration,
    start: SystemTime,
}

fn text_of(text: &Text) -> String {
    match text {
        Text::Key(k) => dh_text::fr(*k).to_string(),
        Text::Filled(k, values) => {
            let pairs: Vec<(&str, &str)> = values.iter().map(|(n, v)| (*n, v.as_str())).collect();
            dh_text::fr_with(*k, &pairs)
        }
        Text::Free(s) => s.clone(),
    }
}

fn model_event<T>(result: Result<T, dh_model::Error>, ok: impl FnOnce(T) -> Event) -> Event {
    match result {
        Ok(v) => ok(v),
        Err(e) => {
            tracing::warn!(error = %e, "model request failed");
            Event::ModelFailed
        }
    }
}

fn input_event(input: Input, now_ms: u64) -> Event {
    match input {
        Input::Button(button) => Event::Pressed { button, now_ms },
        Input::Text(text) => Event::Heard(Some(text)),
    }
}

impl<'a> Runner<'a> {
    pub fn new(guide: Guide, ports: Ports<'a>, session_id: String) -> Self {
        let start = ports.clock.now();
        Self { guide, ports, session_id, listen_timeout: LISTEN_TIMEOUT, start }
    }

    fn now_ms(&self) -> u64 {
        self.ports.clock.now().duration_since(self.start).map_or(0, |d| d.as_millis() as u64)
    }

    /// Feeds `event` and runs until the Guide is idle again.
    pub fn run(&mut self, event: Event) -> Result<(), RunnerError> {
        let mut queue: VecDeque<Command> = self.guide.handle(event).into();
        loop {
            if let Some(command) = queue.pop_front() {
                for event in self.execute(command)? {
                    queue.extend(self.guide.handle(event));
                }
                continue;
            }
            if self.guide.is_idle() {
                break;
            }
            // Waiting on the person only: an off-PC step or a question.
            self.ports.clock.sleep(Duration::from_millis(100));
            let now_ms = self.now_ms();
            if let Some(input) = self.ports.inputs.poll(now_ms) {
                queue.extend(self.guide.handle(input_event(input, now_ms)));
            }
        }
        Ok(())
    }

    fn write_log(&mut self, mut entry: LogEntry) -> Result<(), RunnerError> {
        let now = OffsetDateTime::from(self.ports.clock.now());
        entry.at = now.format(&Rfc3339).unwrap_or_default();
        self.ports.log.append(now.date(), &entry)?;
        Ok(())
    }

    fn listen(&mut self) -> Event {
        let now_ms = self.now_ms();
        if let Some(input) = self.ports.inputs.poll(now_ms) {
            return input_event(input, now_ms);
        }
        let heard = match self.ports.speech_in.as_deref_mut() {
            Some(mic) => mic.listen(self.listen_timeout).unwrap_or_else(|e| {
                tracing::warn!(error = %e, "listening failed");
                None
            }),
            None => {
                // No microphone: wait for typed text or a button, in short slices.
                let slice = Duration::from_millis(100);
                let mut waited = Duration::ZERO;
                while waited < self.listen_timeout {
                    self.ports.clock.sleep(slice);
                    waited += slice;
                    let now_ms = self.now_ms();
                    if let Some(input) = self.ports.inputs.poll(now_ms) {
                        return input_event(input, now_ms);
                    }
                }
                None
            }
        };
        Event::Heard(heard)
    }

    fn observe(&mut self, probe: Option<dh_types::Point>, after_ms: u64) -> Vec<Event> {
        self.ports.clock.sleep(Duration::from_millis(after_ms));
        let now_ms = self.now_ms();
        let mut events = Vec::new();
        if let Some(input) = self.ports.inputs.poll(now_ms) {
            events.push(input_event(input, now_ms));
        }
        let observed = self.ports.screen.snapshot().and_then(|snapshot| {
            let hit = match probe {
                Some(p) => self.ports.screen.element_at(p)?,
                None => None,
            };
            Ok((snapshot, hit))
        });
        events.push(match observed {
            Ok((snapshot, hit)) => Event::Observed { snapshot, hit, now_ms },
            Err(e) => {
                tracing::warn!(error = %e, "observation failed");
                Event::ObserveFailed
            }
        });
        events
    }

    fn ask_step(
        &mut self,
        goal: &str,
        plan: &dh_types::RoutePlan,
        index: usize,
        refused: Option<&str>,
        unmask: Option<dh_types::Rect>,
    ) -> Event {
        let Some((transport, roles)) = self.ports.model else { return Event::ModelFailed };
        let snapshot = match self.ports.screen.snapshot() {
            Ok(s) => s,
            Err(_) => return Event::ModelFailed,
        };
        // The screenshot is captured, redacted and sent only to a vision model that passed its test (D7).
        let image = match (roles.usable(Role::Vision), self.ports.capture) {
            (Some(_), Some(capture)) => match capture.capture_foreground() {
                Ok(raw) => Some(dh_redact::mask(&raw, &dh_redact::black_out(&snapshot, unmask))),
                Err(e) => {
                    tracing::warn!(error = %e, "capture failed, element list only");
                    None
                }
            },
            _ => None,
        };
        let request = StepRequest { goal, plan, index, snapshot: &snapshot, image: image.as_ref(), refused };
        let reply = Gateway::new(transport, roles).with_provider(self.ports.provider_id).step(&request);
        model_event(reply, |proposal| Event::StepProposed { proposal, snapshot })
    }

    fn execute(&mut self, command: Command) -> Result<Vec<Event>, RunnerError> {
        let gateway = self.ports.model.map(|(t, r)| Gateway::new(t, r).with_provider(self.ports.provider_id));
        Ok(match command {
            Command::Say(text) => {
                let line = text_of(&text);
                self.ports.captions.show(&line)?;
                if let Some(out) = self.ports.speech_out.as_deref_mut() {
                    if let Err(e) = out.speak(&line) {
                        tracing::warn!(error = %e, "speech failed, caption only");
                    }
                }
                Vec::new()
            }
            Command::Listen => vec![self.listen()],
            Command::ShowBox { rect, label } => {
                self.ports.boxes.show(rect, &label)?;
                Vec::new()
            }
            Command::HideBox => {
                self.ports.boxes.hide()?;
                Vec::new()
            }
            Command::ShowPicture(hint) => {
                self.ports.captions.picture(&hint)?;
                Vec::new()
            }
            Command::Log { event, text, route_id, goal_kind } => {
                let session = self.session_id.clone();
                self.write_log(LogEntry { at: String::new(), session, event, text, route_id, goal_kind })?;
                Vec::new()
            }
            Command::CloseSession { session } => {
                let text = "resume_declined".to_string();
                let entry = LogEntry {
                    at: String::new(),
                    session,
                    event: LogEvent::SessionEnd,
                    text,
                    route_id: None,
                    goal_kind: None,
                };
                self.write_log(entry)?;
                Vec::new()
            }
            Command::FindUnfinished => {
                let found = self.ports.log.unfinished().unwrap_or_else(|e| {
                    tracing::warn!(error = %e, "cannot read the log, nothing to resume");
                    None
                });
                vec![Event::UnfinishedFound(found)]
            }
            Command::FindRoutes { goal_kind } => {
                let found = match self.ports.routes {
                    Some(store) => store.best(&goal_kind).unwrap_or_else(|e| {
                        tracing::warn!(error = %e, "cannot read learned routes, asking the model");
                        Vec::new()
                    }),
                    None => Vec::new(),
                };
                vec![Event::LearnedFound(found)]
            }
            Command::SaveRoute(route) => {
                if let Some(store) = self.ports.routes {
                    if let Err(e) = store.record_success(&route) {
                        tracing::warn!(error = %e, "the route was not saved");
                    }
                }
                Vec::new()
            }
            Command::RecordFailure { goal_kind, route_id } => {
                if let Some(store) = self.ports.routes {
                    let today = OffsetDateTime::from(self.ports.clock.now()).date().to_string();
                    if let Err(e) = store.record_failure(&goal_kind, &route_id, &today) {
                        tracing::warn!(error = %e, "the route failure was not recorded");
                    }
                }
                Vec::new()
            }
            Command::Observe { probe, after_ms } => self.observe(probe, after_ms),
            Command::AskGoal(conversation) => vec![match &gateway {
                Some(g) => model_event(g.goal_turn(&conversation), Event::GoalTurned),
                None => Event::ModelFailed,
            }],
            Command::AskRoutes { goal, goal_kind } => vec![match &gateway {
                Some(g) => model_event(g.routes(&goal, &goal_kind, &self.guide.profile), Event::RoutesProposed),
                None => Event::ModelFailed,
            }],
            Command::AskPlan { goal, route } => vec![match (&gateway, self.ports.screen.snapshot()) {
                (Some(g), Ok(snapshot)) => model_event(g.plan(&goal, &route, &snapshot), Event::Planned),
                _ => Event::ModelFailed,
            }],
            Command::AskStep { goal, plan, index, refused, unmask } => {
                vec![self.ask_step(&goal, &plan, index, refused.as_deref(), unmask)]
            }
            Command::InspectInstall(target) => {
                let facts = match self.ports.installs {
                    Some(i) => i.inspect(&target).unwrap_or_else(|e| {
                        tracing::warn!(error = %e, "installer check failed, treated as unverified");
                        InstallFacts::default()
                    }),
                    None => InstallFacts::default(),
                };
                vec![Event::InstallInspected(facts)]
            }
        })
    }
}
