use dh_check::{RevealHint, Watcher};
use dh_model::{GoalTurn, Turn};
use dh_ports::Hit;
use dh_safety::{RemoteAsker, RuleSet};
use dh_text::TextKey;
use dh_types::{
    Element, Expectation, InstallFacts, InstallTarget, LearnedRoute, LearnedStep, LogEvent, PictureHint, Point,
    Profile, Rect, Route, RoutePlan, RouteProposal, Selector, Snapshot, StepProposal, Unfinished,
};

/// Refused proposals or checks of one step that fail the route; a replan counts as one (D19).
pub const MAX_REFUSALS: u32 = 3;
/// Steps in a row the person confirmed but the checker did not, that fail the route (D19).
pub const MAX_UNCONFIRMED_IN_ROW: u32 = 2;
/// Silences in a row after which deskhelper stops listening and the question waits (D44).
pub(crate) const MAX_SILENCES: u32 = 2;

/// Delay between observations while the box is shown (D14).
pub(crate) const TICK_MS: u64 = 150;
/// Delay before looking again at a hidden target.
pub(crate) const HIDDEN_RETRY_MS: u64 = 500;
/// Delay before looking again after a refused check or a failed read.
pub(crate) const RETRY_MS: u64 = 1_000;
/// Delay before asking again after a reveal step.
pub(crate) const REVEAL_WAIT_MS: u64 = 3_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Idle,
    OfferingResume,
    AskingGoal,
    ConfirmingGoal,
    ChoosingRoute,
    Planning,
    Guiding,
    AskingDidItWork,
    Warning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Done,
    Repeat,
    Stuck,
    Yes,
    No,
}

/// Something that happened, from the person or from the runner. `now_ms` counts from the
/// start of the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    HelpPressed,
    /// A written step list or a learned route starts directly (M2 scenarios).
    RouteStarted {
        route: LearnedRoute,
    },
    /// What the person said or typed; `None` is silence.
    Heard(Option<String>),
    Observed {
        snapshot: Snapshot,
        hit: Option<Hit>,
        now_ms: u64,
    },
    ObserveFailed,
    Pressed {
        button: Button,
        now_ms: u64,
    },
    GoalTurned(GoalTurn),
    RoutesProposed(RouteProposal),
    Planned(RoutePlan),
    /// The model's step, with the snapshot it was proposed against.
    StepProposed {
        proposal: StepProposal,
        snapshot: Snapshot,
    },
    /// The model could not be reached, or replied malformed twice.
    ModelFailed,
    InstallInspected(InstallFacts),
    /// The RouteStore's learned routes for the goal kind, best first.
    LearnedFound(Vec<LearnedRoute>),
    /// The latest session in the log, when it was left unfinished.
    UnfinishedFound(Option<Unfinished>),
    /// The person closed the panel: the session ends, resumable (D44).
    PanelClosed,
    /// The microphone failed; answers are typed from now on (D44).
    MicLost,
}

/// A sentence for the person: from the catalogue, filled in, or written by the model or a route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Text {
    Key(TextKey),
    Filled(TextKey, Vec<(&'static str, String)>),
    Free(String),
}

/// Something the runner must do, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Say(Text),
    /// Wait for the person's answer, spoken or typed.
    Listen,
    /// Take a snapshot after `after_ms`, and hit-test `probe` when given.
    Observe {
        probe: Option<Point>,
        after_ms: u64,
    },
    ShowBox {
        rect: Rect,
        label: String,
    },
    HideBox,
    ShowPicture(PictureHint),
    Log {
        event: LogEvent,
        text: String,
        route_id: Option<String>,
        goal_kind: Option<String>,
    },
    AskGoal(Vec<Turn>),
    AskRoutes {
        goal: String,
        goal_kind: String,
    },
    /// Take a snapshot and ask for the route's plan against it.
    AskPlan {
        goal: String,
        route: Route,
    },
    /// Take a snapshot, capture and redact it, and ask for the plan step's proposal.
    AskStep {
        goal: String,
        plan: RoutePlan,
        index: usize,
        refused: Option<String>,
        unmask: Option<Rect>,
    },
    InspectInstall(InstallTarget),
    /// The route reached its goal: add a success and keep its steps.
    SaveRoute(LearnedRoute),
    RecordFailure {
        goal_kind: String,
        route_id: String,
    },
    FindRoutes {
        goal_kind: String,
    },
    FindUnfinished,
    /// Write `session_end` for an earlier session the person chose not to resume.
    CloseSession {
        session: String,
    },
}

/// What a warning or question waits for the person to answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Waiting {
    /// D25: is this unexpected administrator change needed for the goal?
    AdminNeeded,
    /// D25: the person did not know; go on anyway?
    AdminGoOn,
    /// D27: who asked for the remote-access tool?
    RemoteWho,
    /// D10, D26, D27: a warned step; go on anyway?
    DangerGoOn,
    /// D31: is there personal information in the area to read?
    PersonalInfo,
    /// The plan is announced; shall we start?
    StartPlan,
}

