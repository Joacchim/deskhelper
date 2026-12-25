#![allow(clippy::unwrap_used, clippy::expect_used)]

//! How a session ends (D45): the goal reached waits for the person's thanks; a blocked session
//! offers to retry, give up or ask a helper.

mod common;

use common::*;
use dh_guide::{summary, Button, Input};
use dh_ports::Drafted;
use dh_store::SessionLog;
use dh_text::{fr, fr_with, TextKey};
use dh_types::{ControlType, Helper, LogEvent};

fn confirmed() -> dh_types::Snapshot {
    page(vec![el(7, "Payment confirmed", ControlType::Text, [100, 100, 400, 140])], false)
}

const TWO_STEP_PLAN: &str = r#"{"route_id":"web","steps":[
    {"intent":"continuer vers le paiement","kind":"on_pc","where":"Edge","needs_admin":false},
    {"intent":"valider le paiement","kind":"on_pc","where":"Edge","needs_admin":false}]}"#;
const BAD: &str =
    r#"{"kind":"on_pc","say":"Cliquez","target_ref":99,"target_type":"Button","expect":{"window_changes":true}}"#;
const VALIDATE: &str = r#"{"kind":"on_pc","say":"Cliquez sur le résumé","target_ref":5,"target_type":"Text","expect":{"appears":[{"control_type":"Text","name":"Payment confirmed","window_pattern":"^Pay your bill"}]}}"#;

fn press(at_ms: u64, button: Button) -> (u64, Input) {
    (at_ms, Input::Button(button))
}

fn ends(o: &Outcome) -> Vec<String> {
    o.log.iter().filter(|e| e.event == LogEvent::SessionEnd).map(|e| e.text.clone()).collect()
}

fn happy() -> Setup {
    let s = setup(vec![(0, login()), (8_000, summary())], vec!["payer ma facture", "oui", "oui"]);
    happy_model(&s.model);
    s.model.reply("step", step("Cliquez sur Continuer"));
    s
}

#[test]
fn a_reached_goal_waits_for_the_thanks_which_closes_the_panel() {
    let mut s = happy();
    s.inputs = vec![press(200_000, Button::Thanks)];
    let o = play(s);
    assert!(o.said(TextKey::GoalReached));
    let thanks = o.offers.iter().find(|offer| offer.iter().any(|(b, _)| *b == Button::Thanks)).unwrap();
    assert_eq!(thanks, &[(Button::Thanks, fr(TextKey::ThanksDone).to_string())]);
    assert_eq!(o.closed, 1);
    assert!((200_000..CLOSED_AT_MS).contains(&o.ended_ms), "the thanks ended it, at {}", o.ended_ms);
    assert_eq!(ends(&o), ["goal_reached"]);
}

#[test]
fn closing_the_panel_after_the_goal_counts_as_finished() {
    let dir = tempfile::tempdir().unwrap();
    let o = play_in(dir.path(), "s1", 0, happy());
    assert!(o.ended_ms >= CLOSED_AT_MS, "the session waited for the person");
    assert_eq!(ends(&o), ["goal_reached"]);
    assert!(SessionLog::new(dir.path().join("log")).unfinished().unwrap().is_none());
}

/// One route of two steps: the first is confirmed, the second refused three times.
fn stuck_on_the_second_step() -> Setup {
    let s =
        setup(vec![(0, login()), (8_000, summary()), (200_000, confirmed())], vec!["payer ma facture", "oui", "oui"]);
    s.model.reply("goal_question", GOAL);
    s.model.reply("routes", ROUTES);
    s.model.reply("plan", TWO_STEP_PLAN);
    s.model.reply("step", step("Cliquez sur Continuer"));
    for _ in 0..3 {
        s.model.reply("step", BAD);
    }
    s
}

