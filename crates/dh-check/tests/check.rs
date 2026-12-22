#![allow(clippy::unwrap_used, clippy::expect_used)]

use dh_check::{before_check, box_visible, resolve, Before, Refusal, Resolved, RevealHint, WatchState, Watcher};
use dh_ports::Hit;
use dh_types::{ControlType, Element, Expectation, Filled, Rect, Selector, Snapshot};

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
        editable: false,
        filled: Filled::Unknown,
        parent: None,
    }
}

fn window(width: i32, mut rest: Vec<Element>) -> Snapshot {
    let mut elements = vec![el(0, "Pay your bill", ControlType::Window, [0, 0, width, 800])];
    elements.append(&mut rest);
    Snapshot {
        taken_at: 0,
        windows_build: 26100,
        window_title: "Pay your bill - Edge".into(),
        process_name: "msedge.exe".into(),
        process_elevated: false,
        elements,
        unreadable: 0,
    }
}

fn cont() -> Selector {
    Selector {
        control_type: ControlType::Button,
        name: Some("Continue".into()),
        name_pattern: None,
        automation_id: None,
        window_pattern: "^Pay your bill".into(),
    }
}

fn button() -> Element {
    el(1, "Continue", ControlType::Button, [100, 100, 200, 140])
}

fn hit(e: &Element, title: &str) -> Hit {
    Hit { element: e.clone(), window_title: title.into() }
}

#[test]
fn a_visible_enabled_button_needs_a_probe_then_is_valid_when_it_wins_the_hit_test() {
    let s = window(1400, vec![button()]);
    assert_eq!(before_check(&cont(), &s, None), Before::Valid { target: button(), needs_probe: true });
    let inner = el(2, "Continue", ControlType::Text, [110, 110, 190, 130]);
    let h = hit(&inner, "Pay your bill - Edge");
    assert_eq!(before_check(&cont(), &s, Some(&h)), Before::Valid { target: button(), needs_probe: false });
}

#[test]
fn a_covered_target_asks_to_bring_its_window_forward() {
    let s = window(1400, vec![button()]);
    let h = hit(&el(9, "", ControlType::Pane, [0, 0, 500, 500]), "Notepad");
    assert_eq!(before_check(&cont(), &s, Some(&h)), Before::Hidden(RevealHint::BringForward));
    assert!(!box_visible(&button(), "Pay your bill - Edge", Some(&h)));
}

#[test]
fn another_window_in_front_asks_to_bring_it_forward() {
    let mut s = window(1400, vec![button()]);
    s.window_title = "Paramètres".into();
    assert_eq!(before_check(&cont(), &s, None), Before::Hidden(RevealHint::BringForward));
}

#[test]
fn a_target_without_area_or_off_screen_asks_to_scroll() {
    let mut b = button();
    b.offscreen = true;
    assert_eq!(before_check(&cont(), &window(1400, vec![b]), None), Before::Hidden(RevealHint::Scroll));
    let mut z = button();
    z.rect = Rect::default();
    assert_eq!(before_check(&cont(), &window(1400, vec![z]), None), Before::Hidden(RevealHint::Scroll));
}

#[test]
fn a_missing_target_asks_to_open_a_visible_menu_or_widen_a_narrow_window() {
    let menu = el(5, "Menu de navigation", ControlType::Button, [0, 0, 40, 40]);
    assert_eq!(before_check(&cont(), &window(1400, vec![menu]), None), Before::Hidden(RevealHint::OpenMenu));
    assert_eq!(before_check(&cont(), &window(800, vec![]), None), Before::Hidden(RevealHint::Widen));
    assert_eq!(before_check(&cont(), &window(1400, vec![]), None), Before::Refused(Refusal::NotFound));
}

#[test]
fn a_disabled_target_is_refused_and_so_are_two_visible_matches() {
    let mut b = button();
    b.enabled = false;
    assert_eq!(before_check(&cont(), &window(1400, vec![b]), None), Before::Refused(Refusal::Disabled));
    let mut b2 = button();
    b2.id = 7;
    b2.rect = Rect::from([300, 100, 400, 140]);
    assert_eq!(before_check(&cont(), &window(1400, vec![button(), b2]), None), Before::Refused(Refusal::Ambiguous(2)));
}

#[test]
fn automation_id_breaks_a_tie_and_hidden_duplicates_do_not_count() {
    let mut a = button();
    a.automation_id = Some("submit".into());
    let mut b = button();
    b.id = 7;
    b.rect = Rect::from([300, 100, 400, 140]);
    let mut sel = cont();
    sel.automation_id = Some("submit".into());
    let s = window(1400, vec![a.clone(), b]);
    assert_eq!(resolve(&sel, &s), Resolved::Target(&a));
    let mut hidden = button();
    hidden.id = 8;
    hidden.offscreen = true;
    let s = window(1400, vec![button(), hidden]);
    assert_eq!(resolve(&cont(), &s), Resolved::Target(&button()));
}

fn summary() -> Expectation {
    let sel = Selector {
        control_type: ControlType::Text,
        name: Some("Payment summary".into()),
        name_pattern: None,
        automation_id: None,
        window_pattern: "^Pay your bill".into(),
    };
    Expectation { appears: vec![sel], ..Default::default() }
}

fn after() -> Snapshot {
    window(1400, vec![el(3, "Payment summary", ControlType::Text, [100, 100, 300, 130])])
}

#[test]
fn a_change_that_holds_for_300_ms_after_the_settle_window_confirms_the_step() {
    let before = window(1400, vec![button()]);
    let mut w = Watcher::new(before.clone(), summary(), 0);
    assert_eq!(w.observe(&before, 2_000), WatchState::Waiting);
    assert_eq!(w.observe(&after(), 5_000), WatchState::Waiting);
    assert_eq!(w.observe(&after(), 5_150), WatchState::Waiting);
    assert_eq!(w.observe(&after(), 5_300), WatchState::Done);
}

#[test]
fn a_change_that_flickers_away_starts_the_confirmation_over() {
    let before = window(1400, vec![button()]);
    let mut w = Watcher::new(before.clone(), summary(), 0);
    assert_eq!(w.observe(&after(), 5_000), WatchState::Waiting);
    assert_eq!(w.observe(&before, 5_150), WatchState::Waiting);
    assert_eq!(w.observe(&after(), 5_400), WatchState::Waiting);
    assert_eq!(w.observe(&after(), 5_700), WatchState::Done);
}

#[test]
fn a_change_within_the_settle_window_is_not_testable() {
    let before = window(1400, vec![button()]);
    let mut w = Watcher::new(before, summary(), 0);
    assert_eq!(w.observe(&after(), 1_000), WatchState::NotTestable);
}

#[test]
fn no_change_for_60_s_times_out_and_a_restart_waits_again() {
    let before = window(1400, vec![button()]);
    let mut w = Watcher::new(before.clone(), summary(), 0);
    assert_eq!(w.observe(&before, 59_999), WatchState::Waiting);
    assert_eq!(w.observe(&before, 60_000), WatchState::TimedOut);
    w.restart(60_000);
    assert_eq!(w.observe(&before, 61_000), WatchState::Waiting);
}
