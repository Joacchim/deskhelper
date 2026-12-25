#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Typing steps (D46): a field that reports filled and lost the focus moves on by itself;
//! otherwise the guide asks whether the person has finished.

mod common;

use common::*;
use dh_guide::{Button, Input};
use dh_text::{fr_with, TextKey};
use dh_types::{ControlType, Element, Filled, LogEvent, Snapshot};

const PASSWORD: [i32; 4] = [100, 200, 500, 230];
const BY_PERSON: &str = "confirmed by the person";

fn field(id: u32, name: &str, rect: [i32; 4], filled: Filled, focused: bool) -> Element {
    Element { filled, focused, is_password: name == "Password", ..el(id, name, ControlType::Edit, rect) }
}

/// The login page with its email and password fields in the given states.
fn login_page(email: (Filled, bool), password: (Filled, bool)) -> Snapshot {
    page(
        vec![
            field(2, "Email address", EMAIL, email.0, email.1),
            field(3, "Password", PASSWORD, password.0, password.1),
            el(4, "Continue", ControlType::Button, BUTTON),
        ],
        false,
    )
}

fn typing(target_ref: u32, say: &str) -> String {
    format!(
        r#"{{"kind":"on_pc","say":"{say}","target_ref":{target_ref},"target_type":"Edit","expect":{{"target_filled":true}}}}"#
    )
}

const EMPTY: (Filled, bool) = (Filled::False, false);
const SECRET: (Filled, bool) = (Filled::Unknown, false);

/// One typing step on the email field, on these frames.
fn email_step(frames: Vec<(u64, Snapshot)>, answers: Vec<&'static str>) -> Setup {
    let s = setup(frames, answers);
    happy_model(&s.model);
    s.model.reply("step", typing(2, "Tapez votre adresse e-mail"));
    s
}

fn done_texts(o: &Outcome) -> Vec<String> {
    o.log.iter().filter(|e| e.event == LogEvent::StepDone).map(|e| e.text.clone()).collect()
}

fn asked_finished(o: &Outcome, name: &str) -> bool {
    o.captions.contains(&fr_with(TextKey::FinishedTyping, &[("field", name)]))
}

#[test]
fn a_filled_field_that_loses_the_focus_moves_on_with_what_the_guide_saw() {
    let frames = vec![
        (0, login_page(EMPTY, SECRET)),
        (8_000, login_page((Filled::True, true), SECRET)),
        (10_000, login_page((Filled::True, false), SECRET)),
    ];
    let o = play(email_step(frames, vec!["payer ma facture", "oui", "oui"]));
    assert!(o.captions.contains(&fr_with(TextKey::FieldFilled, &[("field", "Email address")])), "{:#?}", o.captions);
    assert!(!asked_finished(&o, "Email address"));
    assert_eq!(done_texts(&o), ["Tapez votre adresse e-mail"]);
    assert!(o.said(TextKey::GoalReached));
}

#[test]
fn a_field_still_focused_after_the_delay_is_a_question_and_yes_confirms_it_on_screen() {
    let frames = vec![(0, login_page(EMPTY, SECRET)), (8_000, login_page((Filled::True, true), SECRET))];
    let o = play(email_step(frames, vec!["payer ma facture", "oui", "oui", "oui"]));
    assert!(asked_finished(&o, "Email address"), "{:#?}", o.captions);
    assert_eq!(done_texts(&o), ["Tapez votre adresse e-mail"]);
    assert!(o.said(TextKey::GoalReached));
}

#[test]
fn no_to_the_question_keeps_waiting_on_the_field() {
    let frames = vec![
        (0, login_page(EMPTY, SECRET)),
        (8_000, login_page((Filled::True, true), SECRET)),
        (17_000, login_page((Filled::True, false), SECRET)),
    ];
    let o = play(email_step(frames, vec!["payer ma facture", "oui", "oui", "non"]));
    assert!(asked_finished(&o, "Email address"));
    assert!(o.captions.contains(&fr_with(TextKey::FieldFilled, &[("field", "Email address")])), "{:#?}", o.captions);
    assert_eq!(done_texts(&o), ["Tapez votre adresse e-mail"]);
}

