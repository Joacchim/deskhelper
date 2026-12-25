#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Remembered routes, route switching and resuming from the log (M4).

mod common;

use common::*;
use dh_store::{RouteStore, SessionLog};
use dh_text::TextKey;
use dh_types::{ControlType, Expectation, LearnedRoute, LearnedStep, LogEntry, LogEvent, PlanStep, Selector, StepKind};
use time::macros::date;

const PAY_NOW: [i32; 4] = [100, 400, 220, 440];

fn selector(t: ControlType, name: &str) -> Selector {
    Selector {
        control_type: t,
        name: Some(name.into()),
        name_pattern: None,
        automation_id: None,
        window_pattern: "^Pay your bill".into(),
    }
}

fn plan_step(intent: &str) -> PlanStep {
    PlanStep {
        intent: intent.into(),
        kind: StepKind::OnPc,
        place: "Edge".into(),
        needs_admin: false,
        reads: None,
        install: None,
    }
}

fn learned(steps: Vec<(&str, &str, &str)>, with_plan: bool) -> LearnedRoute {
    LearnedRoute {
        route_id: "web".into(),
        goal_kind: "pay_bill".into(),
        app_key: "msedge.exe".into(),
        steps: steps
            .into_iter()
            .map(|(say, target, appears)| LearnedStep {
                kind: StepKind::OnPc,
                say: say.into(),
                target: Some(selector(ControlType::Button, target)),
                expect: Some(Expectation {
                    appears: vec![selector(ControlType::Text, appears)],
                    disappears: vec![],
                    window_changes: false,
                    target_filled: false,
                }),
                plan_step: with_plan.then(|| plan_step("continuer vers le paiement")),
            })
            .collect(),
        successes: 1,
        failures: 0,
        last_failure_at: None,
    }
}

fn summary_with_pay_now() -> dh_types::Snapshot {
    page(
        vec![
            el(5, "Payment summary", ControlType::Text, [100, 100, 400, 140]),
            el(6, "Pay now", ControlType::Button, PAY_NOW),
        ],
        false,
    )
}

fn confirmed() -> dh_types::Snapshot {
    page(vec![el(7, "Payment confirmed", ControlType::Text, [100, 100, 400, 140])], false)
}

fn kinds(o: &Outcome) -> Vec<&str> {
    o.requests.iter().map(|r| r.kind).collect()
}

#[test]
fn a_route_that_reached_its_goal_is_replayed_without_asking_for_routes() {
    let dir = tempfile::tempdir().unwrap();
    let first = setup(vec![(0, login()), (20_000, summary())], vec!["payer ma facture d'eau", "oui", "oui"]);
    happy_model(&first.model);
    first.model.reply("step", step("Cliquez sur Continuer"));
    let o1 = play_in(dir.path(), "s1", 0, first);
    assert!(o1.said(TextKey::GoalReached));
    let stored = RouteStore::new(dir.path()).best("pay_bill").unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].steps[0].plan_step.as_ref().unwrap().intent, "continuer vers le paiement");

    let second = setup(vec![(0, login()), (20_000, summary())], vec!["payer ma facture d'eau", "oui"]);
    second.model.reply("goal_question", GOAL);
    let o2 = play_in(dir.path(), "s2", 3_600, second);
    assert_eq!(kinds(&o2), ["goal_question"], "no routes, plan or step requested");
    assert!(o2.said(TextKey::KnownRoute));
    assert!(o2.said(TextKey::GoalReached));
    assert_eq!(o2.log.iter().find(|e| e.event == LogEvent::RouteChosen).unwrap().text, "learned");
    assert_eq!(RouteStore::new(dir.path()).best("pay_bill").unwrap()[0].successes, 2);
}

