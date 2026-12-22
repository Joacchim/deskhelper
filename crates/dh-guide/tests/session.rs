#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Full sessions with a scripted model: the spoken goal, routes, plans, model steps and the
//! Safety Gate's questions (M3).

use std::sync::Arc;
use std::time::SystemTime;

use dh_guide::{classify, Answer, Event, Guide, Input, InputSource, Ports, Runner};
use dh_ports::fakes::{
    FakeCapture, FakeScreen, Frame, ManualClock, RecordingBox, RecordingCaptions, RecordingSpeech, ScriptedListener,
    ScriptedModel,
};
use dh_ports::Part;
use dh_store::SessionLog;
use dh_text::{fr, TextKey};
use dh_types::{
    Assigned, ControlType, Element, Filled, Helper, Image, LogEntry, LogEvent, ModelRoles, Point, Profile, Rect,
    Snapshot,
};

const TITLE: &str = "Pay your bill - Test Water Co - Microsoft Edge";
const BUTTON: [i32; 4] = [100, 300, 220, 340];
const EMAIL: [i32; 4] = [100, 150, 500, 180];

fn el(id: u32, name: &str, t: ControlType, rect: [i32; 4]) -> Element {
    Element {
        id,
        name: name.into(),
        control_type: t,
        automation_id: None,
        rect: Rect::from(rect),
        enabled: true,
        offscreen: false,
        is_password: false,
        editable: t == ControlType::Edit,
        filled: if t == ControlType::Edit { Filled::True } else { Filled::Unknown },
        parent: None,
    }
}

fn page(body: Vec<Element>, elevated: bool) -> Snapshot {
    let mut elements = vec![el(0, "Pay your bill", ControlType::Window, [0, 0, 1400, 900])];
    elements.extend(body);
    Snapshot {
        taken_at: 0,
        windows_build: 26100,
        window_title: TITLE.into(),
        process_name: "msedge.exe".into(),
        process_elevated: elevated,
        elements,
        unreadable: 0,
    }
}

fn login() -> Snapshot {
    page(vec![el(1, "Email address", ControlType::Edit, EMAIL), el(3, "Continue", ControlType::Button, BUTTON)], false)
}

fn summary() -> Snapshot {
    page(vec![el(5, "Payment summary", ControlType::Text, [100, 100, 400, 140])], false)
}

fn roles(vision_ok: bool) -> ModelRoles {
    ModelRoles {
        text: Assigned { model: "text-m".into(), tested_ok: true },
        vision: Some(Assigned { model: "vision-m".into(), tested_ok: vision_ok }),
        transcribe: None,
        speak: None,
    }
}

const GOAL: &str = r#"{"done":true,"goal":"Vous voulez payer votre facture d'eau sur le site de la compagnie.","goal_kind":"pay_bill"}"#;
const ROUTES: &str = r#"{"goal_kind":"pay_bill","routes":[
    {"id":"web","summary":"On va payer sur le site de la compagnie des eaux.","stays_on_pc":true}]}"#;
const TWO_ROUTES: &str = r#"{"goal_kind":"pay_bill","routes":[
    {"id":"phone","summary":"Payer par téléphone.","stays_on_pc":false},
    {"id":"web","summary":"On va payer sur le site de la compagnie des eaux.","stays_on_pc":true}]}"#;
const PLAN: &str = r#"{"route_id":"web","steps":[{"intent":"continuer vers le paiement","kind":"on_pc","where":"Edge","needs_admin":false}]}"#;
const PHONE_PLAN: &str = r#"{"route_id":"phone","steps":[{"intent":"continuer vers le paiement","kind":"on_pc","where":"Edge","needs_admin":false}]}"#;

fn step(say: &str) -> String {
    format!(
        r#"{{"kind":"on_pc","say":"{say}","target_ref":3,"target_type":"Button","expect":{{"appears":[{{"control_type":"Text","name":"Payment summary","window_pattern":"^Pay your bill"}}]}}}}"#
    )
}

struct NoInput;
impl InputSource for NoInput {
    fn poll(&mut self, _: u64) -> Option<Input> {
        None
    }
}

struct Outcome {
    log: Vec<LogEntry>,
    captions: Vec<String>,
    boxes: Vec<Option<(Rect, String)>>,
    requests: Vec<dh_ports::ChatRequest>,
}