#[test]
fn no_route_left_names_the_stopped_step_and_offers_three_buttons() {
    let mut s = stuck_on_the_second_step();
    s.profile.helpers.push(Helper { label: "Marie".into(), relation: None, email: None });
    let o = play(s);
    let want = fr_with(TextKey::NoRouteLeft, &[("step", "valider le paiement")]);
    assert!(o.captions.contains(&want), "{:?}", o.captions);
    let offer = o.offers.last().unwrap();
    assert_eq!(
        offer,
        &[
            (Button::Retry, fr(TextKey::RetryButton).to_string()),
            (Button::Abandon, fr(TextKey::AbandonButton).to_string()),
            (Button::AskHelper, fr_with(TextKey::AskHelperButton, &[("helper", "Marie")])),
        ]
    );
    assert!(o.ended_ms >= CLOSED_AT_MS);
    assert!(ends(&o).is_empty(), "closed while blocked, it stays resumable");
}

#[test]
fn retry_goes_back_to_the_stopped_step_keeping_the_confirmed_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = stuck_on_the_second_step();
    s.model.reply("step", VALIDATE);
    s.inputs = vec![press(150_000, Button::Retry), press(300_000, Button::Thanks)];
    let o = play_in(dir.path(), "s1", 0, s);
    assert!(o.captions.iter().any(|c| c.starts_with("Je suis bloqué")), "{:#?}", o.captions);
    let steps: Vec<_> = o.requests.iter().filter(|r| r.kind == "step").collect();
    assert_eq!(steps.len(), 5, "one for the first step, four for the second");
    assert_eq!(o.requests.iter().filter(|r| r.kind == "plan" || r.kind == "routes").count(), 2, "no replan");
    assert_eq!(o.events().iter().filter(|e| **e == LogEvent::StepDone).count(), 2);
    assert_eq!(ends(&o), ["goal_reached"]);
    let saved = dh_store::RouteStore::new(dir.path()).best("pay_bill").unwrap();
    assert_eq!(saved[0].steps.len(), 2, "the step confirmed before the retry is in the learned route");
}

#[test]
fn a_malformed_step_reply_while_guiding_counts_as_a_refusal_and_never_blocks() {
    let s = setup(vec![(0, login()), (30_000, summary())], vec!["payer ma facture", "oui", "oui"]);
    happy_model(&s.model);
    for _ in 0..2 {
        s.model.reply("step", "pas du JSON");
    }
    s.model.reply("step", step("Cliquez sur Continuer"));
    let o = play(s);
    assert!(!o.said(TextKey::ModelUnavailable));
    assert_eq!(o.requests.iter().filter(|r| r.kind == "step").count(), 3);
    assert_eq!(ends(&o), ["goal_reached"]);
}

#[test]
fn retry_after_the_model_was_unreachable_sends_the_same_request_again() {
    let mut s = happy();
    s.model.replies.lock().unwrap().remove("plan");
    s.model.unreachable_once("plan");
    s.model.reply("plan", PLAN);
    s.inputs = vec![press(60_000, Button::Retry), press(200_000, Button::Thanks)];
    s.frames.retain(|f| f.at_ms == 0);
    s.frames.push(dh_ports::fakes::Frame { at_ms: 100_000, snapshot: summary(), cover: None });
    let o = play(s);
    assert!(o.said(TextKey::ModelUnavailable));
    let plans: Vec<_> = o.requests.iter().filter(|r| r.kind == "plan").collect();
    assert_eq!(plans.len(), 2);
    let asked = |r: &dh_ports::ChatRequest| -> String {
        let text: String = r
            .messages
            .iter()
            .flat_map(|m| &m.parts)
            .filter_map(|p| if let dh_ports::Part::Text(t) = p { Some(t.as_str()) } else { None })
            .collect();
        text.lines().filter(|l| l.starts_with("Goal:") || l.starts_with("Chosen route:")).collect()
    };
    assert!(!asked(plans[0]).is_empty());
    assert_eq!(asked(plans[0]), asked(plans[1]), "the same goal and route, against the live screen");
    assert_eq!(o.requests.iter().filter(|r| r.kind == "routes").count(), 1);
    assert_eq!(ends(&o), ["goal_reached"]);
}

