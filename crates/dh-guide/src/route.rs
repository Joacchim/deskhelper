//! Choosing a route, planning it, and switching routes (F10, F11, D4, D19).

use dh_text::TextKey;
use dh_types::{LearnedRoute, LogEvent, RoutePlan, RouteProposal, VerdictKind};

use crate::answer::{classify, Answer};
use crate::machine::{say, Command, Guide, State, Text, Waiting};

impl Guide {
    pub(crate) fn helper_sentence(&self) -> Command {
        match self.profile.first_helper() {
            Some(h) => Command::Say(Text::Filled(TextKey::AskHelperFirst, vec![("helper", h.label.clone())])),
            None => say(TextKey::AskHelperNone),
        }
    }

    pub(crate) fn routes_proposed(&mut self, proposal: RouteProposal) -> Vec<Command> {
        let Some(s) = self.session.as_mut() else { return Vec::new() };
        s.routes = proposal.ranked();
        self.next_route()
    }

    /// Offers the best route not yet tried; a route the Safety Gate warns about comes last.
    pub(crate) fn next_route(&mut self) -> Vec<Command> {
        let Some(s) = self.session.as_ref() else { return Vec::new() };
        let goal_kind = s.goal_kind();
        let left: Vec<_> = s.routes.iter().filter(|r| !s.failed_routes.contains(&r.id)).cloned().collect();
        let rated: Vec<_> = left
            .into_iter()
            .map(|r| {
                let v = self.rules.as_ref().map(|rules| rules.rate_route(&goal_kind, &r));
                (r, v)
            })
            .collect();
        let chosen = rated
            .iter()
            .find(|(_, v)| v.as_ref().is_some_and(|v| v.kind != VerdictKind::Warn))
            .or_else(|| rated.first())
            .cloned();
        let Some((route, verdict)) = chosen else {
            let out =
                vec![Command::HideBox, say(TextKey::NoRouteLeft), self.log(LogEvent::SessionEnd, "no_route_left")];
            self.end();
            return out;
        };
        let goal = s.goal_text();
        let mut out = Vec::new();
        if let Some(s) = self.session.as_mut() {
            s.route = Some(route.clone());
            s.plan = None;
            s.step = 0;
            s.confirmed_steps.clear();
            s.new_step();
        }
        self.state = State::Planning;
        out.push(self.log(LogEvent::RouteChosen, route.id.clone()));
        out.push(Command::Say(Text::Free(route.summary.clone())));
        if let Some(v) = verdict.filter(|v| v.kind == VerdictKind::Warn) {
            if let Some(key) = v.say {
                out.push(say(key));
                out.push(self.log(LogEvent::SafetyWarning, v.rule.unwrap_or_default()));
            }
        }
        out.push(say(TextKey::Thinking));
        out.push(Command::AskPlan { goal, route });
        out
    }

    pub(crate) fn planned(&mut self, plan: RoutePlan) -> Vec<Command> {
        let Some(s) = self.session.as_mut() else { return Vec::new() };
        let replan = s.plan.is_some();
        let count = plan.steps.len();
        let has_admin = plan.steps.iter().any(|p| p.needs_admin);
        let warning =
            self.rules.as_ref().map(|r| r.rate_plan(&s.goal_kind(), &plan)).filter(|v| v.kind == VerdictKind::Warn);
        s.plan = Some(plan);
        s.step = 0;
        s.new_step();
        if replan {
            self.state = State::Guiding;
            return self.enter_step();
        }
        s.waiting = Some(Waiting::StartPlan);
        let mut out = vec![Command::Say(Text::Filled(TextKey::PlanSteps, vec![("count", count.to_string())]))];
        if has_admin {
            out.push(say(TextKey::PlanHasAdmin));
        }
        if let Some(v) = warning {
            if let Some(key) = v.say {
                out.push(say(key));
                out.push(self.helper_sentence());
            }
        }
        out.push(say(TextKey::ShallWeStart));
        out.push(Command::Listen);
        out
    }

    pub(crate) fn plan_answer(&mut self, text: Option<String>) -> Vec<Command> {
        if self.session.as_ref().and_then(|s| s.waiting) != Some(Waiting::StartPlan) {
            return Vec::new();
        }
        let Some(text) = text else { return self.silence() };
        match classify(&text) {
            Answer::Yes => {
                if let Some(s) = self.session.as_mut() {
                    s.waiting = None;
                    s.silences = 0;
                }
                self.state = State::Guiding;
                self.enter_step()
            }
            Answer::No => self.route_stopped(),
            Answer::Unsure | Answer::Other => vec![say(TextKey::ShallWeStart), Command::Listen],
        }
    }

    /// The person chose not to go on with this route: offer the next one, recording no failure.
    pub(crate) fn route_stopped(&mut self) -> Vec<Command> {
        let mut out = self.hide_box();
        let learned_only = self.session.as_ref().is_some_and(|s| s.goal.is_none());
        if learned_only {
            out.push(self.log(LogEvent::SessionEnd, "stopped"));
            out.push(say(TextKey::ComeBackLater));
            self.end();
            return out;
        }
        if let Some(s) = self.session.as_mut() {
            if let Some(id) = s.route_id() {
                s.failed_routes.push(id);
            }
            s.waiting = None;
        }
        self.state = State::ChoosingRoute;
        out.extend(self.next_route());
        out
    }

    /// The route failed (D19): record it and offer the next one.
    pub(crate) fn route_failed(&mut self) -> Vec<Command> {
        let mut out = self.hide_box();
        let step = self.session.as_ref().map_or(0, |s| s.step);
        out.push(say(TextKey::RouteFailed));
        out.push(self.log(LogEvent::RouteFailed, format!("step {step}")));
        let route_id = self.session.as_ref().and_then(|s| s.route_id());
        if let Some(id) = &route_id {
            out.push(Command::RecordFailure(id.clone()));
        }
        let learned_only = self.session.as_ref().is_some_and(|s| s.goal.is_none());
        if learned_only {
            out.push(self.log(LogEvent::SessionEnd, "route_failed"));
            self.end();
            return out;
        }
        if let Some(s) = self.session.as_mut() {
            if let Some(id) = route_id {
                s.failed_routes.push(id);
            }
            s.learned = None;
        }
        self.state = State::ChoosingRoute;
        out.extend(self.next_route());
        out
    }

    pub(crate) fn finish(&mut self) -> Vec<Command> {
        let mut out = self.hide_box();
        out.push(say(TextKey::GoalReached));
        if let Some(s) = self.session.as_ref() {
            if let (Some(route), Some(_)) = (&s.route, &s.plan) {
                let learned = LearnedRoute {
                    route_id: route.id.clone(),
                    goal_kind: s.goal_kind(),
                    app_key: s.last_snapshot.as_ref().map(|snap| snap.process_name.clone()).unwrap_or_default(),
                    steps: s.confirmed_steps.clone(),
                    successes: 1,
                    failures: 0,
                    last_failure_at: None,
                };
                if !learned.steps.is_empty() {
                    out.push(Command::SaveRoute(learned));
                }
            }
        }
        out.push(self.log(LogEvent::SessionEnd, "goal_reached"));
        self.end();
        out
    }

    pub(crate) fn hide_box(&self) -> Vec<Command> {
        let on = self.session.as_ref().is_some_and(|s| s.shown.as_ref().is_some_and(|sh| sh.box_on));
        if on {
            vec![Command::HideBox]
        } else {
            Vec::new()
        }
    }
}
