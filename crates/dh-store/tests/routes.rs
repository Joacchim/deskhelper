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
                target_filled: false,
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

fn seeded() -> (tempfile::TempDir, RouteStore) {
    let dir = tempfile::tempdir().unwrap();
    let store = RouteStore::new(dir.path());
    store.record_success(&route("a", "pay_bill")).unwrap();
    store.record_success(&route("a", "pay_bill")).unwrap();
    store.record_failure("pay_bill", "a", "2027-01-15").unwrap();
    store.record_success(&route("b", "read_mail")).unwrap();
    (dir, store)
}

#[test]
fn an_export_imports_into_an_empty_store_with_scores_unchanged() {
    let (dir, store) = seeded();
    let file = dir.path().join("mes-chemins.json");
    assert_eq!(store.export(&file).unwrap(), 2);
    let other_dir = tempfile::tempdir().unwrap();
    let other = RouteStore::new(other_dir.path());
    assert_eq!(other.import(&file).unwrap(), dh_store::ImportReport { added: 2, kept: 0 });
    assert_eq!(other.load().unwrap(), store.load().unwrap());
}

#[test]
fn a_route_already_stored_is_kept_as_it_is() {
    let (dir, store) = seeded();
    let file = dir.path().join("mes-chemins.json");
    let other_dir = tempfile::tempdir().unwrap();
    let other = RouteStore::new(other_dir.path());
    other.record_success(&route("a", "pay_bill")).unwrap();
    store.export(&file).unwrap();
    assert_eq!(other.import(&file).unwrap(), dh_store::ImportReport { added: 1, kept: 1 });
    let a = other.best("pay_bill").unwrap().remove(0);
    assert_eq!((a.successes, a.failures), (1, 0), "the local score, not the imported one");
}

fn refused(contents: &str) {
    let (dir, store) = seeded();
    let before = store.load().unwrap();
    let file = dir.path().join("import.json");
    std::fs::write(&file, contents).unwrap();
    assert!(matches!(store.import(&file), Err(dh_store::Error::Refused { .. })), "{contents}");
    assert_eq!(store.load().unwrap(), before, "the store is unchanged");
}

#[test]
fn an_invalid_file_is_refused_whole_and_changes_nothing() {
    let good =
        serde_json::to_value(dh_store::RoutesFile { schema_version: 1, routes: vec![route("z", "pay_bill")] }).unwrap();
    let mut unknown = good.clone();
    unknown["routes"][0]["password"] = "x".into();
    refused(&unknown.to_string());
    let mut empty = good.clone();
    empty["routes"][0]["steps"] = serde_json::json!([]);
    refused(&empty.to_string());
    let mut newer = good.clone();
    newer["schema_version"] = 2.into();
    refused(&newer.to_string());
    let mut big = route("big", "pay_bill");
    big.steps[0].say = "x".repeat(1024 * 1024);
    refused(&serde_json::to_string(&dh_store::RoutesFile { schema_version: 1, routes: vec![big] }).unwrap());
}