/// A step resolved to a target but not shown yet.
#[derive(Debug, Clone)]
pub(crate) struct Pending {
    pub selector: Selector,
    pub expect: Expectation,
    pub say: String,
    pub tags: Vec<String>,
}

#[derive(Debug)]
pub(crate) struct Shown {
    pub target: Element,
    pub window_title: String,
    pub watcher: Watcher,
    pub box_on: bool,
    pub said_covered: bool,
}

/// One session, from the help button to the goal.
#[derive(Debug, Default)]
pub(crate) struct Session {
    pub conversation: Vec<Turn>,
    pub silences: u32,
    pub goal: Option<(String, String)>,
    pub routes: Vec<Route>,
    pub failed_routes: Vec<String>,
    /// Learned routes that failed or were stopped this session, apart from the model's route ids.
    pub failed_learned: Vec<String>,
    pub route: Option<Route>,
    pub plan: Option<RoutePlan>,
    pub learned: Option<LearnedRoute>,
    pub step: usize,
    pub refusals: u32,
    pub unconfirmed_in_row: u32,
    pub last_snapshot: Option<Snapshot>,
    pub pending: Option<Pending>,
    pub shown: Option<Shown>,
    pub last_hint: Option<RevealHint>,
    pub person_says_done: bool,
    pub off_pc_waiting: bool,
    pub reveal_waiting: bool,
    pub admin_confirmed: bool,
    pub remote_asker: Option<RemoteAsker>,
    pub unmask: Option<Rect>,
    pub reads_asked: bool,
    pub install_facts: Option<InstallFacts>,
    pub waiting: Option<Waiting>,
    pub overridden: bool,
    /// A target that passed the Step Checker and waits for the Safety Gate or the person.
    pub staged: Option<(Snapshot, Element)>,
    /// The learned step's target failed; this step is proposed by the model instead.
    pub fallback: bool,
    pub learned_routes: Vec<LearnedRoute>,
    pub routes_asked: bool,
    pub resume: Option<Unfinished>,
    /// Route and step to resume at, once the learned routes are known.
    pub resume_at: Option<(String, usize)>,
    pub confirmed_steps: Vec<LearnedStep>,
}

impl Session {
    pub fn goal_text(&self) -> String {
        self.goal.as_ref().map(|g| g.0.clone()).unwrap_or_default()
    }
    pub fn goal_kind(&self) -> String {
        self.goal
            .as_ref()
            .map(|g| g.1.clone())
            .or_else(|| self.learned.as_ref().map(|l| l.goal_kind.clone()))
            .unwrap_or_default()
    }
    pub fn route_id(&self) -> Option<String> {
        self.route.as_ref().map(|r| r.id.clone()).or_else(|| self.learned.as_ref().map(|l| l.route_id.clone()))
    }
    /// Resets everything that belongs to one step.
    pub fn new_step(&mut self) {
        self.refusals = 0;
        self.pending = None;
        self.shown = None;
        self.last_hint = None;
        self.person_says_done = false;
        self.off_pc_waiting = false;
        self.reveal_waiting = false;
        self.remote_asker = None;
        self.unmask = None;
        self.reads_asked = false;
        self.install_facts = None;
        self.overridden = false;
        self.staged = None;
        self.fallback = false;
    }
    /// A learned step is being replayed, not proposed.
    pub fn replaying(&self) -> bool {
        self.learned.is_some() && !self.fallback
    }
}

pub struct Guide {
    pub(crate) state: State,
    pub(crate) session: Option<Session>,
    pub(crate) profile: Profile,
    pub(crate) rules: Option<RuleSet>,
    /// A provider is set up, so a session can ask the model.
    pub(crate) model_ready: bool,
}

impl std::fmt::Debug for Guide {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Guide").field("state", &self.state).field("model_ready", &self.model_ready).finish()
    }
}

impl Default for Guide {
    fn default() -> Self {
        Self::new(Profile::default(), false)
    }
}

pub(crate) fn say(key: TextKey) -> Command {
    Command::Say(Text::Key(key))
}

impl Guide {
    pub fn new(profile: Profile, model_ready: bool) -> Self {
        Self { state: State::Idle, session: None, profile, rules: RuleSet::shipped().ok(), model_ready }
    }

    pub fn state(&self) -> State {
        self.state
    }

    /// No session is running, so deskhelper may close for an update (D42).
    pub fn is_idle(&self) -> bool {
        self.state == State::Idle
    }

    /// The step being guided, counted from 0.
    pub fn step_index(&self) -> Option<usize> {
        self.session.as_ref().map(|s| s.step)
    }

    pub(crate) fn log(&self, event: LogEvent, text: impl Into<String>) -> Command {
        Command::Log {
            event,
            text: text.into(),
            route_id: self.session.as_ref().and_then(Session::route_id),
            goal_kind: None,
        }
    }

    pub(crate) fn end(&mut self) {
        self.session = None;
        self.state = State::Idle;
    }

    /// No log line: the session stays unfinished, so the next help press offers it (F29).
    fn panel_closed(&mut self) -> Vec<Command> {
        if self.session.is_none() {
            return Vec::new();
        }
        self.end();
        vec![Command::HideBox]
    }

