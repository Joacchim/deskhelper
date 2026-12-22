//! Resuming an interrupted task from the log (F29).

use dh_text::TextKey;
use dh_types::Unfinished;

use crate::answer::{classify, Answer};
use crate::machine::{Command, Guide, Session, State, Text};

impl Guide {
    pub(crate) fn offer_resume(&mut self) -> Vec<Command> {
        self.session = Some(Session::default());
        self.state = State::OfferingResume;
        vec![Command::FindUnfinished]
    }

    pub(crate) fn resume_question(&self) -> Vec<Command> {
        let goal = self.session.as_ref().and_then(|s| s.resume.as_ref()).map(|u| u.goal.clone()).unwrap_or_default();
        vec![Command::Say(Text::Filled(TextKey::ResumeOffer, vec![("goal", goal)])), Command::Listen]
    }

    pub(crate) fn unfinished_found(&mut self, unfinished: Option<Unfinished>) -> Vec<Command> {
        match (unfinished, self.session.as_mut()) {
            (Some(u), Some(s)) => {
                s.resume = Some(u);
                self.resume_question()
            }
            _ => self.start_goal(),
        }
    }

    pub(crate) fn resume_answer(&mut self, text: Option<String>) -> Vec<Command> {
        let Some(text) = text else { return self.silence() };
        let Some(s) = self.session.as_mut() else { return Vec::new() };
        s.silences = 0;
        let Some(u) = s.resume.clone() else { return self.start_goal() };
        match classify(&text) {
            Answer::Yes => {
                s.goal = Some((u.goal.clone(), u.goal_kind.clone()));
                s.resume_at = u.route_id.clone().map(|id| (id, u.steps_done));
                self.state = State::ChoosingRoute;
                vec![self.goal_log(&u.goal, &u.goal_kind), Command::FindRoutes { goal_kind: u.goal_kind }]
            }
            Answer::No => {
                let mut out = vec![Command::CloseSession { session: u.session }];
                out.extend(self.start_goal());
                out
            }
            Answer::Unsure | Answer::Other => self.resume_question(),
        }
    }
}
