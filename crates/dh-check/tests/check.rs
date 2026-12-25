#![allow(clippy::unwrap_used, clippy::expect_used)]

use dh_check::{
    before_check, box_visible, resolve, typing_refusal, Before, Refusal, Resolved, RevealHint, WatchState, Watcher,
    ASK_FINISHED_MS, WAIT_LIMIT_MS,
};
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
        focused: false,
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
    let mut w = Watcher::new(before.clone(), summary(), cont(), 0);
    assert_eq!(w.observe(&before, 2_000), WatchState::Waiting);
    assert_eq!(w.observe(&after(), 5_000), WatchState::Waiting);
    assert_eq!(w.observe(&after(), 5_150), WatchState::Waiting);
    assert_eq!(w.observe(&after(), 5_300), WatchState::Done);
}

#[test]
fn a_change_that_flickers_away_starts_the_confirmation_over() {
    let before = window(1400, vec![button()]);
    let mut w = Watcher::new(before.clone(), summary(), cont(), 0);
    assert_eq!(w.observe(&after(), 5_000), WatchState::Waiting);
    assert_eq!(w.observe(&before, 5_150), WatchState::Waiting);
    assert_eq!(w.observe(&after(), 5_400), WatchState::Waiting);
    assert_eq!(w.observe(&after(), 5_700), WatchState::Done);
}

#[test]
fn a_change_within_the_settle_window_is_not_testable() {
    let before = window(1400, vec![button()]);
    let mut w = Watcher::new(before, summary(), cont(), 0);
    assert_eq!(w.observe(&after(), 1_000), WatchState::NotTestable);
}

#[test]
fn no_change_for_60_s_times_out_and_a_restart_waits_again() {
    let before = window(1400, vec![button()]);
    let mut w = Watcher::new(before.clone(), summary(), cont(), 0);
    assert_eq!(w.observe(&before, 59_999), WatchState::Waiting);
    assert_eq!(w.observe(&before, 60_000), WatchState::TimedOut);
    w.restart(60_000);
    assert_eq!(w.observe(&before, 61_000), WatchState::Waiting);
}

fn email_selector() -> Selector {
    Selector {
        control_type: ControlType::Edit,
        name: Some("Email address".into()),
        name_pattern: None,
        automation_id: None,
        window_pattern: "^Pay your bill".into(),
    }
}

fn typing() -> Expectation {
    Expectation { target_filled: true, ..Default::default() }
}

/// The login page with its email field in the given state.
fn login_with(filled: Filled, focused: bool) -> Snapshot {
    let mut field = el(2, "Email address", ControlType::Edit, [100, 150, 500, 180]);
    field.editable = true;
    field.filled = filled;
    field.focused = focused;
    window(1400, vec![field])
}

fn typing_watcher() -> Watcher {
    Watcher::new(login_with(Filled::False, false), typing(), email_selector(), 0)
}

#[test]
fn a_filled_field_that_lost_the_focus_is_done() {
    let mut w = typing_watcher();
    assert_eq!(w.observe(&login_with(Filled::False, true), 3_000), WatchState::Waiting);
    assert_eq!(w.observe(&login_with(Filled::True, true), 5_000), WatchState::Waiting, "still typing");
    assert_eq!(w.observe(&login_with(Filled::True, false), 7_000), WatchState::Done);
}

#[test]
fn a_filled_field_still_focused_is_a_question_after_the_delay_from_its_first_filled_report() {
    let mut w = typing_watcher();
    assert_eq!(w.observe(&login_with(Filled::True, true), 4_000), WatchState::Waiting);
    assert_eq!(w.observe(&login_with(Filled::True, true), 4_000 + ASK_FINISHED_MS - 1), WatchState::Waiting);
    assert_eq!(w.observe(&login_with(Filled::True, true), 4_000 + ASK_FINISHED_MS), WatchState::AskFinished);
}

#[test]
fn emptied_again_restarts_the_delay() {
    let mut w = typing_watcher();
    assert_eq!(w.observe(&login_with(Filled::True, true), 4_000), WatchState::Waiting);
    assert_eq!(w.observe(&login_with(Filled::False, true), 5_000), WatchState::Waiting);
    assert_eq!(w.observe(&login_with(Filled::True, true), 6_000), WatchState::Waiting);
    assert_eq!(w.observe(&login_with(Filled::True, true), 4_000 + ASK_FINISHED_MS), WatchState::Waiting);
    assert_eq!(w.observe(&login_with(Filled::True, true), 6_000 + ASK_FINISHED_MS), WatchState::AskFinished);
}

#[test]
fn an_unreadable_field_is_a_question_once_it_lost_the_focus_it_had() {
    let mut w = typing_watcher();
    assert_eq!(w.observe(&login_with(Filled::Unknown, false), 3_000), WatchState::Waiting, "never focused yet");
    assert_eq!(w.observe(&login_with(Filled::Unknown, true), 4_000), WatchState::Waiting);
    assert_eq!(w.observe(&login_with(Filled::Unknown, false), 9_000), WatchState::AskFinished);
}

#[test]
fn a_field_filled_before_any_typing_is_not_testable() {
    let mut w = typing_watcher();
    assert_eq!(w.observe(&login_with(Filled::True, false), 500), WatchState::NotTestable);
}

#[test]
fn an_empty_field_times_out_like_any_step() {
    let mut w = typing_watcher();
    assert_eq!(w.observe(&login_with(Filled::False, true), WAIT_LIMIT_MS - 1), WatchState::Waiting);
    assert_eq!(w.observe(&login_with(Filled::False, true), WAIT_LIMIT_MS), WatchState::TimedOut);
    let mut gone = typing_watcher();
    assert_eq!(gone.observe(&window(1400, vec![]), WAIT_LIMIT_MS), WatchState::TimedOut, "the field left the screen");
}

#[test]
fn a_typing_step_needs_an_editable_field_not_yet_filled() {
    let field =
        |editable: bool, filled: Filled| Element { editable, filled, ..login_with(filled, false).elements[1].clone() };
    assert_eq!(typing_refusal(&typing(), &field(false, Filled::False)), Some(Refusal::NotEditable));
    assert_eq!(typing_refusal(&typing(), &field(true, Filled::True)), Some(Refusal::AlreadyFilled));
    assert_eq!(typing_refusal(&typing(), &field(true, Filled::False)), None);
    assert_eq!(typing_refusal(&typing(), &field(true, Filled::Unknown)), None);
    assert_eq!(typing_refusal(&summary(), &field(false, Filled::True)), None, "only typing steps are checked");
}
