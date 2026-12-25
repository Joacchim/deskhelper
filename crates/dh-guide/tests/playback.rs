#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use std::time::SystemTime;

use dh_guide::{Button, Event, Guide, Input, InputSource, Ports, Runner};
use dh_ports::fakes::{FakeScreen, Frame, ManualClock, RecordingBox, RecordingCaptions};
use dh_store::SessionLog;
use dh_text::{fr, TextKey};
use dh_types::{ControlType, Element, Filled, LearnedRoute, LogEntry, LogEvent, Rect, Snapshot};

const SCENARIO: &str = include_str!("../../../scenarios/pay-bill.json");

fn el(id: u32, name: &str, t: ControlType, rect: [i32; 4]) -> Element {
    Element {
        id,
        name: name.into(),
        control_type: t,
        automation_id: None,
        rect: Rect::from(rect),
        enabled: true,
        offscreen: false,
        is_password: t == ControlType::Edit && name == "Password",
        editable: false,
        filled: if t == ControlType::Edit { Filled::True } else { Filled::Unknown },
        focused: false,
        parent: None,
    }
}

fn page(title: &str, body: Vec<Element>) -> Snapshot {
    let mut elements = vec![el(0, "Pay your bill", ControlType::Window, [0, 0, 1400, 900])];
    elements.extend(body);
    Snapshot {
        taken_at: 0,
        windows_build: 26100,
        window_title: title.into(),
        process_name: "msedge.exe".into(),
        process_elevated: false,
        elements,
        unreadable: 0,
    }
}

const TITLE: &str = "Pay your bill - Test Water Co - Microsoft Edge";
const BUTTON: [i32; 4] = [100, 300, 220, 340];

fn login() -> Snapshot {
    page(
        TITLE,
        vec![
            el(1, "Email address", ControlType::Edit, [100, 150, 500, 180]),
            el(2, "Password", ControlType::Edit, [100, 220, 500, 250]),
            el(3, "Continue", ControlType::Button, BUTTON),
            el(4, "Forgot your password?", ControlType::Hyperlink, [100, 360, 300, 380]),
        ],
    )
}

fn summary() -> Snapshot {
    page(TITLE, vec![el(5, "Payment summary", ControlType::Text, [100, 100, 400, 140])])
}

fn frame(at_ms: u64, snapshot: Snapshot) -> Frame {
    Frame { at_ms, snapshot, cover: None }
}

#[derive(Default)]
struct Scripted(Vec<(u64, Button)>);

impl InputSource for Scripted {
    fn poll(&mut self, now_ms: u64) -> Option<Input> {
        // A waiting session never ends by itself (D44): the panel closes after an hour.
        if self.0.is_empty() && now_ms >= 3_600_000 {
            assert!(now_ms < 7_200_000, "the session outlived its closed panel");
            return Some(Input::Closed);
        }
        let i = self.0.iter().position(|(at, _)| *at <= now_ms)?;
        Some(Input::Button(self.0.remove(i).1))
    }
}

struct Outcome {
    boxes: RecordingBox,
    captions: Vec<String>,
    log: Vec<LogEntry>,
}

fn play(route: LearnedRoute, frames: Vec<Frame>, buttons: Vec<(u64, Button)>) -> Outcome {
    let start = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_800_000_000);
    let clock = Arc::new(ManualClock::at(start));
    let screen = FakeScreen { frames, clock: clock.clone(), start };
    let mut boxes = RecordingBox::default();
    let mut captions = RecordingCaptions::default();
    let dir = tempfile::tempdir().unwrap();
    let mut log = SessionLog::new(dir.path());
    let mut buttons = Scripted(buttons);
    {
        let ports = Ports {
            screen: &screen,
            capture: None,
            boxes: &mut boxes,
            captions: &mut captions,
            speech_out: None,
            speech_in: None,
            inputs: &mut buttons,
            log: &mut log,
            clock: clock.as_ref(),
            model: None,
            installs: None,
            provider_id: "test",
            routes: None,
            mail: None,
            documents: None,
        };
        let mut runner = Runner::new(Guide::default(), ports, "s1".into());
        runner.run(Event::RouteStarted { route }).unwrap();
        assert!(runner.guide.is_idle());
    }
    let mut lines = Vec::new();
    for entry in std::fs::read_dir(dir.path()).unwrap() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        lines.extend(text.lines().map(|l| serde_json::from_str::<LogEntry>(l).unwrap()));
    }
    Outcome { boxes, captions: captions.shown, log: lines }
}

fn scenario() -> LearnedRoute {
    let route: LearnedRoute = serde_json::from_str(SCENARIO).unwrap();
    route.validate().unwrap();
    route
}

fn events(o: &Outcome) -> Vec<LogEvent> {
    o.log.iter().map(|e| e.event).collect()
}