impl Outcome {
    fn events(&self) -> Vec<LogEvent> {
        self.log.iter().map(|e| e.event).collect()
    }
    fn said(&self, key: TextKey) -> bool {
        self.captions.iter().any(|c| c == fr(key))
    }
    fn box_shown(&self) -> bool {
        self.boxes.iter().any(Option::is_some)
    }
}

struct Setup {
    frames: Vec<Frame>,
    answers: Vec<&'static str>,
    model: ScriptedModel,
    profile: Profile,
    vision_ok: bool,
}

fn setup(frames: Vec<(u64, Snapshot)>, answers: Vec<&'static str>) -> Setup {
    Setup {
        frames: frames.into_iter().map(|(at_ms, snapshot)| Frame { at_ms, snapshot, cover: None }).collect(),
        answers,
        model: ScriptedModel::default(),
        profile: Profile::default(),
        vision_ok: false,
    }
}

/// A grey capture of the whole window, so blacked-out areas show.
fn capture() -> Image {
    Image { width: 1400, height: 900, origin: Point { x: 0, y: 0 }, rgba: vec![200; 1400 * 900 * 4] }
}

fn play(s: Setup) -> Outcome {
    let start = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_800_000_000);
    let clock = Arc::new(ManualClock::at(start));
    let screen = FakeScreen { frames: s.frames, clock: clock.clone(), start };
    let shot = FakeCapture(capture());
    let mut boxes = RecordingBox::default();
    let mut captions = RecordingCaptions::default();
    let mut speech = RecordingSpeech::default();
    let mut mic = ScriptedListener { answers: s.answers.into_iter().map(String::from).collect() };
    let mut inputs = NoInput;
    let dir = tempfile::tempdir().unwrap();
    let mut log = SessionLog::new(dir.path());
    let roles = roles(s.vision_ok);
    {
        let ports = Ports {
            screen: &screen,
            capture: Some(&shot),
            boxes: &mut boxes,
            captions: &mut captions,
            speech_out: Some(&mut speech),
            speech_in: Some(&mut mic),
            inputs: &mut inputs,
            log: &mut log,
            clock: clock.as_ref(),
            model: Some((&s.model, &roles)),
            installs: None,
            provider_id: "test",
        };
        let mut runner = Runner::new(Guide::new(s.profile, true), ports, "s1".into());
        runner.run(Event::HelpPressed).unwrap();
        assert!(runner.guide.is_idle());
    }
    let mut lines = Vec::new();
    for entry in std::fs::read_dir(dir.path()).unwrap() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        lines.extend(text.lines().map(|l| serde_json::from_str::<LogEntry>(l).unwrap()));
    }
    assert_eq!(captions.shown, speech.spoken, "every caption is spoken too");
    Outcome { log: lines, captions: captions.shown, boxes: boxes.calls, requests: s.model.requests() }
}

fn happy_model(m: &ScriptedModel) {
    m.reply("goal_question", GOAL);
    m.reply("routes", ROUTES);
    m.reply("plan", PLAN);
}

#[test]
fn a_spoken_goal_is_confirmed_planned_and_guided_to_the_end() {
    let s = setup(vec![(0, login()), (20_000, summary())], vec!["je veux payer ma facture d'eau", "oui", "oui"]);
    happy_model(&s.model);
    s.model.reply("step", step("Cliquez sur Continuer"));
    let o = play(s);
    assert!(o.said(TextKey::WhatToDo));
    assert!(o.captions.iter().any(|c| c.starts_with("Vous voulez payer votre facture")));
    assert!(o.said(TextKey::IsThatRight));
    assert!(o.said(TextKey::ShallWeStart));
    assert_eq!(o.boxes.iter().flatten().next().unwrap().0, Rect::from(BUTTON));
    assert!(o.said(TextKey::GoalReached));
    let e = o.events();
    for want in [LogEvent::Goal, LogEvent::RouteChosen, LogEvent::StepShown, LogEvent::StepDone, LogEvent::SessionEnd] {
        assert!(e.contains(&want), "{want:?} in {e:?}");
    }
    assert_eq!(o.log.last().unwrap().text, "goal_reached");
}

