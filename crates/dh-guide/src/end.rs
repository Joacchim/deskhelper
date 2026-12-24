//! The end of a session (D45): the goal reached waits for the person's thanks; a session that
//! cannot go on offers to retry, give up or ask a helper.

use std::path::PathBuf;

use dh_ports::{Draft, Drafted};
use dh_text::TextKey;
use dh_types::LogEvent;

use crate::machine::{say, Blocked, Button, Command, Guide, Session, State, Text};

impl Guide {
    /// The profile's helper, or « une personne de confiance ».
    fn helper_name(&self) -> String {
        match self.profile.first_helper() {
            Some(h) => h.label.clone(),
            None => dh_text::fr(TextKey::TrustedPerson).to_string(),
        }
    }

    fn with_helper(&self, key: TextKey) -> Text {
        Text::Filled(key, vec![("helper", self.helper_name())])
    }

    pub(crate) fn offer_thanks(&self) -> Command {
        Command::Offer(vec![(Button::Thanks, Text::Key(TextKey::ThanksDone))])
    }

    pub(crate) fn thanked(&mut self) -> Vec<Command> {
        self.end();
        vec![Command::Offer(Vec::new()), Command::ClosePanel]
    }

    /// No route is left: name where the last failed route stopped, and offer the three buttons.
    pub(crate) fn no_route_left(&mut self) -> Vec<Command> {
        let mut out = vec![Command::HideBox];
        let Some(s) = self.session.as_mut() else { return out };
        let step = s
            .stopped
            .as_ref()
            .and_then(|st| st.plan.as_ref().and_then(|p| p.steps.get(st.step)).map(|p| p.intent.clone()));
        out.push(match step {
            Some(step) => Command::Say(Text::Filled(TextKey::NoRouteLeft, vec![("step", step)])),
            None => say(TextKey::NoRouteFound),
        });
        s.blocked = Some(Blocked::NoRoute);
        out.extend(self.block());
        out
    }

    pub(crate) fn model_unreachable(&mut self) -> Vec<Command> {
        let mut out = self.hide_box();
        let Some(s) = self.session.as_mut() else { return out };
        out.push(say(TextKey::ModelUnavailable));
        s.blocked = s.last_ask.clone().map(|(state, ask)| Blocked::Model { state, ask });
        if s.blocked.is_none() {
            s.blocked = Some(Blocked::NoRoute);
        }
        out.extend(self.block());
        out
    }

    fn block(&mut self) -> Vec<Command> {
        self.state = State::Blocked;
        vec![Command::Offer(vec![
            (Button::Retry, Text::Key(TextKey::RetryButton)),
            (Button::Abandon, Text::Key(TextKey::AbandonButton)),
            (Button::AskHelper, self.with_helper(TextKey::AskHelperButton)),
        ])]
    }

    pub(crate) fn blocked_pressed(&mut self, button: Button) -> Vec<Command> {
        let mut out = vec![Command::Offer(Vec::new())];
        match button {
            Button::Retry => out.extend(self.retry()),
            Button::Abandon => {
                out.push(say(TextKey::Abandoned));
                out.push(self.log(LogEvent::SessionEnd, "abandoned"));
                out.push(Command::ClosePanel);
                self.end();
            }
            Button::AskHelper => {
                self.state = State::HelperSummary;
                out.push(Command::WriteSummary { helper: self.helper_name() });
            }
            _ => return Vec::new(),
        }
        out
    }

    fn retry(&mut self) -> Vec<Command> {
        let Some(s) = self.session.as_mut() else { return Vec::new() };
        match s.blocked.take() {
            Some(Blocked::Model { state, ask }) => {
                self.state = state;
                vec![say(TextKey::Thinking), ask]
            }
            _ => match s.stopped.take() {
                // Back to the step where the last route stopped, keeping its confirmed steps;
                // the counts of D19 start again (`enter_step` resets the step's refusals).
                Some(st) => {
                    s.route = st.route;
                    s.plan = st.plan;
                    s.learned = st.learned;
                    s.step = st.step;
                    s.confirmed_steps = st.confirmed_steps;
                    s.unconfirmed_in_row = 0;
                    self.state = State::Guiding;
                    self.enter_step()
                }
                None => {
                    s.failed_routes.clear();
                    s.failed_learned.clear();
                    s.routes_asked = false;
                    self.state = State::ChoosingRoute;
                    self.next_route()
                }
            },
        }
    }

    pub(crate) fn summary_written(&mut self, text: String, file: Option<PathBuf>) -> Vec<Command> {
        let mut out = vec![Command::ShowDocument(text)];
        let Some(file) = file else {
            out.push(Command::Say(self.with_helper(TextKey::AskHelperShow)));
            return out;
        };
        let goal = self.session.as_ref().map(Session::goal_text).unwrap_or_default();
        let to = self.profile.first_helper().and_then(|h| h.email.clone());
        let body = dh_text::fr_with(TextKey::MailBody, &[("goal", &goal)]);
        if let Some(s) = self.session.as_mut() {
            s.summary_file = Some(file.clone());
        }
        out.push(Command::OpenDraft(Draft {
            to,
            subject: dh_text::fr(TextKey::MailSubject).to_string(),
            body,
            attachment: file,
        }));
        out
    }

    /// The draft is open, or there is no mail program: then a new session guides the sending,
    /// and this one stays unfinished, offered for resume afterwards (F29).
    pub(crate) fn drafted(&mut self, drafted: Drafted) -> Vec<Command> {
        match drafted {
            Drafted::Opened => vec![Command::Say(self.with_helper(TextKey::AskHelperSummary))],
            Drafted::NoMailProgram => {
                let helper = self.helper_name();
                let file = self
                    .session
                    .as_ref()
                    .and_then(|s| s.summary_file.as_ref())
                    .map(|f| f.display().to_string())
                    .unwrap_or_default();
                let goal = dh_text::fr_with(TextKey::SendSummaryGoal, &[("file", &file), ("helper", &helper)]);
                let goal_kind = "send_file".to_string();
                self.session = Some(Session { goal: Some((goal.clone(), goal_kind.clone())), ..Session::default() });
                self.state = State::ChoosingRoute;
                vec![
                    Command::Say(self.with_helper(TextKey::AskHelperGuided)),
                    Command::NewSession,
                    self.goal_log(&goal, &goal_kind),
                    Command::FindRoutes { goal_kind },
                ]
            }
        }
    }
}
