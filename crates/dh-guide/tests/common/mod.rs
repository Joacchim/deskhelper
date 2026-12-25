#![allow(clippy::unwrap_used, clippy::expect_used, dead_code)]

//! The session harness shared by the session tests: a fake screen, a scripted model and
//! microphone, and stores in a temporary folder.

use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use dh_guide::{Event, Guide, Input, InputSource, Ports, Runner};
use dh_ports::fakes::{
    FakeCapture, FakeScreen, Frame, ManualClock, RecordingBox, RecordingCaptions, RecordingDrafts, RecordingSpeech,
    ScriptedModel,
};
use dh_ports::{Clock, Draft, Drafted};
use dh_store::{RouteStore, SessionLog};
use dh_text::{fr, TextKey};
use dh_types::Button;
use dh_types::{
    Assigned, ControlType, Element, Filled, Image, LogEntry, LogEvent, ModelRoles, Point, Profile, Rect, Snapshot,
};

pub const TITLE: &str = "Pay your bill - Test Water Co - Microsoft Edge";
pub const BUTTON: [i32; 4] = [100, 300, 220, 340];
pub const EMAIL: [i32; 4] = [100, 150, 500, 180];

pub fn el(id: u32, name: &str, t: ControlType, rect: [i32; 4]) -> Element {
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
        focused: false,
        parent: None,
    }
}

pub fn page(body: Vec<Element>, elevated: bool) -> Snapshot {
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

pub fn login() -> Snapshot {
    page(vec![el(1, "Email address", ControlType::Edit, EMAIL), el(3, "Continue", ControlType::Button, BUTTON)], false)
}

pub fn summary() -> Snapshot {
    page(vec![el(5, "Payment summary", ControlType::Text, [100, 100, 400, 140])], false)
}

pub fn roles(vision_ok: bool) -> ModelRoles {
    ModelRoles {
        text: Assigned { model: "text-m".into(), tested_ok: true },
        vision: Some(Assigned { model: "vision-m".into(), tested_ok: vision_ok }),
        transcribe: None,
        speak: None,
    }
}

pub const GOAL: &str = r#"{"done":true,"goal":"Vous voulez payer votre facture d'eau sur le site de la compagnie.","goal_kind":"pay_bill"}"#;
pub const ROUTES: &str = r#"{"goal_kind":"pay_bill","routes":[
    {"id":"web","summary":"On va payer sur le site de la compagnie des eaux.","stays_on_pc":true}]}"#;
pub const TWO_ROUTES: &str = r#"{"goal_kind":"pay_bill","routes":[
    {"id":"phone","summary":"Payer par téléphone.","stays_on_pc":false},
    {"id":"web","summary":"On va payer sur le site de la compagnie des eaux.","stays_on_pc":true}]}"#;
pub const PLAN: &str = r#"{"route_id":"web","steps":[{"intent":"continuer vers le paiement","kind":"on_pc","where":"Edge","needs_admin":false}]}"#;
pub const PHONE_PLAN: &str = r#"{"route_id":"phone","steps":[{"intent":"continuer vers le paiement","kind":"on_pc","where":"Edge","needs_admin":false}]}"#;

pub fn step(say: &str) -> String {
    format!(
        r#"{{"kind":"on_pc","say":"{say}","target_ref":3,"target_type":"Button","expect":{{"appears":[{{"control_type":"Text","name":"Payment summary","window_pattern":"^Pay your bill"}}]}}}}"#
    )
}

/// When the panel closes if nothing else ended the session: a waiting session never ends by itself (D44).
pub const CLOSED_AT_MS: u64 = 3_600_000;

/// Panel inputs at given times, then the panel closing.
pub struct Timed(pub Vec<(u64, Input)>);
impl InputSource for Timed {
    fn poll(&mut self, now_ms: u64) -> Option<Input> {
        assert!(now_ms < 2 * CLOSED_AT_MS, "the session outlived its closed panel");
        let i = self.0.iter().position(|(at, _)| *at <= now_ms)?;
        Some(self.0.remove(i).1)
    }
}

/// The microphone a session gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mic {
    Scripted,
    Absent,
    /// Fails from the first listen.
    Fails,
}

/// Queued answers, where `""` is a silence; then silence. A silence lasts the whole listen.
pub struct Answers(pub std::collections::VecDeque<String>, pub Arc<ManualClock>);
impl dh_ports::SpeechIn for Answers {
    fn listen(&mut self, timeout: std::time::Duration) -> dh_ports::PortResult<Option<String>> {
        let answer = self.0.pop_front().filter(|a| !a.is_empty());
        if answer.is_none() {
            dh_ports::Clock::sleep(self.1.as_ref(), timeout);
        }
        Ok(answer)
    }
}

pub struct BrokenMic;
impl dh_ports::SpeechIn for BrokenMic {
    fn listen(&mut self, _: std::time::Duration) -> dh_ports::PortResult<Option<String>> {
        Err(dh_ports::PortError::new("SpeechIn", false, "no microphone"))
    }
}

