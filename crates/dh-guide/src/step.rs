//! One step: where it comes from, the Step Checker, the Safety Gate, the box and the
//! confirmation (D4, D14, D15, D19, D20).

use dh_check::{before_check, box_visible, resolve, typing_refusal, Before, Resolved, RevealHint, WatchState, Watcher};
use dh_ports::Hit;
use dh_safety::StepFacts;
use dh_text::TextKey;
use dh_types::{
    Element, Filled, LearnedRoute, LearnedStep, LogEvent, PictureHint, ProposalKind, Selector, Snapshot, StepKind,
    StepProposal, VerdictKind,
};

use crate::machine::{
    say, Button, Command, Confirmed, Guide, Pending, Session, Shown, State, Text, Waiting, HIDDEN_RETRY_MS,
    MAX_REFUSALS, MAX_UNCONFIRMED_IN_ROW, RETRY_MS, REVEAL_WAIT_MS, TICK_MS,
};

fn hint_text(hint: RevealHint) -> TextKey {
    match hint {
        RevealHint::BringForward => TextKey::RevealBringForward,
        RevealHint::Scroll => TextKey::RevealScroll,
        RevealHint::OpenMenu => TextKey::RevealOpenMenu,
        RevealHint::Widen => TextKey::RevealWiden,
    }
}

fn regex_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if "\\.+*?()|[]{}^$#&-~".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The window part of a remembered selector: the title's first segment, before " - ", with
/// digit runs generalised. The rest of a title often names the account or the document, which
/// must never reach `routes.json` (F15).
pub(crate) fn window_pattern(title: &str) -> String {
    let first = title.split(" - ").next().unwrap_or_default().trim();
    let mut out = String::from("^");
    let mut in_digits = false;
    for c in first.chars() {
        if c.is_ascii_digit() {
            if !in_digits {
                out.push_str("\\d+");
            }
            in_digits = true;
        } else {
            in_digits = false;
            out.push_str(&regex_escape(&c.to_string()));
        }
    }
    out
}

/// The selector a step is remembered by: type, exact name, the window's title pattern.
fn selector_for(element: &Element, snapshot: &Snapshot) -> Selector {
    Selector {
        control_type: element.control_type,
        name: Some(element.name.clone()),
        name_pattern: None,
        automation_id: element.automation_id.clone(),
        window_pattern: window_pattern(&snapshot.window_title),
    }
}

impl Guide {
    pub(crate) fn start_learned(&mut self, route: LearnedRoute) -> Vec<Command> {
        let out = vec![
            Command::Log { event: LogEvent::Goal, text: route.goal_kind.clone(), route_id: None, goal_kind: None },
            Command::Log {
                event: LogEvent::RouteChosen,
                text: "learned".into(),
                route_id: Some(route.route_id.clone()),
                goal_kind: None,
            },
        ];
        self.session = Some(Session { learned: Some(route), ..Session::default() });
        self.state = State::Guiding;
        let mut out = out;
        out.extend(self.enter_step());
        out
    }

    fn total_steps(&self) -> usize {
        let Some(s) = self.session.as_ref() else { return 0 };
        match (&s.learned, &s.plan) {
            (Some(l), _) => l.steps.len(),
            (None, Some(p)) => p.steps.len(),
            _ => 0,
        }
    }

    pub(crate) fn enter_step(&mut self) -> Vec<Command> {
        let total = self.total_steps();
        let Some(s) = self.session.as_mut() else { return Vec::new() };
        if s.step >= total {
            return self.finish();
        }
        s.new_step();
        if let (true, Some(learned)) = (s.replaying(), &s.learned) {
            let step = learned.steps[s.step].clone();
            return match step.kind {
                StepKind::OnPc => {
                    if let (Some(selector), Some(expect)) = (step.target, step.expect) {
                        s.pending = Some(Pending { selector, expect, say: step.say, tags: Vec::new() });
                    }
                    vec![Command::Observe { probe: None, after_ms: 0 }]
                }
                StepKind::OffPc => {
                    s.off_pc_waiting = true;
                    let log = self.log(LogEvent::StepShown, step.say.clone());
                    vec![Command::Say(Text::Free(step.say)), say(TextKey::OffPcPressDone), log]
                }
            };
        }
        let reads = s.plan.as_ref().and_then(|p| p.steps.get(s.step)).and_then(|p| p.reads.clone());
        let mut out = vec![Command::Say(Text::Filled(
            TextKey::StepOf,
            vec![("index", (s.step + 1).to_string()), ("count", total.to_string())],
        ))];
        if reads.is_some() {
            s.waiting = Some(Waiting::PersonalInfo);
            self.state = State::Warning;
            out.extend([say(TextKey::PersonalInfoQuestion), Command::Listen]);
            return out;
        }
        out.push(self.ask_step(None));
        out
    }