/// A password step, then Continue, whose change never shows: answered « oui » after the wait.
fn password_then_continue(frames: Vec<(u64, Snapshot)>, answers: Vec<&'static str>) -> Setup {
    let s = setup(frames, answers);
    s.model.reply("goal_question", GOAL);
    s.model.reply("routes", ROUTES);
    s.model.reply(
        "plan",
        r#"{"route_id":"web","steps":[
            {"intent":"taper le mot de passe","kind":"on_pc","where":"Edge","needs_admin":false},
            {"intent":"continuer","kind":"on_pc","where":"Edge","needs_admin":false}]}"#,
    );
    s.model.reply("step", typing(3, "Tapez votre mot de passe"));
    s.model.reply("step", step("Cliquez sur Continuer").replace(r#""target_ref":3"#, r#""target_ref":4"#));
    s
}

#[test]
fn a_password_that_lost_the_focus_is_confirmed_by_the_person_and_never_counts_as_unconfirmed() {
    let frames = vec![
        (0, login_page(EMPTY, SECRET)),
        (8_000, login_page(EMPTY, (Filled::Unknown, true))),
        (10_000, login_page(EMPTY, SECRET)),
    ];
    let o = play(password_then_continue(frames, vec!["payer ma facture", "oui", "oui", "oui", "oui"]));
    assert!(asked_finished(&o, "Password"), "{:#?}", o.captions);
    assert_eq!(done_texts(&o), [BY_PERSON]);
    assert_eq!(o.events().iter().filter(|e| **e == LogEvent::StepUnconfirmed).count(), 1, "Continue");
    assert!(!o.events().contains(&LogEvent::RouteFailed), "one unconfirmed step in a row is not two");
    assert!(o.said(TextKey::GoalReached));
}

#[test]
fn pressing_done_on_a_password_confirms_it_without_a_question() {
    let frames = vec![(0, login_page(EMPTY, SECRET)), (8_000, login_page(EMPTY, (Filled::Unknown, true)))];
    let mut s = password_then_continue(frames, vec!["payer ma facture", "oui", "oui", "oui"]);
    s.inputs = vec![(9_000, Input::Button(Button::Done))];
    let o = play(s);
    assert!(!asked_finished(&o, "Password"), "{:#?}", o.captions);
    let did_it_work = o.captions.iter().filter(|c| *c == dh_text::fr(TextKey::DidItWork)).count();
    assert_eq!(did_it_work, 1, "asked for Continue only: the press answered for the password");
    assert_eq!(done_texts(&o), [BY_PERSON]);
}

#[test]
fn yes_after_the_wait_limit_on_a_password_is_the_persons_confirmation() {
    let frames = vec![(0, login_page(EMPTY, SECRET))];
    let o = play(password_then_continue(frames, vec!["payer ma facture", "oui", "oui", "oui", "oui"]));
    assert!(o.said(TextKey::DidItWork));
    assert_eq!(done_texts(&o), [BY_PERSON]);
    assert_eq!(o.events().iter().filter(|e| **e == LogEvent::StepUnconfirmed).count(), 1, "Continue only");
}

#[test]
fn a_typing_step_on_a_field_that_accepts_no_typing_or_is_already_filled_is_refused() {
    let frames = vec![
        (0, login_page((Filled::True, false), SECRET)),
        (8_000, login_page((Filled::True, false), (Filled::Unknown, true))),
        (10_000, login_page((Filled::True, false), SECRET)),
    ];
    let s = setup(frames, vec!["payer ma facture", "oui", "oui", "oui"]);
    happy_model(&s.model);
    s.model.reply(
        "step",
        r#"{"kind":"on_pc","say":"Tapez","target_ref":4,"target_type":"Button","expect":{"target_filled":true}}"#,
    );
    s.model.reply("step", typing(2, "Tapez votre adresse e-mail"));
    s.model.reply("step", typing(3, "Tapez votre mot de passe"));
    let o = play(s);
    let steps: Vec<_> = o.requests.iter().filter(|r| r.kind == "step").collect();
    assert_eq!(steps.len(), 3, "Continue accepts no typing, and the email is already filled");
    assert_eq!(done_texts(&o), [BY_PERSON]);
}

fn count(o: &Outcome, caption: &str) -> usize {
    o.captions.iter().filter(|c| *c == caption).count()
}

#[test]
fn no_on_a_password_waits_for_the_focus_to_come_back_before_asking_again() {
    let frames = vec![
        (0, login_page(EMPTY, SECRET)),
        (8_000, login_page(EMPTY, (Filled::Unknown, true))),
        (10_000, login_page(EMPTY, SECRET)),
    ];
    let answers = vec!["payer ma facture", "oui", "oui", "non", "oui", "oui"];
    let o = play(password_then_continue(frames, answers));
    let finished = fr_with(TextKey::FinishedTyping, &[("field", "Password")]);
    assert_eq!(count(&o, &finished), 1, "{:#?}", o.captions);
    assert_eq!(count(&o, dh_text::fr(TextKey::DidItWork)), 2, "the wait limit, then Continue");
    assert_eq!(done_texts(&o), [BY_PERSON]);
}

#[test]
fn the_wait_limit_question_after_a_no_is_repeated_as_itself() {
    let frames = vec![
        (0, login_page(EMPTY, SECRET)),
        (8_000, login_page((Filled::True, true), SECRET)),
        (15_000, login_page((Filled::False, true), SECRET)),
    ];
    let o = play(email_step(frames, vec!["payer ma facture", "oui", "oui", "non", ""]));
    assert_eq!(count(&o, &fr_with(TextKey::FinishedTyping, &[("field", "Email address")])), 1, "{:#?}", o.captions);
    assert_eq!(count(&o, dh_text::fr(TextKey::DidItWork)), 2, "asked, then repeated after the silence");
}