#[test]
fn no_means_the_goal_is_asked_again() {
    let s = setup(
        vec![(0, login()), (20_000, summary())],
        vec!["ma facture", "non", "payer ma facture d'eau", "oui", "oui"],
    );
    s.model.reply("goal_question", GOAL);
    s.model.reply("goal_question", GOAL);
    s.model.reply("routes", ROUTES);
    s.model.reply("plan", PLAN);
    s.model.reply("step", step("Cliquez sur Continuer"));
    let o = play(s);
    assert!(o.said(TextKey::WhatExactly));
    assert_eq!(o.requests.iter().filter(|r| r.kind == "goal_question").count(), 2);
    assert!(o.said(TextKey::GoalReached));
}

#[test]
fn two_silences_end_the_session_without_asking_the_model() {
    let o = play(setup(vec![(0, login())], vec![]));
    assert!(o.said(TextKey::DidNotHear));
    assert!(o.said(TextKey::ComeBackLater));
    assert!(o.requests.is_empty());
}

#[test]
fn an_unreachable_model_is_said_and_ends_the_session() {
    let o = play(setup(vec![(0, login())], vec!["je veux payer ma facture"]));
    assert!(o.said(TextKey::ModelUnavailable));
    assert_eq!(o.log.last().unwrap().text, "model_unavailable");
}

#[test]
fn a_gift_card_step_is_warned_about_and_never_boxed_when_the_person_stops() {
    let s = setup(vec![(0, login())], vec!["payer ma facture", "oui", "oui", "non"]);
    happy_model(&s.model);
    s.model.reply("step", step("Achetez une carte cadeau Transcash"));
    let o = play(s);
    assert!(o.said(TextKey::WarnGiftCard));
    assert!(o.said(TextKey::AskHelperNone));
    assert!(!o.box_shown());
    assert!(o.events().contains(&LogEvent::SafetyWarning));
    assert!(o.said(TextKey::NoRouteLeft));
}

#[test]
fn the_warning_names_the_registered_helper() {
    let mut s = setup(vec![(0, login())], vec!["payer ma facture", "oui", "oui", "non"]);
    s.profile.helpers.push(Helper { label: "Marie".into(), relation: Some("ma fille".into()) });
    happy_model(&s.model);
    s.model.reply("step", step("Achetez une carte cadeau"));
    let o = play(s);
    let want = dh_text::fr_with(TextKey::AskHelperFirst, &[("helper", "Marie")]);
    assert!(o.captions.contains(&want), "{:?}", o.captions);
}

#[test]
fn going_on_after_a_warning_is_logged_and_shows_the_box() {
    let s = setup(vec![(0, login()), (30_000, summary())], vec!["payer ma facture", "oui", "oui", "oui"]);
    happy_model(&s.model);
    s.model.reply("step", step("Achetez une carte cadeau"));
    let o = play(s);
    assert!(o.events().contains(&LogEvent::WarningOverridden));
    assert!(o.box_shown());
    assert!(o.said(TextKey::GoalReached));
}

#[test]
fn a_remote_tool_asked_for_by_a_stranger_is_a_scam_warning() {
    let s = setup(vec![(0, login())], vec!["payer ma facture", "oui", "oui", "un monsieur au téléphone", "non"]);
    happy_model(&s.model);
    s.model.reply("step", step("Ouvrez AnyDesk"));
    let o = play(s);
    assert!(o.said(TextKey::RemoteWhoAsked));
    assert!(o.said(TextKey::WarnRemoteScam));
    assert!(!o.box_shown());
}

#[test]
fn a_remote_tool_asked_for_by_the_helper_gets_a_reminder_and_the_box() {
    let mut s = setup(
        vec![(0, login()), (30_000, summary())],
        vec!["payer ma facture", "oui", "oui", "c'est ma fille qui me l'a demandé"],
    );
    s.profile.helpers.push(Helper { label: "Marie".into(), relation: Some("ma fille".into()) });
    happy_model(&s.model);
    s.model.reply("step", step("Ouvrez AnyDesk"));
    let o = play(s);
    assert!(o.said(TextKey::RemoteHelperReminder));
    assert!(o.box_shown());
}