pub struct Outcome {
    pub log: Vec<LogEntry>,
    /// Every session's entries, the sending session's included.
    pub all_log: Vec<LogEntry>,
    pub captions: Vec<String>,
    pub boxes: Vec<Option<(Rect, String)>>,
    pub requests: Vec<dh_ports::ChatRequest>,
    pub offers: Vec<Vec<(Button, String)>>,
    pub documents: Vec<String>,
    pub closed: usize,
    /// Each draft opened, with its attachment's bytes.
    pub drafts: Vec<(Draft, Vec<u8>)>,
    /// When the run returned, on the session clock.
    pub ended_ms: u64,
}

impl Outcome {
    pub fn events(&self) -> Vec<LogEvent> {
        self.log.iter().map(|e| e.event).collect()
    }
    pub fn said(&self, key: TextKey) -> bool {
        self.captions.iter().any(|c| c == fr(key))
    }
    pub fn box_shown(&self) -> bool {
        self.boxes.iter().any(Option::is_some)
    }
    /// The buttons of each offer, labels dropped.
    pub fn offered(&self) -> Vec<Vec<Button>> {
        self.offers.iter().map(|o| o.iter().map(|(b, _)| *b).collect()).collect()
    }
}

pub struct Setup {
    pub frames: Vec<Frame>,
    pub answers: Vec<&'static str>,
    pub model: ScriptedModel,
    pub profile: Profile,
    pub vision_ok: bool,
    pub inputs: Vec<(u64, Input)>,
    pub mic: Mic,
    /// What the mail program answers; `None` is no `MailDraft` port at all.
    pub mail: Option<Drafted>,
}

pub fn setup(frames: Vec<(u64, Snapshot)>, answers: Vec<&'static str>) -> Setup {
    Setup {
        frames: frames.into_iter().map(|(at_ms, snapshot)| Frame { at_ms, snapshot, cover: None }).collect(),
        answers,
        model: ScriptedModel::default(),
        profile: Profile::default(),
        vision_ok: false,
        inputs: Vec::new(),
        mic: Mic::Scripted,
        mail: Some(Drafted::Opened),
    }
}

/// A grey capture of the whole window, so blacked-out areas show.
pub fn capture() -> Image {
    Image { width: 1400, height: 900, origin: Point { x: 0, y: 0 }, rgba: vec![200; 1400 * 900 * 4] }
}

pub fn play(s: Setup) -> Outcome {
    let dir = tempfile::tempdir().unwrap();
    play_in(dir.path(), "s1", 0, s)
}

/// Plays one session with its log in `dir/log` and its routes in `dir`; `at_s` offsets the
/// clock so later sessions log after earlier ones.
pub fn play_in(dir: &Path, session: &str, at_s: u64, s: Setup) -> Outcome {
    let start = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_800_000_000 + at_s);
    let clock = Arc::new(ManualClock::at(start));
    let screen = FakeScreen { frames: s.frames, clock: clock.clone(), start };
    let shot = FakeCapture(capture());
    let mut boxes = RecordingBox::default();
    let mut captions = RecordingCaptions::default();
    let mut speech = RecordingSpeech::default();
    let mut mic = Answers(s.answers.into_iter().map(String::from).collect(), clock.clone());
    let mut broken = BrokenMic;
    let mut inputs = Timed(s.inputs);
    inputs.0.push((CLOSED_AT_MS, Input::Closed));
    let mut log = SessionLog::new(dir.join("log"));
    let documents = dir.join("documents");
    let mut drafts = s.mail.map(RecordingDrafts::answering);
    let store = RouteStore::new(dir);
    let roles = roles(s.vision_ok);
    {
        let ports = Ports {
            screen: &screen,
            capture: Some(&shot),
            boxes: &mut boxes,
            captions: &mut captions,
            speech_out: Some(&mut speech),
            speech_in: match s.mic {
                Mic::Scripted => Some(&mut mic),
                Mic::Absent => None,
                Mic::Fails => Some(&mut broken),
            },
            inputs: &mut inputs,
            log: &mut log,
            clock: clock.as_ref(),
            model: Some((&s.model, &roles)),
            installs: None,
            provider_id: "test",
            routes: Some(&store),
            mail: drafts.as_mut().map(|d| d as &mut dyn dh_ports::MailDraft),
            documents: Some(&documents),
        };
        let mut runner = Runner::new(Guide::new(s.profile, true), ports, session.into());
        runner.run(Event::HelpPressed).unwrap();
        assert!(runner.guide.is_idle());
    }
    let ended_ms = clock.now().duration_since(start).unwrap().as_millis() as u64;
    assert_eq!(captions.shown, speech.spoken, "every caption is spoken too");
    let all_log = read_log(dir);
    let log = all_log.iter().filter(|e| e.session == session).cloned().collect();
    Outcome {
        log,
        all_log,
        captions: captions.shown,
        boxes: boxes.calls,
        requests: s.model.requests(),
        offers: captions.offers,
        documents: captions.documents,
        closed: captions.closed,
        drafts: drafts.map(|d| d.drafts).unwrap_or_default(),
        ended_ms,
    }
}

pub fn read_log(dir: &Path) -> Vec<LogEntry> {
    let mut lines = Vec::new();
    let Ok(days) = std::fs::read_dir(dir.join("log")) else { return lines };
    for entry in days {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        lines.extend(text.lines().map(|l| serde_json::from_str::<LogEntry>(l).unwrap()));
    }
    lines
}

pub fn happy_model(m: &ScriptedModel) {
    m.reply("goal_question", GOAL);
    m.reply("routes", ROUTES);
    m.reply("plan", PLAN);
}
