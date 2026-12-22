use dh_check::{before_check, box_visible, resolve, Before, Resolved, RevealHint, WatchState, Watcher};
use dh_ports::Hit;
use dh_text::TextKey;
use dh_types::{Element, LearnedRoute, LearnedStep, LogEvent, Point, Snapshot, StepKind};

/// Refused checks of one step that fail the route (D19).
pub const MAX_REFUSALS: u32 = 3;
/// Steps in a row the person confirmed but the checker did not, that fail the route (D19).
pub const MAX_UNCONFIRMED_IN_ROW: u32 = 2;

/// Delay between observations while the box is shown (D14).
const TICK_MS: u64 = 150;
/// Delay before looking again at a hidden target.
const HIDDEN_RETRY_MS: u64 = 500;
/// Delay before looking again after a refused check or a failed read.
const RETRY_MS: u64 = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Idle,
    Guiding,
    AskingDidItWork,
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
    RouteStarted { route: LearnedRoute },
    Observed { snapshot: Snapshot, hit: Option<Hit>, now_ms: u64 },
    ObserveFailed,
    Pressed { button: Button, now_ms: u64 },
}

/// A sentence for the person: from the catalogue, or written in the route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Text {
    Key(TextKey),
    Free(String),
}

/// Something the runner must do, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Say(Text),
    /// Take a snapshot after `after_ms`, and hit-test `probe` when given.
    Observe {
        probe: Option<Point>,
        after_ms: u64,
    },
    ShowBox {
        rect: dh_types::Rect,
        label: String,
    },
    HideBox,
    Log {
        event: LogEvent,
        text: String,
        route_id: Option<String>,
    },
}

#[derive(Debug)]
struct Shown {
    target: Element,
    window_title: String,
    watcher: Watcher,
    box_on: bool,
    said_covered: bool,
}

#[derive(Debug)]
struct Session {
    route: LearnedRoute,
    step: usize,
    refusals: u32,
    unconfirmed_in_row: u32,
    shown: Option<Shown>,
    last_hint: Option<RevealHint>,
    person_says_done: bool,
}

#[derive(Debug)]
pub struct Guide {
    state: State,
    session: Option<Session>,
}

impl Default for Guide {
    fn default() -> Self {
        Self { state: State::Idle, session: None }
    }
}

fn hint_text(hint: RevealHint) -> TextKey {
    match hint {
        RevealHint::BringForward => TextKey::RevealBringForward,
        RevealHint::Scroll => TextKey::RevealScroll,
        RevealHint::OpenMenu => TextKey::RevealOpenMenu,
        RevealHint::Widen => TextKey::RevealWiden,
    }
}

fn say(key: TextKey) -> Command {
    Command::Say(Text::Key(key))
}

impl Guide {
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

    pub fn handle(&mut self, event: Event) -> Vec<Command> {
        match (self.state, event) {
            (State::Idle, Event::HelpPressed) => vec![say(TextKey::HelpNotYet)],
            (State::Idle, Event::RouteStarted { route }) => self.start(route),
            (State::Guiding, Event::Observed { snapshot, hit, now_ms }) => self.observed(snapshot, hit, now_ms),
            (State::Guiding, Event::ObserveFailed) => vec![Command::Observe { probe: None, after_ms: RETRY_MS }],
            (State::Guiding, Event::Pressed { button, .. }) => self.pressed_guiding(button),
            (State::AskingDidItWork, Event::Pressed { button, now_ms }) => self.answered(button, now_ms),
            _ => Vec::new(),
        }
    }

    fn start(&mut self, route: LearnedRoute) -> Vec<Command> {
        let mut out = vec![
            Command::Log { event: LogEvent::Goal, text: route.goal_kind.clone(), route_id: None },
            Command::Log {
                event: LogEvent::RouteChosen,
                text: route.app_key.clone(),
                route_id: Some(route.route_id.clone()),
            },
        ];
        self.session = Some(Session {
            route,
            step: 0,
            refusals: 0,
            unconfirmed_in_row: 0,
            shown: None,
            last_hint: None,
            person_says_done: false,
        });
        self.state = State::Guiding;
        out.extend(self.enter_step());
        out
    }

    fn current(&self) -> Option<(&Session, &LearnedStep)> {
        let s = self.session.as_ref()?;
        Some((s, s.route.steps.get(s.step)?))
    }

    fn route_id(&self) -> Option<String> {
        self.session.as_ref().map(|s| s.route.route_id.clone())
    }

