#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::{Duration, SystemTime};

use dh_guide::{Button, Event, Guide, Input, Ports, Runner};
use dh_ports::fakes::{ManualClock, RecordingCaptions, ScriptedListener, ScriptedModel};
use dh_ports::{BoxDrawer, Clock, PortResult, ScreenReader};
use dh_store::{RouteStore, SessionLog};
use dh_types::{Assigned, LearnedRoute, ModelRoles, Point, Rect};

use crate::screen::{Clicked, PageScreen, Pages};
use crate::term::{parse, Line};

const PAGES: &str = include_str!("../../../scenarios/pay-bill.pages.json");
const ROUTE: &str = include_str!("../../../scenarios/pay-bill.json");

fn screen() -> PageScreen {
    PageScreen::new(Pages::parse(PAGES).unwrap())
}

#[test]
fn typed_lines_become_answers_buttons_or_commands() {
    assert_eq!(parse("  oui merci "), Line::Input(Input::Text("oui merci".into())));
    assert_eq!(parse("/done"), Line::Input(Input::Button(Button::Done)));
    assert_eq!(parse("/no"), Line::Input(Input::Button(Button::No)));
    assert_eq!(parse("/close"), Line::Input(Input::Closed));
    assert_eq!(parse("/click 4"), Line::Click(4));
    assert_eq!(parse("/click four"), Line::Unknown("/click four".into()));
    assert_eq!(parse("/page summary"), Line::Page("summary".into()));
    assert_eq!(parse("/type 2"), Line::Type(2));
    assert_eq!(parse("/done now"), Line::Unknown("/done now".into()));
    assert_eq!(parse("   "), Line::Empty);
}

#[test]
fn every_button_deskhelper_can_offer_is_pressed_by_its_printed_command() {
    use Button::*;
    for button in [Done, Repeat, Stuck, Yes, No, Thanks, Retry, Abandon, AskHelper] {
        assert_eq!(parse(crate::term::button_command(button)), Line::Input(Input::Button(button)));
    }
}

#[test]
fn a_pages_file_naming_a_missing_page_or_element_is_refused() {
    let broken_target = PAGES.replacen("\"confirmed\"", "\"nowhere\"", 1);
    assert!(Pages::parse(&broken_target).unwrap_err().contains("unknown page nowhere"));
    let broken_ref = PAGES.replacen("\"4\": \"summary\"", "\"44\": \"summary\"", 1);
    assert!(Pages::parse(&broken_ref).unwrap_err().contains("no element 44"));
    let broken_start = PAGES.replacen("\"start\": \"login\"", "\"start\": \"home\"", 1);
    assert!(Pages::parse(&broken_start).unwrap_err().contains("start page home"));
}

#[test]
fn clicking_moves_only_where_the_page_says() {
    let s = screen();
    assert_eq!(s.click(2), Clicked::NothingHappens);
    assert_eq!(s.click(99), Clicked::NoSuchElement);
    assert_eq!(s.click(4), Clicked::MovedTo("summary".into()));
    assert_eq!(s.page().name, "summary");
    assert_eq!(s.click(4), Clicked::NoSuchElement, "Continue is gone from the summary");
}

#[test]
fn typing_fills_a_field_and_gives_it_the_focus_and_a_password_stays_unreported() {
    use crate::screen::Typed;
    use dh_types::Filled;
    let s = screen();
    let field = |id: u32| s.page().snapshot.elements.into_iter().find(|e| e.id == id).unwrap();
    assert_eq!(field(3).filled, Filled::Unknown, "Windows never reports a password field (D29)");
    assert_eq!(s.type_into(2), Typed::Filled);
    assert_eq!((field(2).filled, field(2).focused), (Filled::True, true));
    assert_eq!(s.type_into(3), Typed::Hidden);
    assert_eq!((field(3).filled, field(3).focused, field(2).focused), (Filled::Unknown, true, false));
    assert_eq!(s.click(2), Clicked::NothingHappens);
    assert!(field(2).focused && !field(3).focused, "a click moves the focus");
    assert_eq!(s.type_into(4), Typed::NotAField);
    assert_eq!(s.type_into(99), Typed::NoSuchElement);
}

#[test]
fn the_element_at_a_point_is_the_innermost_one() {
    let s = screen();
    let hit = s.element_at(Point { x: 150, y: 320 }).unwrap().unwrap();
    assert_eq!(hit.element.name, "Continue", "not the window that also contains the point");
    assert_eq!(s.element_at(Point { x: 1300, y: 800 }).unwrap().unwrap().element.name, "Pay your bill");
}

/// A person who clicks whatever the box points at, 3 s after it appears, past the Guide's settle time.
struct FollowsTheBox {
    screen: PageScreen,
    clock: std::sync::Arc<ManualClock>,
    pending: std::rc::Rc<std::cell::Cell<Option<(u32, SystemTime)>>>,
    shown: Vec<String>,
}

impl BoxDrawer for FollowsTheBox {
    fn show(&mut self, rect: Rect, _label: &str) -> PortResult<()> {
        let element = self.screen.element_with_rect(rect).expect("the box sits on an element of the page");
        self.shown.push(element.name.clone());
        self.pending.set(Some((element.id, self.clock.now() + Duration::from_secs(3))));
        Ok(())
    }
    fn hide(&mut self) -> PortResult<()> {
        self.pending.set(None);
        Ok(())
    }
}

/// The pages, with the person's pending click applied once its time has come.
struct ClickedPages {
    screen: PageScreen,
    clock: std::sync::Arc<ManualClock>,
    pending: std::rc::Rc<std::cell::Cell<Option<(u32, SystemTime)>>>,
}

