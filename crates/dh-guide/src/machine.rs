use dh_text::TextKey;

/// Where the session stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Idle,
}

/// Something that happened, from the person or from the runner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    HelpPressed,
}

/// Something the runner must do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Say(TextKey),
}

#[derive(Debug)]
pub struct Guide {
    state: State,
}

impl Default for Guide {
    fn default() -> Self {
        Self { state: State::Idle }
    }
}

impl Guide {
    pub fn state(&self) -> State {
        self.state
    }

    /// No session is running, so deskhelper may close for an update (D42).
    pub fn is_idle(&self) -> bool {
        self.state == State::Idle
    }

    pub fn handle(&mut self, event: Event) -> Vec<Command> {
        match (self.state, event) {
            (State::Idle, Event::HelpPressed) => vec![Command::Say(TextKey::HelpNotYet)],
        }
    }
}