    fn log(&self, event: LogEvent, text: impl Into<String>) -> Command {
        Command::Log { event, text: text.into(), route_id: self.route_id() }
    }

    fn enter_step(&mut self) -> Vec<Command> {
        let Some((_, step)) = self.current() else { return self.finish() };
        let step = step.clone();
        if let Some(s) = self.session.as_mut() {
            s.refusals = 0;
            s.shown = None;
            s.last_hint = None;
            s.person_says_done = false;
        }
        match step.kind {
            StepKind::OnPc => vec![Command::Observe { probe: None, after_ms: 0 }],
            StepKind::OffPc => vec![
                Command::Say(Text::Free(step.say.clone())),
                say(TextKey::OffPcPressDone),
                self.log(LogEvent::StepShown, step.say),
            ],
        }
    }

    fn next_step(&mut self, confirmed: bool) -> Vec<Command> {
        let Some((_, step)) = self.current() else { return self.finish() };
        let said = step.say.clone();
        let mut out = Vec::new();
        if self.session.as_ref().is_some_and(|s| s.shown.as_ref().is_some_and(|sh| sh.box_on)) {
            out.push(Command::HideBox);
        }
        if confirmed {
            out.push(self.log(LogEvent::StepDone, said));
        } else {
            out.push(self.log(LogEvent::StepUnconfirmed, said));
        }
        let Some(s) = self.session.as_mut() else { return out };
        s.unconfirmed_in_row = if confirmed { 0 } else { s.unconfirmed_in_row + 1 };
        if s.unconfirmed_in_row >= MAX_UNCONFIRMED_IN_ROW {
            out.extend(self.fail());
            return out;
        }
        s.step += 1;
        self.state = State::Guiding;
        out.extend(self.enter_step());
        out
    }

    fn finish(&mut self) -> Vec<Command> {
        let out = vec![say(TextKey::GoalReached), self.log(LogEvent::SessionEnd, "goal_reached")];
        self.reset();
        out
    }

    fn fail(&mut self) -> Vec<Command> {
        let mut out = Vec::new();
        if self.session.as_ref().is_some_and(|s| s.shown.as_ref().is_some_and(|sh| sh.box_on)) {
            out.push(Command::HideBox);
        }
        let step = self.session.as_ref().map_or(0, |s| s.step);
        out.push(say(TextKey::RouteFailed));
        out.push(self.log(LogEvent::RouteFailed, format!("step {step}")));
        out.push(self.log(LogEvent::SessionEnd, "route_failed"));
        self.reset();
        out
    }

    fn reset(&mut self) {
        self.session = None;
        self.state = State::Idle;
    }

    fn refuse(&mut self) -> Vec<Command> {
        let Some(s) = self.session.as_mut() else { return Vec::new() };
        s.refusals += 1;
        s.shown = None;
        if s.refusals >= MAX_REFUSALS {
            return self.fail();
        }
        vec![Command::Observe { probe: None, after_ms: RETRY_MS }]
    }

    fn observed(&mut self, snapshot: Snapshot, hit: Option<Hit>, now_ms: u64) -> Vec<Command> {
        let Some((session, step)) = self.current() else { return Vec::new() };
        if step.kind == StepKind::OffPc {
            return Vec::new();
        }
        let (Some(selector), Some(expect)) = (step.target.clone(), step.expect.clone()) else {
            return self.refuse();
        };
        let said = step.say.clone();
        if session.shown.is_none() {
            return self.check_before(&selector, expect, said, snapshot, hit, now_ms);
        }
        self.watch(&selector, snapshot, hit, now_ms)
    }

    fn check_before(
        &mut self,
        selector: &dh_types::Selector,
        expect: dh_types::Expectation,
        said: String,
        snapshot: Snapshot,
        hit: Option<Hit>,
        now_ms: u64,
    ) -> Vec<Command> {
        match before_check(selector, &snapshot, hit.as_ref()) {
            Before::Valid { target, needs_probe: true } => {
                vec![Command::Observe { probe: Some(target.rect.centre()), after_ms: 0 }]
            }
            Before::Valid { target, needs_probe: false } => {
                let rect = target.rect;
                let centre = rect.centre();
                let window_title = snapshot.window_title.clone();
                let watcher = Watcher::new(snapshot, expect, now_ms);
                let log = self.log(LogEvent::StepShown, said.clone());
                if let Some(s) = self.session.as_mut() {
                    s.shown = Some(Shown { target, window_title, watcher, box_on: true, said_covered: false });
                    s.last_hint = None;
                }
                vec![
                    Command::ShowBox { rect, label: said.clone() },
                    Command::Say(Text::Free(said)),
                    log,
                    Command::Observe { probe: Some(centre), after_ms: TICK_MS },
                ]
            }
            Before::Hidden(hint) => {
                let mut out = Vec::new();
                if let Some(s) = self.session.as_mut() {
                    if s.last_hint != Some(hint) {
                        s.last_hint = Some(hint);
                        out.push(say(hint_text(hint)));
                    }
                }
                out.push(Command::Observe { probe: None, after_ms: HIDDEN_RETRY_MS });
                out
            }
            Before::Refused(reason) => {
                tracing::info!(?reason, "step check refused");
                self.refuse()
            }
        }
    }

