#![allow(clippy::unwrap_used, clippy::expect_used)]

use dh_types::{ControlType, Element, Expectation, Filled, Rect, Selector, Snapshot};

fn el(id: u32, name: &str, t: ControlType) -> Element {
    Element {
        id,
        name: name.into(),
        control_type: t,
        automation_id: None,
        rect: Rect::from([0, 0, 10, 10]),
        enabled: true,
        offscreen: false,
        is_password: false,
        editable: false,
        filled: Filled::Unknown,
        focused: false,
        parent: None,
    }
}

fn snap(title: &str, elements: Vec<Element>) -> Snapshot {
    Snapshot {
        taken_at: 0,
        windows_build: 26100,
        window_title: title.into(),
        process_name: "msedge.exe".into(),
        process_elevated: false,
        elements,
        unreadable: 0,
    }
}

fn sel(name: &str, t: ControlType) -> Selector {
    Selector {
        control_type: t,
        name: Some(name.into()),
        name_pattern: None,
        automation_id: None,
        window_pattern: "Pay your bill".into(),
    }
}

#[test]
fn selector_needs_type_name_and_window() {
    let s = snap(
        "Pay your bill - Edge",
        vec![el(0, "Continue", ControlType::Button), el(1, "Continue", ControlType::Text)],
    );
    assert_eq!(sel("Continue", ControlType::Button).find(&s).len(), 1);
    assert!(sel("Continue", ControlType::Button).find(&snap("Other", s.elements.clone())).is_empty());
    let mut p = sel("x", ControlType::Hyperlink);
    p.name = None;
    p.name_pattern = Some("forgot.*password".into());
    assert_eq!(p.find(&snap("Pay your bill", vec![el(0, "Forgot your password?", ControlType::Hyperlink)])).len(), 1);
}

#[test]
fn selector_without_name_or_with_bad_pattern_is_invalid() {
    let mut s = sel("x", ControlType::Button);
    s.name = None;
    assert!(s.validate().is_err());
    s.name_pattern = Some("(".into());
    assert!(s.validate().is_err());
}

#[test]
fn expectation_is_a_difference_not_a_presence() {
    let before = snap("Pay your bill", vec![el(0, "Continue", ControlType::Button)]);
    let after = snap("Pay your bill", vec![el(0, "Payment summary", ControlType::Text)]);
    let appears = Expectation { appears: vec![sel("Payment summary", ControlType::Text)], ..Default::default() };
    assert!(appears.met(&before, &after));
    assert!(!appears.met(&after, &after), "already present before is not a change");
    let gone = Expectation { disappears: vec![sel("Continue", ControlType::Button)], ..Default::default() };
    assert!(gone.met(&before, &after));
    let window = Expectation { window_changes: true, ..Default::default() };
    assert!(!window.met(&before, &after));
    assert!(window.met(&before, &snap("Paramètres", vec![])));
    assert!(Expectation::default().validate().is_err());
}

#[test]
fn snapshot_json_uses_contract_field_names() {
    let json = serde_json::to_value(snap("w", vec![el(3, "Continue", ControlType::Button)])).unwrap();
    assert_eq!(json["elements"][0]["ref"], 3);
    assert_eq!(json["elements"][0]["rect"], serde_json::json!([0, 0, 10, 10]));
    assert_eq!(json["elements"][0]["filled"], "unknown");
    let unknown: ControlType = serde_json::from_str("\"SplitButton\"").unwrap();
    assert_eq!(unknown, ControlType::Other);
}

#[test]
fn a_typing_expectation_stands_alone_and_is_never_met_by_a_difference() {
    let typing = Expectation { target_filled: true, ..Default::default() };
    assert!(typing.validate().is_ok());
    let mixed = Expectation { window_changes: true, ..typing.clone() };
    assert!(mixed.validate().is_err(), "target_filled is the only field when set");
    let before = snap("Pay your bill", vec![]);
    assert!(!typing.met(&before, &snap("Paramètres", vec![])), "only the watcher, which knows the target, can tell");
    let parsed: Expectation = serde_json::from_str(r#"{"target_filled": true}"#).unwrap();
    assert_eq!(parsed, typing);
}
