//! The person's answers to warnings and questions before a step (D10, D25, D26, D27, D31).

use dh_text::TextKey;
use dh_types::{InstallFacts, LogEvent};

use crate::answer::{asker, classify, Answer};
use crate::machine::{say, Command, Guide, State, Waiting};

impl Guide {
    pub(crate) fn warning_answer(&mut self, text: Option<String>) -> Vec<Command> {
        let Some(text) = text else { return self.silence() };
        let Some(s) = self.session.as_mut() else { return Vec::new() };
        s.silences = 0;
        let Some(waiting) = s.waiting else { return Vec::new() };
        let answer = classify(&text);
        match (waiting, answer) {
            (Waiting::AdminNeeded, Answer::Yes) => {
                s.admin_confirmed = true;
                s.waiting = None;
                let log = self.log(LogEvent::AdminConfirmed, "needed for the goal");
                self.state = State::Guiding;
                vec![log, Command::Observe { probe: None, after_ms: 0 }]
            }
            (Waiting::AdminNeeded, Answer::No) => {
                // The goal may have been badly expressed (D25).
                s.waiting = None;
                s.goal = None;
                s.plan = None;
                s.route = None;
                s.routes.clear();
                let mut out = self.hide_box();
                self.state = State::AskingGoal;
                out.extend([say(TextKey::WhatExactly), Command::Listen]);
                out
            }
            (Waiting::AdminNeeded, _) => {
                s.waiting = Some(Waiting::AdminGoOn);
                vec![
                    self.helper_sentence(),
                    say(TextKey::GoOnAnyway),
                    self.log(LogEvent::SafetyWarning, "needs_admin"),
                    Command::Listen,
                ]
            }
            (Waiting::AdminGoOn | Waiting::DangerGoOn, Answer::Yes) => {
                if waiting == Waiting::AdminGoOn {
                    s.admin_confirmed = true;
                }
                s.overridden = true;
                s.waiting = None;
                let log = self.log(LogEvent::WarningOverridden, "person went on");
                self.state = State::Guiding;
                vec![log, Command::Observe { probe: None, after_ms: 0 }]
            }
            (Waiting::AdminGoOn | Waiting::DangerGoOn, _) => self.route_stopped(),
            (Waiting::RemoteWho, _) => {
                s.remote_asker = Some(asker(&text, &self.profile));
                s.waiting = None;
                self.state = State::Guiding;
                vec![Command::Observe { probe: None, after_ms: 0 }]
            }
            (Waiting::PersonalInfo, answer) => {
                let reads = s.plan.as_ref().and_then(|p| p.steps.get(s.step)).and_then(|p| p.reads.clone());
                if answer == Answer::No {
                    let wanted = reads.unwrap_or_default().to_lowercase();
                    s.unmask = s.last_snapshot.as_ref().and_then(|snap| {
                        snap.elements
                            .iter()
                            .find(|e| {
                                (e.editable || e.control_type == dh_types::ControlType::Edit)
                                    && !e.is_password
                                    && !wanted.is_empty()
                                    && e.name.to_lowercase().contains(&wanted)
                            })
                            .map(|e| e.rect)
                    });
                }
                s.reads_asked = true;
                s.waiting = None;
                self.state = State::Guiding;
                vec![self.ask_step(None)]
            }
            (Waiting::StartPlan, _) => Vec::new(),
        }
    }

    pub(crate) fn install_inspected(&mut self, facts: InstallFacts) -> Vec<Command> {
        let Some(s) = self.session.as_mut() else { return Vec::new() };
        s.install_facts = Some(facts);
        self.state = State::Guiding;
        vec![Command::Observe { probe: None, after_ms: 0 }]
    }
}
