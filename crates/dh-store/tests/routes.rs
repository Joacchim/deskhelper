#![allow(clippy::unwrap_used, clippy::expect_used)]

use dh_store::RouteStore;
use dh_types::{ControlType, Expectation, LearnedRoute, LearnedStep, Selector, StepKind};

fn route(id: &str, goal_kind: &str) -> LearnedRoute {
    let sel = |t, n: &str| Selector {
        control_type: t,
        name: Some(n.into()),
        name_pattern: None,
        automation_id: None,
        window_pattern: "^Pay".into(),
    };
    LearnedRoute {
        route_id: id.into(),
        goal_kind: goal_kind.into(),
        app_key: "msedge.exe".into(),
        steps: vec![LearnedStep {
            kind: StepKind::OnPc,
            say: "Cliquez".into(),
            target: Some(sel(ControlType::Button, "Continue")),
            expect: Some(Expectation {
                appears: vec![sel(ControlType::Text, "Done")],
                disappears: vec![],
                window_changes: false,
            }),
            plan_step: None,
        }],
        successes: 7,
        failures: 3,
        last_failure_at: None,
    }
}

#[test]
fn a_failed_route_ranks_below_one_that_never_failed_and_is_still_offered() {
    let dir = tempfile::tempdir().unwrap();
    let store = RouteStore::new(dir.path());
    store.record_success(&route("a", "pay_bill")).unwrap();
    store.record_success(&route("b", "pay_bill")).unwrap();
    store.record_failure("pay_bill", "a", "2027-01-15").unwrap();
    let ids: Vec<_> = store.best("pay_bill").unwrap().into_iter().map(|r| r.route_id).collect();
    assert_eq!(ids, ["b", "a"]);
    store.record_failure("pay_bill", "a", "2027-01-16").unwrap();
    store.record_failure("pay_bill", "a", "2027-01-17").unwrap();
    let a = store.best("pay_bill").unwrap().into_iter().find(|r| r.route_id == "a").unwrap();
    assert_eq!((a.failures, a.last_failure_at.as_deref()), (3, Some("2027-01-17")));
}

#[test]
fn a_stored_route_starts_at_one_success_whatever_the_caller_sends() {
    let dir = tempfile::tempdir().unwrap();
    let store = RouteStore::new(dir.path());
    store.record_success(&route("a", "pay_bill")).unwrap();
    let a = &store.best("pay_bill").unwrap()[0];
    assert_eq!((a.successes, a.failures), (1, 0));
}

#[test]
fn routes_are_kept_per_goal_kind_and_unknown_failures_are_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let store = RouteStore::new(dir.path());
    store.record_success(&route("web", "pay_bill")).unwrap();
    store.record_success(&route("web", "read_mail")).unwrap();
    store.record_failure("pay_bill", "nope", "2027-01-15").unwrap();
    assert_eq!(store.best("pay_bill").unwrap().len(), 1);
    assert_eq!(store.best("read_mail").unwrap().len(), 1);
    assert_eq!(store.best("pay_bill").unwrap()[0].failures, 0);
}

#[test]
fn a_failure_lowers_the_score_below_a_route_with_fewer_successes() {
    let dir = tempfile::tempdir().unwrap();
    let store = RouteStore::new(dir.path());
    store.record_success(&route("a", "pay_bill")).unwrap();
    store.record_success(&route("a", "pay_bill")).unwrap();
    store.record_success(&route("b", "pay_bill")).unwrap();
    store.record_failure("pay_bill", "a", "2027-01-15").unwrap();
    let ids: Vec<_> = store.best("pay_bill").unwrap().into_iter().map(|r| r.route_id).collect();
    assert_eq!(ids, ["b", "a"], "a: 2 successes, 1 failure scores 3/5; b: 1 success scores 2/3");
}