impl ClickedPages {
    fn settle(&self) {
        if let Some((id, due)) = self.pending.get() {
            if self.clock.now() >= due {
                self.pending.set(None);
                self.screen.click(id);
            }
        }
    }
}

impl ScreenReader for ClickedPages {
    fn snapshot(&self) -> PortResult<dh_types::Snapshot> {
        self.settle();
        self.screen.snapshot()
    }
    fn element_at(&self, point: Point) -> PortResult<Option<dh_ports::Hit>> {
        self.screen.element_at(point)
    }
}

const GOAL: &str = r#"{"done":true,"goal":"Vous voulez payer votre facture d'eau.","goal_kind":"pay_bill"}"#;
const ROUTES: &str =
    r#"{"goal_kind":"pay_bill","routes":[{"id":"web","summary":"Sur le site de la compagnie.","stays_on_pc":true}]}"#;
const PLAN: &str = r#"{"route_id":"web","steps":[
    {"intent":"continuer","kind":"on_pc","where":"Edge","needs_admin":false},
    {"intent":"payer","kind":"on_pc","where":"Edge","needs_admin":false}]}"#;

fn step(target: u32, appears: &str) -> String {
    format!(
        r#"{{"kind":"on_pc","say":"Cliquez ici.","target_ref":{target},"target_type":"Button","expect":{{"appears":[{{"control_type":"Text","name":"{appears}","window_pattern":"^Pay your bill"}}]}}}}"#
    )
}

/// Nothing typed; an hour in, the person presses the thanks button, since a reached goal waits
/// for it (D45).
#[derive(Default)]
struct ThanksLater(bool);

impl dh_guide::InputSource for ThanksLater {
    fn poll(&mut self, now_ms: u64) -> Option<dh_guide::Input> {
        if now_ms < 3_600_000 {
            return None;
        }
        assert!(!self.0, "the session outlived the thanks");
        self.0 = true;
        Some(dh_guide::Input::Button(dh_guide::Button::Thanks))
    }
}

struct Played {
    boxes: Vec<String>,
    captions: Vec<String>,
    asked: Vec<&'static str>,
}

fn play(dir: &std::path::Path, model: ScriptedModel, answers: &[&str], route: Option<LearnedRoute>) -> Played {
    let _ = tracing_subscriber::fmt().with_env_filter("info").with_test_writer().try_init();
    let clock = std::sync::Arc::new(ManualClock::at(SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000)));
    let pending = std::rc::Rc::default();
    let pages = screen();
    let screen = ClickedPages { screen: pages.clone(), clock: clock.clone(), pending: std::rc::Rc::clone(&pending) };
    let mut boxes = FollowsTheBox { screen: pages, clock: clock.clone(), pending, shown: Vec::new() };
    let mut captions = RecordingCaptions::default();
    let mut mic = ScriptedListener { answers: answers.iter().map(|a| a.to_string()).collect() };
    let mut inputs = ThanksLater::default();
    let mut log = SessionLog::new(dir.join("log"));
    let store = RouteStore::new(dir);
    let roles = ModelRoles {
        text: Assigned { model: "m".into(), tested_ok: true },
        vision: None,
        transcribe: None,
        speak: None,
    };
    {
        let ports = Ports {
            screen: &screen,
            capture: None,
            boxes: &mut boxes,
            captions: &mut captions,
            speech_out: None,
            speech_in: Some(&mut mic),
            inputs: &mut inputs,
            log: &mut log,
            clock: clock.as_ref(),
            model: Some((&model, &roles)),
            provider_id: "test",
            installs: None,
            routes: Some(&store),
            mail: None,
            documents: None,
        };
        let mut runner = Runner::new(Guide::new(Default::default(), true), ports, "s".into());
        let event = match route {
            Some(route) => Event::RouteStarted { route },
            None => Event::HelpPressed,
        };
        runner.run(event).unwrap();
    }
    Played { boxes: boxes.shown, captions: captions.shown, asked: model.requests().iter().map(|r| r.kind).collect() }
}

#[test]
fn the_written_step_list_plays_to_its_end_on_the_pages() {
    let dir = tempfile::tempdir().unwrap();
    let route: LearnedRoute = serde_json::from_str(ROUTE).unwrap();
    let p = play(dir.path(), ScriptedModel::default(), &[], Some(route));
    assert_eq!(p.boxes, ["Continue"]);
    assert!(p.captions.iter().any(|c| c == dh_text::fr(dh_text::TextKey::GoalReached)), "{:?}", p.captions);
    assert!(p.asked.is_empty());
}

#[test]
fn a_model_session_walks_the_pages_and_the_next_one_replays_it() {
    let dir = tempfile::tempdir().unwrap();
    let model = ScriptedModel::default();
    model.reply("goal_question", GOAL);
    model.reply("routes", ROUTES);
    model.reply("plan", PLAN);
    model.reply("step", step(4, "Payment summary"));
    model.reply("step", step(6, "Payment confirmed"));
    let first = play(dir.path(), model, &["je veux payer ma facture", "oui", "oui"], None);
    assert_eq!(first.boxes, ["Continue", "Pay now"]);
    assert!(first.captions.iter().any(|c| c == dh_text::fr(dh_text::TextKey::GoalReached)), "{:?}", first.captions);

    let model = ScriptedModel::default();
    model.reply("goal_question", GOAL);
    let second = play(dir.path(), model, &["je veux payer ma facture", "oui"], None);
    assert_eq!(second.asked, ["goal_question"], "the learned route needs no routes, plan or step");
    assert_eq!(second.boxes, ["Continue", "Pay now"]);
}