    pub(crate) fn ask_step(&self, refused: Option<String>) -> Command {
        let s = self.session.as_ref();
        Command::AskStep {
            goal: s.map(Session::goal_text).unwrap_or_default(),
            plan: s
                .and_then(|s| s.plan.clone())
                .unwrap_or(dh_types::RoutePlan { route_id: String::new(), steps: vec![] }),
            index: s.map_or(0, |s| s.step),
            refused,
            unmask: s.and_then(|s| s.unmask),
        }
    }

    pub(crate) fn refuse(&mut self, reason: &str) -> Vec<Command> {
        tracing::info!(reason, "step refused");
        let mut out = self.hide_box();
        let Some(s) = self.session.as_mut() else { return out };
        s.refusals += 1;
        s.shown = None;
        s.staged = None;
        let can_fall_back = s.replaying() && self.model_ready && s.goal.is_some() && s.plan.is_some();
        if s.refusals >= MAX_REFUSALS && can_fall_back {
            // The learned target no longer matches: the model proposes this step instead.
            s.fallback = true;
            s.refusals = 0;
            s.pending = None;
            out.push(self.ask_step(Some(reason.to_string())));
            return out;
        }
        if s.refusals >= MAX_REFUSALS {
            out.extend(self.route_failed());
            return out;
        }
        if s.replaying() {
            out.push(Command::Observe { probe: None, after_ms: RETRY_MS });
        } else {
            s.pending = None;
            out.push(self.ask_step(Some(reason.to_string())));
        }
        out
    }

    pub(crate) fn step_proposed(&mut self, proposal: StepProposal, snapshot: Snapshot) -> Vec<Command> {
        let Some(s) = self.session.as_mut() else { return Vec::new() };
        s.last_snapshot = Some(snapshot.clone());
        match proposal.kind {
            ProposalKind::Replan => {
                s.refusals += 1;
                if s.refusals >= MAX_REFUSALS {
                    return self.route_failed();
                }
                let route = s.route.clone();
                let goal = s.goal_text();
                self.state = State::Planning;
                match route {
                    Some(route) => vec![say(TextKey::Thinking), Command::AskPlan { goal, route }],
                    None => self.route_failed(),
                }
            }
            ProposalKind::Reveal => {
                s.reveal_waiting = true;
                vec![Command::Say(Text::Free(proposal.say)), Command::Observe { probe: None, after_ms: REVEAL_WAIT_MS }]
            }
            ProposalKind::OffPc => {
                s.off_pc_waiting = true;
                let picture = proposal
                    .picture
                    .clone()
                    .unwrap_or(PictureHint { device: "smartphone".into(), label: String::new() });
                let log = self.log(LogEvent::StepShown, proposal.say.clone());
                vec![
                    Command::Say(Text::Free(proposal.say)),
                    Command::ShowPicture(picture),
                    say(TextKey::OffPcPressDone),
                    log,
                ]
            }
            ProposalKind::OnPc => {
                let target = proposal.target_ref.and_then(|r| snapshot.elements.iter().find(|e| e.id == r)).cloned();
                let Some(target) = target else { return self.refuse("target_ref is not an element of the screen") };
                if Some(target.control_type) != proposal.target_type {
                    return self.refuse("target_type differs from the element's type");
                }
                if target.name.trim().is_empty() {
                    return self.refuse("the target has no name; choose a named element");
                }
                let Some(expect) = proposal.expect.clone() else { return self.refuse("expect is missing") };
                s.pending = Some(Pending {
                    selector: selector_for(&target, &snapshot),
                    expect,
                    say: proposal.say,
                    tags: proposal.tags,
                });
                self.check_before(snapshot, None)
            }
        }
    }