#[test]
fn pay_bill_scenario_points_at_continue_and_confirms_the_summary() {
    let o = play(scenario(), vec![frame(0, login()), frame(8_000, summary())], vec![]);
    assert_eq!(
        events(&o),
        [LogEvent::Goal, LogEvent::RouteChosen, LogEvent::StepShown, LogEvent::StepDone, LogEvent::SessionEnd]
    );
    assert_eq!(o.boxes.calls.first().unwrap().as_ref().unwrap().0, Rect::from(BUTTON));
    assert!(o.boxes.visible().is_none(), "the box is hidden at the end");
    assert_eq!(o.captions.last().unwrap(), fr(TextKey::GoalReached));
}

#[test]
fn the_box_hides_while_another_window_covers_the_target_and_returns_with_it() {
    let mut covered = frame(3_000, login());
    covered.cover = Some((Rect::from([0, 0, 600, 600]), "Bloc-notes".into()));
    let o = play(scenario(), vec![frame(0, login()), covered, frame(5_000, login()), frame(8_000, summary())], vec![]);
    let shown: Vec<bool> = o.boxes.calls.iter().map(Option::is_some).collect();
    assert_eq!(shown, [true, false, true, false]);
    assert!(o.captions.iter().any(|c| c == fr(TextKey::RevealBringForward)));
    assert_eq!(events(&o).last(), Some(&LogEvent::SessionEnd));
}

#[test]
fn a_change_that_appears_by_itself_is_refused_three_times_then_the_route_fails() {
    // The page flips to the summary 200 ms after each box appears, before anyone can act.
    let mut frames = vec![frame(0, login())];
    for i in 0..10u64 {
        frames.push(frame(i * 1_400 + 300, summary()));
        frames.push(frame(i * 1_400 + 1_200, login()));
    }
    let o = play(scenario(), frames, vec![]);
    let e = events(&o);
    assert_eq!(e.iter().filter(|e| **e == LogEvent::StepShown).count(), 3);
    assert!(e.contains(&LogEvent::RouteFailed));
    assert_eq!(o.captions.last().unwrap(), fr(TextKey::RouteFailed));
}

#[test]
fn no_change_asks_whether_it_worked_and_yes_logs_the_step_as_unconfirmed() {
    let o = play(scenario(), vec![frame(0, login())], vec![(61_000, Button::Yes)]);
    assert!(o.captions.iter().any(|c| c == fr(TextKey::DidItWork)));
    let e = events(&o);
    assert!(e.contains(&LogEvent::StepUnconfirmed));
    assert_eq!(e.last(), Some(&LogEvent::SessionEnd));
    assert!(!e.contains(&LogEvent::RouteFailed));
}

#[test]
fn pressing_done_early_asks_at_once_and_no_watches_again() {
    let o = play(
        scenario(),
        vec![frame(0, login()), frame(20_000, summary())],
        vec![(5_000, Button::Done), (6_000, Button::No)],
    );
    let asked = o.captions.iter().filter(|c| *c == fr(TextKey::DidItWork)).count();
    assert_eq!(asked, 1);
    assert_eq!(events(&o).iter().filter(|e| **e == LogEvent::StepDone).count(), 1);
}

#[test]
fn two_unconfirmed_steps_in_a_row_fail_the_route() {
    let mut route = scenario();
    route.steps.push(route.steps[0].clone());
    let o = play(route, vec![frame(0, login())], vec![(61_000, Button::Yes), (122_500, Button::Yes)]);
    let e = events(&o);
    assert_eq!(e.iter().filter(|e| **e == LogEvent::StepUnconfirmed).count(), 2);
    assert!(e.contains(&LogEvent::RouteFailed));
}

#[test]
fn a_window_in_front_gets_one_reveal_hint_until_the_page_comes_forward() {
    let other = page("Paramètres", vec![]);
    let o = play(scenario(), vec![frame(0, other), frame(4_000, login()), frame(10_000, summary())], vec![]);
    let hints = o.captions.iter().filter(|c| *c == fr(TextKey::RevealBringForward)).count();
    assert_eq!(hints, 1);
    assert_eq!(events(&o).iter().filter(|e| **e == LogEvent::StepDone).count(), 1);
}

#[test]
fn the_log_holds_sentences_and_never_a_field_value() {
    let o = play(scenario(), vec![frame(0, login()), frame(8_000, summary())], vec![]);
    for entry in &o.log {
        assert_eq!(entry.session, "s1");
        assert!(entry.at.starts_with("2027-01-15T"), "{}", entry.at);
    }
    let json = serde_json::to_string(&o.log).unwrap();
    assert!(!json.contains("@"), "no e-mail address can be in the log");
}

#[test]
fn help_still_answers_not_yet_when_idle() {
    let mut g = dh_guide::Guide::default();
    assert_eq!(g.handle(Event::HelpPressed), vec![dh_guide::Command::Say(dh_guide::Text::Key(TextKey::HelpNotYet))]);
}