    fn watch(
        &mut self,
        selector: &dh_types::Selector,
        snapshot: Snapshot,
        hit: Option<Hit>,
        now_ms: u64,
    ) -> Vec<Command> {
        let Some(s) = self.session.as_mut() else { return Vec::new() };
        let Some(shown) = s.shown.as_mut() else { return Vec::new() };
        let mut out = Vec::new();
        if let Resolved::Target(t) = resolve(selector, &snapshot) {
            shown.target = t.clone();
        }
        let probe = Some(shown.target.rect.centre());
        let state = shown.watcher.observe(&snapshot, now_ms);
        let person_says_done = std::mem::take(&mut s.person_says_done);
        match state {
            WatchState::Done => return self.next_step(true),
            WatchState::NotTestable => {
                tracing::info!("expected change appeared by itself, step not testable");
                if shown.box_on {
                    out.push(Command::HideBox);
                }
                out.extend(self.refuse());
                return out;
            }
            WatchState::TimedOut => return self.ask_did_it_work(),
            WatchState::Waiting if person_says_done => return self.ask_did_it_work(),
            WatchState::Waiting => {}
        }
        let visible = box_visible(&shown.target, &shown.window_title, hit.as_ref());
        let covered = hit.as_ref().is_some_and(|h| h.window_title != shown.window_title);
        if visible && !shown.box_on {
            shown.box_on = true;
            shown.said_covered = false;
            out.push(Command::ShowBox { rect: shown.target.rect, label: String::new() });
        } else if !visible && shown.box_on {
            shown.box_on = false;
            out.push(Command::HideBox);
            if covered && !shown.said_covered {
                shown.said_covered = true;
                out.push(say(TextKey::RevealBringForward));
            }
        }
        out.push(Command::Observe { probe, after_ms: TICK_MS });
        out
    }

    fn ask_did_it_work(&mut self) -> Vec<Command> {
        self.state = State::AskingDidItWork;
        vec![say(TextKey::DidItWork)]
    }

    fn pressed_guiding(&mut self, button: Button) -> Vec<Command> {
        let Some((session, step)) = self.current() else { return Vec::new() };
        let on_pc = step.kind == StepKind::OnPc;
        let said = step.say.clone();
        let hint = session.last_hint;
        match button {
            Button::Done if !on_pc => self.next_step(true),
            Button::Done => {
                if let Some(s) = self.session.as_mut() {
                    s.person_says_done = s.shown.is_some();
                }
                Vec::new()
            }
            Button::Repeat => match hint {
                Some(h) if on_pc && session.shown.is_none() => vec![say(hint_text(h))],
                _ => vec![Command::Say(Text::Free(said))],
            },
            Button::Stuck => vec![say(TextKey::StuckNoted)],
            Button::Yes | Button::No => Vec::new(),
        }
    }

    fn answered(&mut self, button: Button, now_ms: u64) -> Vec<Command> {
        match button {
            Button::Yes => self.next_step(false),
            Button::No => {
                let Some((_, step)) = self.current() else { return Vec::new() };
                let said = step.say.clone();
                let Some(s) = self.session.as_mut() else { return Vec::new() };
                self.state = State::Guiding;
                match s.shown.as_mut() {
                    Some(shown) => {
                        shown.watcher.restart(now_ms);
                        vec![
                            Command::Say(Text::Free(said)),
                            Command::Observe { probe: Some(shown.target.rect.centre()), after_ms: 0 },
                        ]
                    }
                    None => vec![Command::Observe { probe: None, after_ms: 0 }],
                }
            }
            Button::Repeat => vec![say(TextKey::DidItWork)],
            Button::Done | Button::Stuck => Vec::new(),
        }
    }
}