    pub(crate) fn observed(&mut self, snapshot: Snapshot, hit: Option<Hit>, now_ms: u64) -> Vec<Command> {
        let Some(s) = self.session.as_mut() else { return Vec::new() };
        if s.reveal_waiting {
            s.reveal_waiting = false;
            return vec![self.ask_step(None)];
        }
        if s.off_pc_waiting || s.pending.is_none() {
            return Vec::new();
        }
        if s.shown.is_none() {
            return self.check_before_at(snapshot, hit, now_ms);
        }
        self.watch(snapshot, hit, now_ms)
    }

    fn check_before(&mut self, snapshot: Snapshot, hit: Option<Hit>) -> Vec<Command> {
        self.check_before_at(snapshot, hit, 0)
    }

    fn check_before_at(&mut self, snapshot: Snapshot, hit: Option<Hit>, now_ms: u64) -> Vec<Command> {
        let Some(s) = self.session.as_mut() else { return Vec::new() };
        let Some(pending) = s.pending.clone() else { return Vec::new() };
        match before_check(&pending.selector, &snapshot, hit.as_ref()) {
            Before::Valid { target, needs_probe: true } => {
                vec![Command::Observe { probe: Some(target.rect.centre()), after_ms: 0 }]
            }
            Before::Valid { target, needs_probe: false } => {
                if let Some(reason) = typing_refusal(&pending.expect, &target) {
                    return self.refuse(&format!("{reason:?}"));
                }
                s.staged = Some((snapshot, target));
                s.last_hint = None;
                self.gate(now_ms)
            }
            Before::Hidden(hint) => {
                let mut out = Vec::new();
                if s.last_hint != Some(hint) {
                    s.last_hint = Some(hint);
                    out.push(say(hint_text(hint)));
                }
                out.push(Command::Observe { probe: None, after_ms: HIDDEN_RETRY_MS });
                out
            }
            Before::Refused(reason) => self.refuse(&format!("{reason:?}")),
        }
    }

    /// Rates the staged step and shows it, explains it, or asks the person first (D10, D25–D27).
    pub(crate) fn gate(&mut self, now_ms: u64) -> Vec<Command> {
        let Some(s) = self.session.as_ref() else { return Vec::new() };
        let (Some((snapshot, target)), Some(pending)) = (s.staged.clone(), s.pending.clone()) else {
            return Vec::new();
        };
        if s.overridden {
            return self.show(snapshot, target, now_ms);
        }
        let plan_step = s
            .plan
            .as_ref()
            .and_then(|p| p.steps.get(s.step))
            .or_else(|| s.learned.as_ref().and_then(|l| l.steps.get(s.step)).and_then(|st| st.plan_step.as_ref()))
            .cloned();
        if let Some(install) = plan_step.as_ref().and_then(|p| p.install.clone()) {
            if s.install_facts.is_none() {
                return vec![Command::InspectInstall(install)];
            }
        }
        let names: Vec<&str> = snapshot.elements.iter().map(|e| e.name.as_str()).collect();
        let goal_kind = s.goal_kind();
        let facts = StepFacts {
            goal_kind: &goal_kind,
            say: &pending.say,
            target_name: &target.name,
            screen_names: &names,
            tags: &pending.tags,
            plan_step: plan_step.as_ref(),
            target_elevated: snapshot.process_elevated,
            admin_confirmed: s.admin_confirmed,
            remote_asker: s.remote_asker,
            install: s.install_facts.as_ref(),
        };
        let verdict = match &self.rules {
            Some(rules) => rules.rate_step(&facts),
            // Rules that failed to load can rate nothing: every step is warned about.
            None => dh_types::Verdict::of(VerdictKind::Warn, "rules_unavailable", TextKey::GoOnAnyway),
        };
        let rule = verdict.rule.clone().unwrap_or_default();
        match verdict.kind {
            VerdictKind::Pass => self.show(snapshot, target, now_ms),
            VerdictKind::Explain => {
                let mut out: Vec<Command> = verdict.say.map(say).into_iter().collect();
                out.extend(self.show(snapshot, target, now_ms));
                out
            }
            VerdictKind::CheckGoal => {
                let waiting = if rule == "remote_access" { Waiting::RemoteWho } else { Waiting::AdminNeeded };
                if let Some(s) = self.session.as_mut() {
                    s.waiting = Some(waiting);
                }
                self.state = State::Warning;
                let mut out: Vec<Command> = verdict.say.map(say).into_iter().collect();
                out.push(Command::Listen);
                out
            }
            VerdictKind::Warn => {
                if let Some(s) = self.session.as_mut() {
                    s.waiting = Some(Waiting::DangerGoOn);
                }
                self.state = State::Warning;
                let mut out: Vec<Command> = verdict.say.map(say).into_iter().collect();
                out.push(self.helper_sentence());
                out.push(say(TextKey::GoOnAnyway));
                out.push(self.log(LogEvent::SafetyWarning, rule));
                out.push(Command::Listen);
                out
            }
        }
    }