#[test]
fn a_learned_route_that_fails_is_recorded_and_the_model_route_takes_over() {
    let dir = tempfile::tempdir().unwrap();
    let store = RouteStore::new(dir.path());
    store.record_success(&learned(vec![("Cliquez sur Valider", "Gone", "Payment summary")], false)).unwrap();
    let s = setup(vec![(0, login()), (30_000, summary())], vec!["payer ma facture", "oui", "oui"]);
    happy_model(&s.model);
    s.model.reply("step", step("Cliquez sur Continuer"));
    let o = play_in(dir.path(), "s1", 0, s);
    let e = o.events();
    assert!(e.contains(&LogEvent::RouteFailed));
    assert_eq!(kinds(&o), ["goal_question", "routes", "plan", "step"]);
    assert!(o.said(TextKey::GoalReached), "the model's route of the same id is still offered");
    let stored = &store.best("pay_bill").unwrap()[0];
    assert_eq!((stored.successes, stored.failures), (2, 1));
    assert!(stored.last_failure_at.is_some());
}

#[test]
fn a_learned_target_that_no_longer_matches_falls_back_to_a_proposed_step() {
    let dir = tempfile::tempdir().unwrap();
    let store = RouteStore::new(dir.path());
    store.record_success(&learned(vec![("Cliquez sur Valider", "Gone", "Payment summary")], true)).unwrap();
    let s = setup(vec![(0, login()), (30_000, summary())], vec!["payer ma facture", "oui"]);
    s.model.reply("goal_question", GOAL);
    s.model.reply("step", step("Cliquez sur Continuer"));
    let o = play_in(dir.path(), "s1", 0, s);
    assert_eq!(kinds(&o), ["goal_question", "step"], "only the step is proposed, not the route");
    assert!(!o.events().contains(&LogEvent::RouteFailed));
    assert!(o.said(TextKey::GoalReached));
    let stored = &store.best("pay_bill").unwrap()[0];
    assert_eq!(stored.steps[0].target.as_ref().unwrap().name.as_deref(), Some("Continue"), "the new target is kept");
}

fn interrupted(dir: &std::path::Path) {
    let mut log = SessionLog::new(dir.join("log"));
    let line = |event, text: &str, route_id: Option<&str>, goal_kind: Option<&str>| LogEntry {
        at: "2027-01-15T09:00:00Z".into(),
        session: "s0".into(),
        event,
        text: text.into(),
        route_id: route_id.map(String::from),
        goal_kind: goal_kind.map(String::from),
    };
    let day = date!(2027 - 01 - 15);
    log.append(day, &line(LogEvent::Goal, "Vous voulez payer votre facture d'eau.", None, Some("pay_bill"))).unwrap();
    log.append(day, &line(LogEvent::RouteChosen, "learned", Some("web"), None)).unwrap();
    log.append(day, &line(LogEvent::StepDone, "Cliquez sur Continuer", Some("web"), None)).unwrap();
}

#[test]
fn an_interrupted_task_resumes_at_its_next_step() {
    let dir = tempfile::tempdir().unwrap();
    let route = learned(
        vec![
            ("Cliquez sur Continuer", "Continue", "Payment summary"),
            ("Cliquez sur Payer", "Pay now", "Payment confirmed"),
        ],
        false,
    );
    RouteStore::new(dir.path()).record_success(&route).unwrap();
    interrupted(dir.path());
    let s = setup(vec![(0, summary_with_pay_now()), (20_000, confirmed())], vec!["oui"]);
    let o = play_in(dir.path(), "s1", 0, s);
    assert!(o.captions[0].contains("Vous voulez payer votre facture d'eau."), "{:?}", o.captions);
    assert!(o.requests.is_empty(), "the goal comes from the log, the route from the store");
    let shown: Vec<_> = o.boxes.iter().flatten().map(|(r, _)| *r).collect();
    assert_eq!(shown, [dh_types::Rect::from(PAY_NOW)], "only the second step is boxed");
    assert!(o.said(TextKey::GoalReached));
}