    fn mic_lost(&self) -> Vec<Command> {
        if self.session.is_none() {
            return Vec::new();
        }
        vec![say(TextKey::MicLost)]
    }

    pub fn handle(&mut self, event: Event) -> Vec<Command> {
        use State as S;
        if matches!(event, Event::Heard(Some(_)) | Event::Pressed { .. }) {
            if let Some(s) = self.session.as_mut() {
                s.silences = 0;
            }
        }
        match (self.state, event) {
            (_, Event::PanelClosed) => self.panel_closed(),
            (_, Event::MicLost) => self.mic_lost(),
            (S::AskingGoal, Event::Pressed { button: Button::Repeat, .. }) => self.question(),
            (S::Idle, Event::HelpPressed) if self.model_ready => self.offer_resume(),
            (S::OfferingResume, Event::UnfinishedFound(u)) => self.unfinished_found(u),
            (S::OfferingResume, Event::Heard(text)) => self.resume_answer(text),
            (S::ChoosingRoute, Event::LearnedFound(routes)) => self.learned_found(routes),
            (S::Idle, Event::HelpPressed) => vec![say(TextKey::HelpNotYet)],
            (S::Idle, Event::RouteStarted { route }) => self.start_learned(route),
            (S::AskingGoal, Event::Heard(text)) => self.goal_heard(text),
            (S::AskingGoal, Event::GoalTurned(turn)) => self.goal_turned(turn),
            (S::ConfirmingGoal, Event::Heard(text)) => self.goal_confirmed(text),
            (S::OfferingResume | S::ConfirmingGoal | S::Planning | S::Warning, Event::Pressed { button, .. }) => {
                self.answer_button(button)
            }
            (S::ChoosingRoute, Event::RoutesProposed(p)) => self.routes_proposed(p),
            (S::Planning, Event::Planned(plan)) => self.planned(plan),
            (S::Planning, Event::Heard(text)) => self.plan_answer(text),
            (S::Warning, Event::Heard(text)) => self.warning_answer(text),
            (S::Warning | S::Guiding, Event::InstallInspected(facts)) => self.install_inspected(facts),
            (S::Guiding, Event::Observed { snapshot, hit, now_ms }) => self.observed(snapshot, hit, now_ms),
            (S::Guiding, Event::ObserveFailed) => vec![Command::Observe { probe: None, after_ms: RETRY_MS }],
            (S::Guiding, Event::StepProposed { proposal, snapshot }) => self.step_proposed(proposal, snapshot),
            (S::Guiding, Event::Pressed { button, .. }) => self.pressed_guiding(button),
            (S::Guiding, Event::Heard(Some(text))) => match crate::answer::command(&text) {
                Some(button) => self.pressed_guiding(button),
                None => Vec::new(),
            },
            (S::AskingDidItWork, Event::Pressed { button, now_ms }) => self.answered(button, now_ms),
            (S::AskingDidItWork, Event::Heard(text)) => self.did_it_work_heard(text),
            (S::AskingGoal | S::ChoosingRoute | S::Planning | S::Guiding, Event::ModelFailed) => self.model_failed(),
            _ => Vec::new(),
        }
    }

    fn model_failed(&mut self) -> Vec<Command> {
        if self.state == State::Guiding {
            // A second malformed step reply counts as a refused proposal (D19).
            return self.refuse("the reply was malformed");
        }
        let out = vec![say(TextKey::ModelUnavailable), self.log(LogEvent::SessionEnd, "model_unavailable")];
        self.end();
        out
    }

    /// Buttons answer questions like spoken words.
    fn answer_button(&mut self, button: Button) -> Vec<Command> {
        let word = match button {
            Button::Yes | Button::Done => "oui",
            Button::No => "non",
            Button::Stuck => "je ne sais pas",
            Button::Repeat => return self.question(),
        };
        self.handle(Event::Heard(Some(word.to_string())))
    }

    /// The pending question, said again, then listening. « Répéter » calls it too: as a
    /// button press, it has already reset the silences, so listening resumes (D44).
    pub(crate) fn question(&self) -> Vec<Command> {
        if self.state == State::OfferingResume {
            return self.resume_question();
        }
        let key = match (self.state, self.session.as_ref().and_then(|s| s.waiting)) {
            (State::AskingGoal, _) => TextKey::WhatToDo,
            (State::AskingDidItWork, _) => TextKey::DidItWork,
            (State::ConfirmingGoal, _) => TextKey::IsThatRight,
            (_, Some(Waiting::AdminNeeded)) => TextKey::AdminUnexpected,
            (_, Some(Waiting::RemoteWho)) => TextKey::RemoteWhoAsked,
            (_, Some(Waiting::PersonalInfo)) => TextKey::PersonalInfoQuestion,
            (_, Some(Waiting::StartPlan)) => TextKey::ShallWeStart,
            _ => TextKey::GoOnAnyway,
        };
        vec![say(key), Command::Listen]
    }
}