    pub(crate) fn show(&mut self, snapshot: Snapshot, target: Element, now_ms: u64) -> Vec<Command> {
        let Some(s) = self.session.as_mut() else { return Vec::new() };
        let Some(pending) = s.pending.clone() else { return Vec::new() };
        let rect = target.rect;
        let window_title = snapshot.window_title.clone();
        s.last_snapshot = Some(snapshot.clone());
        s.shown = Some(Shown {
            target,
            window_title,
            watcher: Watcher::new(snapshot, pending.expect.clone(), pending.selector.clone(), now_ms),
            box_on: true,
            said_covered: false,
        });
        s.staged = None;
        self.state = State::Guiding;
        vec![
            Command::ShowBox { rect, label: pending.say.clone() },
            Command::Say(Text::Free(pending.say.clone())),
            self.log(LogEvent::StepShown, pending.say),
            Command::Observe { probe: Some(rect.centre()), after_ms: TICK_MS },
        ]
    }

    fn watch(&mut self, snapshot: Snapshot, hit: Option<Hit>, now_ms: u64) -> Vec<Command> {
        let Some(s) = self.session.as_mut() else { return Vec::new() };
        let Some(pending) = s.pending.clone() else { return Vec::new() };
        let Some(shown) = s.shown.as_mut() else { return Vec::new() };
        let mut out = Vec::new();
        if let Resolved::Target(t) = resolve(&pending.selector, &snapshot) {
            shown.target = t.clone();
        }
        let probe = Some(shown.target.rect.centre());
        let state = shown.watcher.observe(&snapshot, now_ms);
        let person_says_done = std::mem::take(&mut s.person_says_done);
        let typing = pending.expect.target_filled;
        let field = shown.target.clone();
        match state {
            WatchState::Done if typing => return self.field_filled(&field),
            WatchState::Done => return self.next_step(Confirmed::Screen),
            WatchState::NotTestable => return self.refuse("the expected change appeared before any action"),
            WatchState::AskFinished => return self.ask_finished(&field),
            WatchState::TimedOut => return self.ask_did_it_work(),
            // « C'est fait » on a typing step: the field confirms it, or the person does when
            // the field cannot be read (D46).
            WatchState::Waiting if person_says_done && typing && field.filled == Filled::True => {
                return self.field_filled(&field)
            }
            WatchState::Waiting if person_says_done && typing && field.filled == Filled::Unknown => {
                return self.next_step(Confirmed::Person)
            }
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
        if let Some(s) = self.session.as_mut() {
            // On a field that cannot be read, the person's « oui » is the only evidence (D46).
            let unreadable_field = s.pending.as_ref().is_some_and(|p| p.expect.target_filled)
                && s.shown.as_ref().is_some_and(|sh| sh.target.filled == Filled::Unknown);
            s.yes_confirms = unreadable_field.then_some(Confirmed::Person);
            s.finished_field = None;
        }
        vec![say(TextKey::DidItWork), Command::Listen]
    }

    /// The typing step's field reports filled and lost the focus (D46).
    fn field_filled(&mut self, field: &Element) -> Vec<Command> {
        let mut out = vec![Command::Say(Text::Filled(TextKey::FieldFilled, vec![("field", field.name.clone())]))];
        out.extend(self.next_step(Confirmed::Screen));
        out
    }

    /// The typing step's field may be finished: a « oui » confirms it, on screen when the field
    /// reports filled, by the person when it cannot be read (D46).
    fn ask_finished(&mut self, field: &Element) -> Vec<Command> {
        self.state = State::AskingDidItWork;
        if let Some(s) = self.session.as_mut() {
            let by = if field.filled == Filled::True { Confirmed::Screen } else { Confirmed::Person };
            s.yes_confirms = Some(by);
            s.finished_field = Some(field.name.clone());
        }
        vec![Command::Say(Text::Filled(TextKey::FinishedTyping, vec![("field", field.name.clone())])), Command::Listen]
    }

    /// A « oui » to the pending question.
    fn yes(&mut self) -> Vec<Command> {
        let how = self.session.as_mut().and_then(|s| s.yes_confirms.take()).unwrap_or(Confirmed::No);
        self.next_step(how)
    }

    pub(crate) fn next_step(&mut self, how: Confirmed) -> Vec<Command> {
        let confirmed = how != Confirmed::No;
        let mut out = self.hide_box();
        let Some(s) = self.session.as_mut() else { return out };
        let off_pc = s.off_pc_waiting;
        let said = match (&s.pending, &s.learned) {
            (Some(p), _) => p.say.clone(),
            (None, Some(l)) => l.steps.get(s.step).map(|st| st.say.clone()).unwrap_or_default(),
            (None, None) => String::new(),
        };
        // Every step reached is kept, confirmed or answered "yes, it worked", so a saved route has no gap.
        let plan_step = s
            .plan
            .as_ref()
            .and_then(|p| p.steps.get(s.step).cloned())
            .or_else(|| s.learned.as_ref().and_then(|l| l.steps.get(s.step)).and_then(|st| st.plan_step.clone()));
        let step = match (&s.pending, off_pc) {
            (_, true) => {
                Some(LearnedStep { kind: StepKind::OffPc, say: said.clone(), target: None, expect: None, plan_step })
            }
            (Some(p), false) => Some(LearnedStep {
                kind: StepKind::OnPc,
                say: p.say.clone(),
                target: Some(p.selector.clone()),
                expect: Some(p.expect.clone()),
                plan_step,
            }),
            (None, false) => None,
        };
        s.confirmed_steps.extend(step);
        s.unconfirmed_in_row = if confirmed { 0 } else { s.unconfirmed_in_row + 1 };
        let failed = s.unconfirmed_in_row >= MAX_UNCONFIRMED_IN_ROW;
        let event = if confirmed { LogEvent::StepDone } else { LogEvent::StepUnconfirmed };
        let text = if how == Confirmed::Person { "confirmed by the person".to_string() } else { said };
        out.push(self.log(event, text));
        if failed {
            out.extend(self.route_failed());
            return out;
        }
        if let Some(s) = self.session.as_mut() {
            s.step += 1;
        }
        self.state = State::Guiding;
        out.extend(self.enter_step());
        out
    }

    pub(crate) fn pressed_guiding(&mut self, button: Button) -> Vec<Command> {
        let Some(s) = self.session.as_mut() else { return Vec::new() };
        let said = s.pending.as_ref().map(|p| p.say.clone());
        match button {
            Button::Done if s.off_pc_waiting => self.next_step(Confirmed::Screen),
            Button::Done => {
                s.person_says_done = s.shown.is_some();
                Vec::new()
            }
            Button::Repeat => match (s.last_hint, s.shown.is_none(), said) {
                (Some(h), true, _) => vec![say(hint_text(h))],
                (_, _, Some(said)) => vec![Command::Say(Text::Free(said))],
                _ => Vec::new(),
            },
            Button::Stuck if !s.replaying() && !s.off_pc_waiting => self.refuse("the person is stuck on this step"),
            Button::Stuck => vec![say(TextKey::StuckNoted)],
            Button::Yes | Button::No | Button::Thanks | Button::Retry | Button::Abandon | Button::AskHelper => {
                Vec::new()
            }
        }
    }

    pub(crate) fn did_it_work_heard(&mut self, text: Option<String>) -> Vec<Command> {
        let Some(text) = text else { return self.silence() };
        match crate::answer::classify(&text) {
            crate::answer::Answer::Yes => self.yes(),
            crate::answer::Answer::No => self.answered(Button::No, 0),
            _ => vec![say(TextKey::DidItWork), Command::Listen],
        }
    }

    pub(crate) fn answered(&mut self, button: Button, now_ms: u64) -> Vec<Command> {
        match button {
            Button::Yes => self.yes(),
            Button::No => {
                let Some(s) = self.session.as_mut() else { return Vec::new() };
                let said = s.pending.as_ref().map(|p| p.say.clone()).unwrap_or_default();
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
            Button::Repeat => self.question(),
            Button::Done | Button::Stuck | Button::Thanks | Button::Retry | Button::Abandon | Button::AskHelper => {
                Vec::new()
            }
        }
    }
}
