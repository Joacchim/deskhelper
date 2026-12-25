#![allow(clippy::unwrap_used, clippy::expect_used)]

use dh_redact::{black_out, mask, Redaction};
use dh_types::{ControlType, Element, Filled, Image, Point, Rect, Snapshot};

fn el(id: u32, t: ControlType, rect: [i32; 4]) -> Element {
    Element {
        id,
        name: String::new(),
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

fn snap(elements: Vec<Element>, unreadable: u32) -> Snapshot {
    Snapshot {
        taken_at: 0,
        windows_build: 26100,
        window_title: "w".into(),
        process_name: "p".into(),
        process_elevated: false,
        elements,
        unreadable,
    }
}

const EMAIL: [i32; 4] = [10, 10, 50, 20];
const PASSWORD: [i32; 4] = [10, 30, 50, 40];
const COMPOSE: [i32; 4] = [60, 10, 90, 40];

fn page() -> Snapshot {
    let mut password = el(2, ControlType::Pane, PASSWORD);
    password.is_password = true;
    let mut compose = el(3, ControlType::Group, COMPOSE);
    compose.editable = true;
    snap(vec![el(1, ControlType::Edit, EMAIL), password, compose, el(4, ControlType::Button, [0, 50, 20, 60])], 0)
}

#[test]
fn every_area_that_accepts_typing_is_blacked_out_and_nothing_else() {
    assert_eq!(black_out(&page(), None), Redaction::Areas(vec![EMAIL.into(), PASSWORD.into(), COMPOSE.into()]));
}

#[test]
fn an_unreadable_element_blacks_out_the_whole_window() {
    let mut s = page();
    s.unreadable = 1;
    assert_eq!(black_out(&s, None), Redaction::Whole);
}

#[test]
fn the_person_may_unmask_one_area_but_never_a_password() {
    assert_eq!(black_out(&page(), Some(COMPOSE.into())), Redaction::Areas(vec![EMAIL.into(), PASSWORD.into()]));
    assert_eq!(
        black_out(&page(), Some(PASSWORD.into())),
        Redaction::Areas(vec![EMAIL.into(), PASSWORD.into(), COMPOSE.into()])
    );
}

#[test]
fn masking_paints_exactly_the_areas_in_window_coordinates() {
    let white = [255, 255, 255, 255];
    let img = Image::filled(100, 100, Point { x: 5, y: 5 }, white);
    let out = mask(&img, &Redaction::Areas(vec![EMAIL.into()]));
    assert_eq!(out.pixel(5, 5), Some([0, 0, 0, 255]), "screen (10,10) is image (5,5)");
    assert_eq!(out.pixel(44, 14), Some([0, 0, 0, 255]));
    assert_eq!(out.pixel(45, 14), Some(white));
    assert_eq!(out.pixel(4, 5), Some(white));
    let whole = mask(&img, &Redaction::Whole);
    assert!(whole.rgba.chunks(4).all(|p| p == [0, 0, 0, 255]));
}

#[test]
fn areas_outside_the_capture_are_clipped() {
    let img = Image::filled(10, 10, Point { x: 0, y: 0 }, [255; 4]);
    let out = mask(&img, &Redaction::Areas(vec![Rect::from([-5, -5, 3, 3]), Rect::from([50, 50, 60, 60])]));
    assert_eq!(out.pixel(2, 2), Some([0, 0, 0, 255]));
    assert_eq!(out.pixel(3, 3), Some([255; 4]));
}