#[test]
fn an_unreachable_model_while_guiding_blocks_instead_of_failing_the_route() {
    let mut s = happy();
    s.model.replies.lock().unwrap().remove("step");
    s.model.unreachable_once("step");
    s.model.reply("step", step("Cliquez sur Continuer"));
    s.inputs = vec![press(60_000, Button::Retry), press(200_000, Button::Thanks)];
    s.frames.retain(|f| f.at_ms == 0);
    s.frames.push(dh_ports::fakes::Frame { at_ms: 100_000, snapshot: summary(), cover: None });
    let o = play(s);
    assert!(o.said(TextKey::ModelUnavailable));
    assert!(!o.events().contains(&LogEvent::RouteFailed));
    assert_eq!(ends(&o), ["goal_reached"]);
}

#[test]
fn abandon_ends_the_session_and_it_is_never_offered_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = stuck_on_the_second_step();
    s.inputs = vec![press(150_000, Button::Abandon)];
    let o = play_in(dir.path(), "s1", 0, s);
    assert!(o.said(TextKey::Abandoned));
    assert_eq!(ends(&o), ["abandoned"]);
    assert_eq!(o.closed, 1);
    assert!(o.ended_ms < CLOSED_AT_MS);
    assert!(SessionLog::new(dir.path().join("log")).unfinished().unwrap().is_none());
}

#[test]
fn the_helper_button_opens_a_draft_with_the_summary_and_keeps_the_session_resumable() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = stuck_on_the_second_step();
    s.profile.helpers.push(Helper { label: "Marie".into(), relation: None, email: Some("marie@example.org".into()) });
    s.inputs = vec![press(150_000, Button::AskHelper)];
    let o = play_in(dir.path(), "s1", 0, s);
    assert!(o.captions.contains(&fr_with(TextKey::AskHelperSummary, &[("helper", "Marie")])));
    let (draft, pdf) = o.drafts.first().unwrap();
    assert_eq!(draft.to.as_deref(), Some("marie@example.org"));
    assert_eq!(draft.subject, fr(TextKey::MailSubject));
    assert!(draft.body.contains("payer votre facture d'eau"), "{}", draft.body);
    assert!(pdf.starts_with(b"%PDF-"));
    let text = o.documents.last().unwrap();
    for want in [
        fr_with(TextKey::SummaryTitle, &[("helper", "Marie")]),
        fr_with(TextKey::SummaryRoute, &[("route", "On va payer sur le site de la compagnie des eaux.")]),
        fr_with(TextKey::SummaryStepsDone, &[("count", "1")]),
        fr_with(TextKey::SummaryStoppedAt, &[("step", "Cliquez sur Continuer")]),
    ] {
        assert!(text.contains(&want), "{want:?} missing from {text}");
        assert!(
            pdf_strings(pdf).iter().any(|t| contains(t, &summary::win_ansi(&want))),
            "{want:?} missing from the PDF"
        );
    }
    assert!(ends(&o).is_empty());
    let unfinished = SessionLog::new(dir.path().join("log")).unfinished().unwrap().unwrap();
    assert_eq!(unfinished.session, "s1");
}

