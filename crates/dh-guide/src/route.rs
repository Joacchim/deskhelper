//! Choosing a route, planning it, and switching routes (F10, F11, D4, D19).

use dh_text::TextKey;
use dh_types::{LearnedRoute, LogEvent, Route, RoutePlan, RouteProposal, VerdictKind};

use crate::answer::{classify, Answer};
use crate::machine::{say, Command, Guide, State, Stopped, Text, Waiting};

impl Guide {
    pub(crate) fn helper_sentence(&self) -> Command {
        match self.profile.first_helper() {
            Some(h) => Command::Say(Text::Filled(TextKey::AskHelperFirst, vec![("helper", h.label.clone())])),
            None => say(TextKey::AskHelperNone),
        }
    }

    pub(crate) fn learned_found(&mut self, routes: Vec<LearnedRoute>) -> Vec<Command> {
        let Some(s) = self.session.as_mut() else { return Vec::new() };
        s.learned_routes = routes;
        self.next_route()
    }

    /// Replays a learned route inside a session; its plan steps, when all are known, allow a
    /// proposed step where a learned target no longer matches.
    fn start_known(&mut self, route: LearnedRoute, at: usize) -> Vec<Command> {
        let Some(s) = self.session.as_mut() else { return Vec::new() };
        let plan_steps: Option<Vec<_>> = route.steps.iter().map(|st| st.plan_step.clone()).collect();
        s.plan = plan_steps.map(|steps| RoutePlan { route_id: route.route_id.clone(), steps });
        s.route = Some(Route { id: route.route_id.clone(), summary: String::new(), stays_on_pc: true, needs: vec![] });
        s.step = at.min(route.steps.len().saturating_sub(1));
        s.learned = Some(route);
        s.confirmed_steps.clear();
        s.unconfirmed_in_row = 0;
        s.new_step();
        self.state = State::Guiding;
        let mut out = vec![self.log(LogEvent::RouteChosen, "learned"), say(TextKey::KnownRoute)];
        out.extend(self.enter_step());
        out
    }

    pub(crate) fn routes_proposed(&mut self, proposal: RouteProposal) -> Vec<Command> {
        let Some(s) = self.session.as_mut() else { return Vec::new() };
        s.routes = proposal.ranked();
        self.next_route()
    }

    /// Offers the best route not yet tried; a route the Safety Gate warns about comes last.
    pub(crate) fn next_route(&mut self) -> Vec<Command> {
        let Some(s) = self.session.as_mut() else { return Vec::new() };
        let untried: Vec<LearnedRoute> =
            s.learned_routes.iter().filter(|l| !s.failed_learned.contains(&l.route_id)).cloned().collect();
        let resume = s.resume_at.take();
        let resumed =
            resume.as_ref().and_then(|(id, at)| untried.iter().find(|l| &l.route_id == id).map(|l| (l.clone(), *at)));
        if let Some((route, at)) = resumed {
            return self.start_known(route, at);
        }
        if let Some(route) = untried.into_iter().next() {
            return self.start_known(route, 0);
        }
        if !s.routes_asked {
            s.routes_asked = true;
            let (goal, goal_kind) = (s.goal_text(), s.goal_kind());
            return vec![say(TextKey::Thinking), Command::AskRoutes { goal, goal_kind }];
        }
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
        let Some((route, verdict)) = chosen else { return self.no_route_left() };
        let goal = s.goal_text();
        let mut out = Vec::new();
        if let Some(s) = self.session.as_mut() {
            s.route = Some(route.clone());
            s.plan = None;
            s.step = 0;
            s.confirmed_steps.clear();
            s.unconfirmed_in_row = 0;
            s.new_step();
        }
        self.state = State::Planning;
        out.push(self.log(LogEvent::RouteChosen, format!("{}{}", crate::summary::PROPOSED, route.summary)));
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
                if s.learned.is_some() {
                    s.failed_learned.push(id)
                } else {
                    s.failed_routes.push(id)
                }
            }
            s.learned = None;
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
            let goal_kind = self.session.as_ref().map(|s| s.goal_kind()).unwrap_or_default();
            out.push(Command::RecordFailure { goal_kind, route_id: id.clone() });
        }
        let learned_only = self.session.as_ref().is_some_and(|s| s.goal.is_none());
        if learned_only {
            out.push(self.log(LogEvent::SessionEnd, "route_failed"));
            self.end();
            return out;
        }
        if let Some(s) = self.session.as_mut() {
            s.stopped = Some(Stopped {
                route: s.route.clone(),
                plan: s.plan.clone(),
                learned: s.learned.clone(),
                step: s.step,
                confirmed_steps: s.confirmed_steps.clone(),
            });
            if let Some(id) = route_id {
                if s.learned.is_some() {
                    s.failed_learned.push(id)
                } else {
                    s.failed_routes.push(id)
                }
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
            // A step list started directly (M2) has no goal and is not saved.
            if let (Some(route), Some(_)) = (&s.route, &s.goal) {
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
        out.push(self.offer_thanks());
        self.state = State::Done;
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