#[test]
fn a_declined_resume_closes_the_old_session_and_is_never_offered_again() {
    let dir = tempfile::tempdir().unwrap();
    interrupted(dir.path());
    let s = setup(vec![(0, login())], vec!["non"]);
    let o = play_in(dir.path(), "s1", 0, s);
    assert!(o.said(TextKey::WhatToDo));
    let old: Vec<_> = read_log(dir.path()).into_iter().filter(|e| e.session == "s0").collect();
    assert_eq!(old.last().unwrap().event, LogEvent::SessionEnd);
    assert_eq!(old.last().unwrap().text, "resume_declined");
    assert_eq!(SessionLog::new(dir.path().join("log")).unfinished().unwrap(), None);
}

#[test]
fn a_saved_route_holds_no_account_from_the_window_title() {
    let dir = tempfile::tempdir().unwrap();
    let mut start = login();
    start.window_title = "Pay your bill (2) - jean.dupont@example.fr - Microsoft Edge".into();
    let mut end = summary();
    end.window_title = start.window_title.clone();
    let s = setup(vec![(0, start), (20_000, end)], vec!["payer ma facture", "oui", "oui"]);
    happy_model(&s.model);
    s.model.reply("step", step("Cliquez sur Continuer"));
    let o = play_in(dir.path(), "s1", 0, s);
    assert!(o.said(TextKey::GoalReached));
    let routes = std::fs::read_to_string(dir.path().join("routes.json")).unwrap();
    assert!(!routes.contains('@') && !routes.contains("dupont"), "{routes}");
    assert!(routes.contains(r#""window_pattern": "^Pay your bill \\(\\d+\\)""#), "{routes}");
}

#[test]
fn a_step_answered_yes_it_worked_is_kept_in_the_saved_route() {
    let dir = tempfile::tempdir().unwrap();
    let s = setup(vec![(0, login())], vec!["payer ma facture", "oui", "oui", "oui"]);
    happy_model(&s.model);
    s.model.reply("step", step("Cliquez sur Continuer"));
    let o = play_in(dir.path(), "s1", 0, s);
    assert!(o.events().contains(&LogEvent::StepUnconfirmed));
    assert!(o.said(TextKey::GoalReached));
    let stored = RouteStore::new(dir.path()).best("pay_bill").unwrap();
    assert_eq!(stored[0].steps.len(), 1);
}

#[test]
fn closing_the_panel_while_guiding_hides_the_box_and_the_task_is_offered_next_time() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(vec![(0, login())], vec!["payer ma facture d'eau", "oui", "oui"]);
    happy_model(&s.model);
    s.model.reply("step", step("Cliquez sur Continuer"));
    s.inputs = vec![(10_000, dh_guide::Input::Closed)];
    let o = play_in(dir.path(), "s1", 0, s);
    assert!(o.box_shown());
    assert_eq!(o.boxes.last(), Some(&None), "the box goes with the panel");
    assert!(!o.events().contains(&LogEvent::SessionEnd));

    let o2 = play_in(dir.path(), "s2", 3_600, setup(vec![(0, login())], vec![]));
    assert!(o2.captions[0].starts_with("La dernière fois"), "{:?}", o2.captions);
}

#[test]
fn the_next_learned_route_starts_its_unconfirmed_count_from_zero() {
    // "Payment summary" never shows, so every step times out and the person says it worked.
    // The first learned route fails on its two unconfirmed steps (D19); the second still gets
    // its two steps.
    let dir = tempfile::tempdir().unwrap();
    let store = RouteStore::new(dir.path());
    let two_steps = vec![("Cliquez sur Continuer", "Continue", "Payment summary"); 2];
    for id in ["a", "b"] {
        store.record_success(&LearnedRoute { route_id: id.into(), ..learned(two_steps.clone(), false) }).unwrap();
    }
    let answers = vec!["payer ma facture", "oui", "oui", "oui", "oui", "oui"];
    let s = setup(vec![(0, login())], answers);
    s.model.reply("goal_question", GOAL);
    let o = play_in(dir.path(), "s1", 0, s);
    let chosen = o.log.iter().filter(|e| e.event == LogEvent::RouteChosen).count();
    assert_eq!(chosen, 2, "both learned routes were tried");
    assert_eq!(o.events().iter().filter(|e| **e == LogEvent::StepUnconfirmed).count(), 4, "two on each");
}