/// The bytes of every string in the PDF, literal `( … )` with its escapes or hex `< … >`.
fn pdf_strings(pdf: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < pdf.len() {
        if pdf[i] == b'<' && pdf.get(i + 1) != Some(&b'<') && (i == 0 || pdf[i - 1] != b'<') {
            let end = i + pdf[i..].iter().position(|b| *b == b'>').unwrap();
            let hex = std::str::from_utf8(&pdf[i + 1..end]).unwrap();
            out.push((0..hex.len() / 2).map(|k| u8::from_str_radix(&hex[2 * k..2 * k + 2], 16).unwrap()).collect());
            i = end + 1;
            continue;
        }
        if pdf[i] != b'(' {
            i += 1;
            continue;
        }
        let mut s = Vec::new();
        i += 1;
        while i < pdf.len() && pdf[i] != b')' {
            if pdf[i] == b'\\' {
                i += 1;
                let digits: Vec<u8> = pdf[i..].iter().take(3).take_while(|b| b.is_ascii_digit()).copied().collect();
                if digits.is_empty() {
                    s.push(pdf[i]);
                    i += 1;
                } else {
                    s.push(u8::from_str_radix(std::str::from_utf8(&digits).unwrap(), 8).unwrap());
                    i += digits.len();
                }
            } else {
                s.push(pdf[i]);
                i += 1;
            }
        }
        out.push(s);
        i += 1;
    }
    out
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

#[test]
fn without_a_mail_program_a_new_session_guides_the_sending_and_the_stuck_task_stays_resumable() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = stuck_on_the_second_step();
    s.mail = Some(Drafted::NoMailProgram);
    s.inputs = vec![press(150_000, Button::AskHelper)];
    let o = play_in(dir.path(), "s1", 0, s);
    let trusted = fr(TextKey::TrustedPerson);
    assert!(o.captions.contains(&fr_with(TextKey::AskHelperGuided, &[("helper", trusted)])));
    let sending: Vec<_> = o.all_log.iter().filter(|e| e.session == "s1.send").collect();
    let goal = sending.iter().find(|e| e.event == LogEvent::Goal).unwrap();
    assert_eq!(goal.goal_kind.as_deref(), Some("send_file"));
    assert!(goal.text.contains("resume-s1.pdf"), "{}", goal.text);
    assert!(dir.path().join("documents/resume-s1.pdf").exists());

    // The sending session finishes; the stuck task is still the one offered.
    let mut log = SessionLog::new(dir.path().join("log"));
    let day = time::OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap().date();
    let end = dh_types::LogEntry {
        at: String::new(),
        session: "s1.send".into(),
        event: LogEvent::SessionEnd,
        text: "goal_reached".into(),
        route_id: None,
        goal_kind: None,
    };
    log.append(day, &end).unwrap();
    assert_eq!(log.unfinished().unwrap().unwrap().session, "s1");
}

const THREE_STEP_PLAN: &str = r#"{"route_id":"web","steps":[
    {"intent":"un","kind":"on_pc","where":"Edge","needs_admin":false},
    {"intent":"deux","kind":"on_pc","where":"Edge","needs_admin":false},
    {"intent":"trois","kind":"on_pc","where":"Edge","needs_admin":false}]}"#;

#[test]
fn a_route_failed_on_unconfirmed_steps_gets_its_count_back_on_retry() {
    // The screen never changes, so every step times out and the person says it worked: two
    // unconfirmed steps in a row fail the route (D19). After the retry, the second step is
    // unconfirmed once more, and the third is still asked for.
    let answers = vec!["payer ma facture", "oui", "oui", "oui", "oui", "oui", "oui"];
    let mut s = setup(vec![(0, login())], answers);
    s.model.reply("goal_question", GOAL);
    s.model.reply("routes", ROUTES);
    s.model.reply("plan", THREE_STEP_PLAN);
    for _ in 0..4 {
        s.model.reply("step", step("Cliquez sur Continuer"));
    }
    s.inputs = vec![press(600_000, Button::Retry)];
    let o = play(s);
    let blocked = o.captions.iter().filter(|c| c.starts_with("Je suis bloqué")).count();
    assert_eq!(blocked, 2, "{:#?}", o.captions);
    assert_eq!(o.requests.iter().filter(|r| r.kind == "step").count(), 4, "steps 1, 2, then 2 and 3 again");
}

#[test]
fn the_next_route_starts_its_unconfirmed_count_from_zero() {
    // Every step times out and the person says it worked. The first route fails on its two
    // unconfirmed steps (D19); the second route still gets two steps before it fails too.
    let answers = vec!["payer ma facture", "oui", "oui", "oui", "oui", "oui", "oui", "oui"];
    let s = setup(vec![(0, login())], answers);
    s.model.reply("goal_question", GOAL);
    s.model.reply("routes", TWO_ROUTES);
    s.model.reply("plan", THREE_STEP_PLAN);
    s.model.reply("plan", THREE_STEP_PLAN.replace(r#""route_id":"web""#, r#""route_id":"phone""#));
    for _ in 0..4 {
        s.model.reply("step", step("Cliquez sur Continuer"));
    }
    let o = play(s);
    assert_eq!(o.requests.iter().filter(|r| r.kind == "plan").count(), 2, "both routes were tried");
    assert_eq!(o.requests.iter().filter(|r| r.kind == "step").count(), 4, "two steps on each route");
    assert_eq!(o.events().iter().filter(|e| **e == LogEvent::StepUnconfirmed).count(), 4);
}
