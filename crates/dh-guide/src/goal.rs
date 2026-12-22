//! Finding and confirming the goal (F07, F08, F09).

use dh_model::{GoalTurn, Turn};
use dh_text::TextKey;
use dh_types::LogEvent;

use crate::answer::{classify, Answer};
use crate::machine::{say, Command, Guide, Session, State, Text, MAX_SILENCES};

impl Guide {
    pub(crate) fn start_goal(&mut self) -> Vec<Command> {
        self.session = Some(Session::default());
        self.state = State::AskingGoal;
        vec![say(TextKey::WhatToDo), Command::Listen]
    }

    /// Silence: ask again once, then leave the question.
    pub(crate) fn silence(&mut self) -> Vec<Command> {
        let Some(s) = self.session.as_mut() else { return Vec::new() };
        s.silences += 1;
        if s.silences >= MAX_SILENCES {
            return self.give_up_on_silence();
        }
        let mut out = vec![say(TextKey::DidNotHear)];
        if self.state == State::AskingDidItWork {
            out.push(say(TextKey::DidItWork));
        }
        out.push(Command::Listen);
        out
    }

    fn give_up_on_silence(&mut self) -> Vec<Command> {
        if self.state == crate::State::Warning {
            // Silence is never consent to a warned step.
            return self.route_stopped();
        }
        let mut out = vec![Command::HideBox, say(TextKey::ComeBackLater), self.log(LogEvent::SessionEnd, "silence")];
        if self.session.as_ref().is_some_and(|s| s.shown.is_none()) {
            out.remove(0);
        }
        self.end();
        out
    }

    pub(crate) fn goal_heard(&mut self, text: Option<String>) -> Vec<Command> {
        let Some(text) = text else { return self.silence() };
        let Some(s) = self.session.as_mut() else { return Vec::new() };
        s.silences = 0;
        s.conversation.push(Turn { from_person: true, text });
        vec![say(TextKey::Thinking), Command::AskGoal(s.conversation.clone())]
    }

    pub(crate) fn goal_turned(&mut self, turn: GoalTurn) -> Vec<Command> {
        let Some(s) = self.session.as_mut() else { return Vec::new() };
        match turn {
            GoalTurn::Ask(question) => {
                s.conversation.push(Turn { from_person: false, text: question.clone() });
                vec![Command::Say(Text::Free(question)), Command::Listen]
            }
            GoalTurn::Goal { goal, goal_kind } => {
                s.goal = Some((goal.clone(), goal_kind));
                self.state = State::ConfirmingGoal;
                vec![Command::Say(Text::Free(goal)), say(TextKey::IsThatRight), Command::Listen]
            }
        }
    }

    pub(crate) fn goal_confirmed(&mut self, text: Option<String>) -> Vec<Command> {
        let Some(text) = text else { return self.silence() };
        let Some(s) = self.session.as_mut() else { return Vec::new() };
        s.silences = 0;
        match classify(&text) {
            Answer::Yes => {
                let (goal, goal_kind) = s.goal.clone().unwrap_or_default();
                self.state = State::ChoosingRoute;
                vec![
                    self.log(LogEvent::Goal, goal.clone()),
                    say(TextKey::Thinking),
                    Command::AskRoutes { goal, goal_kind },
                ]
            }
            Answer::No => {
                s.goal = None;
                s.conversation.push(Turn { from_person: true, text });
                self.state = State::AskingGoal;
                vec![say(TextKey::WhatExactly), Command::Listen]
            }
            Answer::Unsure | Answer::Other => {
                // More words about the goal: the model hears them.
                s.goal = None;
                s.conversation.push(Turn { from_person: true, text });
                self.state = State::AskingGoal;
                vec![say(TextKey::Thinking), Command::AskGoal(s.conversation.clone())]
            }
        }
    }
}
