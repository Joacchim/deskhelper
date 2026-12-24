#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Full sessions with a scripted model: the spoken goal, routes, plans, model steps and the
//! Safety Gate's questions (M3).

mod common;

use common::*;
use dh_guide::{classify, Answer, Button, Input};
use dh_ports::Part;
use dh_text::{fr_with, TextKey};
use dh_types::{ControlType, Helper, LogEvent, Rect};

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

fn count(o: &Outcome, key: TextKey) -> usize {
    o.captions.iter().filter(|c| *c == dh_text::fr(key)).count()
}

#[test]
fn two_silences_leave_the_question_waiting_until_the_panel_closes() {
    let o = play(setup(vec![(0, login())], vec![]));
    assert_eq!(count(&o, TextKey::DidNotHear), 1);
    assert_eq!(count(&o, TextKey::WhatToDo), 2, "the question is said again once");
    assert_eq!(count(&o, TextKey::WaitingForYou), 1);
    assert!(!o.said(TextKey::ComeBackLater));
    assert!(o.requests.is_empty());
    assert!(!o.events().contains(&LogEvent::SessionEnd), "only closing the panel ended it");
}

#[test]
fn an_answer_gives_the_next_question_its_own_repeat() {
    let s = setup(vec![(0, login())], vec!["", "je veux payer ma facture", ""]);
    s.model.reply("goal_question", GOAL);
    let o = play(s);
    assert_eq!(count(&o, TextKey::DidNotHear), 2, "the confirmation is said again too");
    assert_eq!(count(&o, TextKey::IsThatRight), 2);
}

#[test]
fn repeat_after_the_wait_asks_and_listens_again() {
    let mut s = setup(vec![(0, login())], vec![]);
    s.inputs = vec![(600_000, Input::Button(Button::Repeat))];
    let o = play(s);
    assert_eq!(count(&o, TextKey::WhatToDo), 4);
    assert_eq!(count(&o, TextKey::DidNotHear), 2, "listening again after Répéter");
    assert_eq!(count(&o, TextKey::WaitingForYou), 2);
}

#[test]
fn without_a_microphone_a_goal_typed_ten_minutes_later_is_heard() {
    let mut s = setup(vec![(0, login())], vec![]);
    s.mic = Mic::Absent;
    s.inputs = vec![(600_000, Input::Text("je veux payer ma facture".into()))];
    s.model.reply("goal_question", GOAL);
    let o = play(s);
    assert!(!o.said(TextKey::DidNotHear), "typing has no silence");
    assert_eq!(o.requests.iter().filter(|r| r.kind == "goal_question").count(), 1);
    assert!(o.said(TextKey::IsThatRight));
}

#[test]
fn a_failing_microphone_is_said_once_and_answers_are_typed() {
    let mut s = setup(vec![(0, login())], vec![]);
    s.mic = Mic::Fails;
    s.inputs = vec![(5_000, Input::Text("je veux payer ma facture".into())), (6_000, Input::Text("oui".into()))];
    s.model.reply("goal_question", GOAL);
    let o = play(s);
    assert_eq!(count(&o, TextKey::MicLost), 1);
    assert!(o.said(TextKey::IsThatRight));
    assert!(o.requests.iter().any(|r| r.kind == "routes"), "the typed oui confirmed the goal");
}

#[test]
fn an_unreachable_model_is_said_and_the_session_waits_on_three_buttons() {
    let o = play(setup(vec![(0, login())], vec!["je veux payer ma facture"]));
    assert!(o.said(TextKey::ModelUnavailable));
    assert_eq!(o.offered().last().unwrap(), &[Button::Retry, Button::Abandon, Button::AskHelper]);
    assert!(o.ended_ms >= CLOSED_AT_MS, "only closing the panel ended it");
    assert!(!o.events().contains(&LogEvent::SessionEnd), "closed while blocked, it stays resumable");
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
    assert!(o.said(TextKey::NoRouteFound), "no route failed, so no step is named");
}

#[test]
fn the_warning_names_the_registered_helper() {
    let mut s = setup(vec![(0, login())], vec!["payer ma facture", "oui", "oui", "non"]);
    s.profile.helpers.push(Helper { label: "Marie".into(), relation: Some("ma fille".into()), email: None });
    happy_model(&s.model);
    s.model.reply("step", step("Achetez une carte cadeau"));
    let o = play(s);
    let want = fr_with(TextKey::AskHelperFirst, &[("helper", "Marie")]);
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
    s.profile.helpers.push(Helper { label: "Marie".into(), relation: Some("ma fille".into()), email: None });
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
