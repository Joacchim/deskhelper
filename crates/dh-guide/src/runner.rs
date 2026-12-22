use std::collections::VecDeque;
use std::time::{Duration, SystemTime};

use dh_ports::{BoxDrawer, Captions, Clock, PortError, ScreenReader};
use dh_store::SessionLog;
use dh_types::LogEntry;
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

use crate::{Button, Command, Event, Guide, Text};

/// Where the person's button presses come from.
pub trait ButtonSource {
    /// A press waiting to be handled, if any.
    fn poll(&mut self, now_ms: u64) -> Option<Button>;
}

#[derive(Debug, thiserror::Error)]
pub enum RunnerError {
    #[error(transparent)]
    Port(#[from] PortError),
    #[error(transparent)]
    Store(#[from] dh_store::Error),
}

/// Executes the Guide's commands through the ports and feeds results back as events. The only
/// writer of the session log.
pub struct Runner<'a> {
    pub guide: Guide,
    pub screen: &'a dyn ScreenReader,
    pub boxes: &'a mut dyn BoxDrawer,
    pub captions: &'a mut dyn Captions,
    pub log: &'a mut SessionLog,
    pub clock: &'a dyn Clock,
    pub buttons: &'a mut dyn ButtonSource,
    pub session_id: String,
    start: SystemTime,
}

impl<'a> Runner<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        screen: &'a dyn ScreenReader,
        boxes: &'a mut dyn BoxDrawer,
        captions: &'a mut dyn Captions,
        log: &'a mut SessionLog,
        clock: &'a dyn Clock,
        buttons: &'a mut dyn ButtonSource,
        session_id: String,
    ) -> Self {
        let start = clock.now();
        Self { guide: Guide::default(), screen, boxes, captions, log, clock, buttons, session_id, start }
    }

    fn now_ms(&self) -> u64 {
        self.clock.now().duration_since(self.start).map_or(0, |d| d.as_millis() as u64)
    }

    /// Feeds `event` and runs until the Guide is idle again.
    pub fn run(&mut self, event: Event) -> Result<(), RunnerError> {
        let mut queue: VecDeque<Command> = self.guide.handle(event).into();
        loop {
            if let Some(command) = queue.pop_front() {
                for event in self.execute(command)? {
                    queue.extend(self.guide.handle(event));
                }
                continue;
            }
            if self.guide.is_idle() {
                break;
            }
            // Waiting on the person only: an off-PC step or the "did it work?" question.
            self.clock.sleep(Duration::from_millis(100));
            let now_ms = self.now_ms();
            if let Some(button) = self.buttons.poll(now_ms) {
                queue.extend(self.guide.handle(Event::Pressed { button, now_ms }));
            }
        }
        Ok(())
    }

    fn execute(&mut self, command: Command) -> Result<Vec<Event>, RunnerError> {
        match command {
            Command::Say(text) => {
                let line = match &text {
                    Text::Key(k) => dh_text::fr(*k).to_string(),
                    Text::Free(s) => s.clone(),
                };
                self.captions.show(&line)?;
                Ok(Vec::new())
            }
            Command::ShowBox { rect, label } => {
                self.boxes.show(rect, &label)?;
                Ok(Vec::new())
            }
            Command::HideBox => {
                self.boxes.hide()?;
                Ok(Vec::new())
            }
            Command::Log { event, text, route_id } => {
                let now = OffsetDateTime::from(self.clock.now());
                let at = now.format(&Rfc3339).unwrap_or_default();
                let entry = LogEntry { at, session: self.session_id.clone(), event, text, route_id };
                self.log.append(now.date(), &entry)?;
                Ok(Vec::new())
            }
            Command::Observe { probe, after_ms } => {
                self.clock.sleep(Duration::from_millis(after_ms));
                let now_ms = self.now_ms();
                let mut events = Vec::new();
                if let Some(button) = self.buttons.poll(now_ms) {
                    events.push(Event::Pressed { button, now_ms });
                }
                let observed = self.screen.snapshot().and_then(|snapshot| {
                    let hit = match probe {
                        Some(p) => self.screen.element_at(p)?,
                        None => None,
                    };
                    Ok((snapshot, hit))
                });
                events.push(match observed {
                    Ok((snapshot, hit)) => Event::Observed { snapshot, hit, now_ms },
                    Err(e) => {
                        tracing::warn!(error = %e, "observation failed");
                        Event::ObserveFailed
                    }
                });
                Ok(events)
            }
        }
    }
}