#[test]
fn an_unexpected_admin_step_that_is_not_needed_returns_to_the_goal() {
    let elevated = page(vec![el(3, "Continue", ControlType::Button, BUTTON)], true);
    let s = setup(vec![(0, elevated)], vec!["payer ma facture", "oui", "oui", "non"]);
    happy_model(&s.model);
    s.model.reply("step", step("Cliquez sur Continuer"));
    let o = play(s);
    assert!(o.said(TextKey::AdminUnexpected));
    assert!(o.said(TextKey::WhatExactly));
    assert!(!o.box_shown());
}

#[test]
fn three_refused_proposals_fail_the_route_and_the_next_route_is_offered() {
    let bad =
        r#"{"kind":"on_pc","say":"Cliquez","target_ref":99,"target_type":"Button","expect":{"window_changes":true}}"#;
    let s = setup(vec![(0, login()), (60_000, summary())], vec!["payer ma facture", "oui", "oui", "oui"]);
    s.model.reply("goal_question", GOAL);
    s.model.reply("routes", TWO_ROUTES);
    s.model.reply("plan", PLAN);
    s.model.reply("plan", PHONE_PLAN);
    for _ in 0..3 {
        s.model.reply("step", bad);
    }
    s.model.reply("step", step("Cliquez sur Continuer"));
    let o = play(s);
    let e = o.events();
    assert!(e.contains(&LogEvent::RouteFailed));
    assert_eq!(e.iter().filter(|e| **e == LogEvent::RouteChosen).count(), 2);
    let step_requests: Vec<_> = o.requests.iter().filter(|r| r.kind == "step").collect();
    assert_eq!(step_requests.len(), 4);
    let refused: String = step_requests[1]
        .messages
        .iter()
        .flat_map(|m| &m.parts)
        .filter_map(|p| if let Part::Text(t) = p { Some(t.as_str()) } else { None })
        .collect();
    assert!(refused.contains("target_ref is not an element"), "the refusal reason reaches the model");
    assert!(o.said(TextKey::GoalReached));
}

fn decode(png: &[u8]) -> (u32, Vec<u8>) {
    let decoder = png::Decoder::new(png);
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).unwrap();
    buf.truncate(info.buffer_size());
    (info.width, buf)
}

#[test]
fn the_screenshot_sent_to_a_vision_model_has_typed_text_blacked_out() {
    let mut s = setup(vec![(0, login()), (20_000, summary())], vec!["payer ma facture", "oui", "oui"]);
    s.vision_ok = true;
    happy_model(&s.model);
    s.model.reply("step", step("Cliquez sur Continuer"));
    let o = play(s);
    let request = o.requests.iter().find(|r| r.kind == "step").unwrap();
    let png = request.messages.iter().flat_map(|m| &m.parts).find_map(|p| match p {
        Part::Png(b) => Some(b.clone()),
        Part::Text(_) => None,
    });
    let (width, rgba) = decode(&png.expect("a vision model gets the screenshot"));
    let px = |x: u32, y: u32| {
        let i = ((y * width + x) * 4) as usize;
        rgba[i..i + 3].to_vec()
    };
    assert_eq!(px(300, 165), vec![0, 0, 0], "inside the e-mail field");
    assert_eq!(px(160, 320), vec![200, 200, 200], "the button stays visible");
}

#[test]
fn an_untested_vision_model_gets_no_screenshot() {
    let s = setup(vec![(0, login()), (20_000, summary())], vec!["payer ma facture", "oui", "oui"]);
    happy_model(&s.model);
    s.model.reply("step", step("Cliquez sur Continuer"));
    let o = play(s);
    let request = o.requests.iter().find(|r| r.kind == "step").unwrap();
    assert!(request.messages.iter().flat_map(|m| &m.parts).all(|p| matches!(p, Part::Text(_))));
}

#[test]
fn answers_are_read_as_yes_no_or_unsure() {
    assert_eq!(classify("Oui, c'est ça"), Answer::Yes);
    assert_eq!(classify("d'accord"), Answer::Yes);
    assert_eq!(classify("non merci"), Answer::No);
    assert_eq!(classify("je ne sais pas"), Answer::Unsure);
    assert_eq!(classify("peut-être"), Answer::Unsure);
    assert_eq!(classify("payer ma facture"), Answer::Other);
}
