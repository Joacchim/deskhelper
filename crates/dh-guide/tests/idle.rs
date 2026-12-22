#![allow(clippy::unwrap_used, clippy::expect_used)]

use dh_guide::{Command, Event, Guide};
use dh_text::TextKey;

#[test]
fn help_answers_that_guidance_is_not_available_yet_and_stays_idle() {
    let mut guide = Guide::default();
    assert_eq!(guide.handle(Event::HelpPressed), vec![Command::Say(TextKey::HelpNotYet)]);
    assert!(guide.is_idle());
}
