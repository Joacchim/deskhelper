use dh_ports::Hit;
use dh_types::{ControlType, Element, Expectation, Filled, Selector, Snapshot};

/// Below this width, a missing target may sit in a collapsed layout.
const NARROW_WINDOW_PX: i32 = 1000;

/// What the person can do to bring a hidden target into view (F20).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevealHint {
    BringForward,
    Scroll,
    OpenMenu,
    Widen,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    NotFound,
    Ambiguous(usize),
    WrongType {
        expected: ControlType,
        found: ControlType,
    },
    Disabled,
    /// A typing step whose target accepts no typing (D46).
    NotEditable,
    /// A typing step whose field is already filled: the step cannot be tested (D15, D46).
    AlreadyFilled,
}

/// A selector looked up in a snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolved<'a> {
    Target(&'a Element),
    /// Matches exist but none is on screen.
    OffScreen,
    WrongWindow,
    Missing,
    Ambiguous(usize),
}

/// Finds the one element a selector names (D14). An `automation_id` match narrows the
/// candidates, then elements on screen are preferred; several left is ambiguous.
pub fn resolve<'a>(selector: &Selector, snapshot: &'a Snapshot) -> Resolved<'a> {
    if !selector.matches_window(snapshot) {
        return Resolved::WrongWindow;
    }
    let mut found = selector.find(snapshot);
    if found.is_empty() {
        return Resolved::Missing;
    }
    if let Some(id) = &selector.automation_id {
        let by_id: Vec<_> = found.iter().copied().filter(|e| e.automation_id.as_ref() == Some(id)).collect();
        if !by_id.is_empty() {
            found = by_id;
        }
    }
    let visible: Vec<_> = found.iter().copied().filter(|e| e.on_screen()).collect();
    match visible.as_slice() {
        [] => Resolved::OffScreen,
        [one] => Resolved::Target(one),
        many => Resolved::Ambiguous(many.len()),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Before {
    /// The target, ready for the box; `probe` says a hit-test at its centre is still needed.
    Valid {
        target: Element,
        needs_probe: bool,
    },
    Hidden(RevealHint),
    Refused(Refusal),
}

fn is_menu_button(e: &Element) -> bool {
    let name = e.name.to_lowercase();
    e.control_type == ControlType::Button
        && e.on_screen()
        && (name.contains('☰') || name.contains("menu") || name.contains("navigation") || name.contains("plus d"))
}

/// Whether the target named by `selector` can be pointed at now (F19, F20).
/// `hit` is the hit-test at the target's centre, taken with this snapshot or `None`.
pub fn before_check(selector: &Selector, snapshot: &Snapshot, hit: Option<&Hit>) -> Before {
    let target = match resolve(selector, snapshot) {
        Resolved::Target(t) => t,
        Resolved::WrongWindow => return Before::Hidden(RevealHint::BringForward),
        Resolved::OffScreen => return Before::Hidden(RevealHint::Scroll),
        Resolved::Ambiguous(n) => return Before::Refused(Refusal::Ambiguous(n)),
        Resolved::Missing => {
            if snapshot.elements.iter().any(is_menu_button) {
                return Before::Hidden(RevealHint::OpenMenu);
            }
            if snapshot.window_rect().is_some_and(|r| r.width() < NARROW_WINDOW_PX) {
                return Before::Hidden(RevealHint::Widen);
            }
            return Before::Refused(Refusal::NotFound);
        }
    };
    if target.control_type != selector.control_type {
        return Before::Refused(Refusal::WrongType { expected: selector.control_type, found: target.control_type });
    }
    if !target.enabled {
        return Before::Refused(Refusal::Disabled);
    }
    match hit {
        None => Before::Valid { target: target.clone(), needs_probe: true },
        Some(h) if wins(target, &snapshot.window_title, h) => {
            Before::Valid { target: target.clone(), needs_probe: false }
        }
        Some(_) => Before::Hidden(RevealHint::BringForward),
    }
}

/// Why a typing step cannot point at `target`, if it cannot (D46).
pub fn typing_refusal(expect: &Expectation, target: &Element) -> Option<Refusal> {
    match expect.target_filled {
        false => None,
        true if !target.editable => Some(Refusal::NotEditable),
        true if target.filled == Filled::True => Some(Refusal::AlreadyFilled),
        true => None,
    }
}

fn wins(target: &Element, window_title: &str, hit: &Hit) -> bool {
    hit.window_title == window_title && target.rect.contains(&hit.element.rect)
}

/// The box shows only while the target wins the hit-test at its centre (D20).
pub fn box_visible(target: &Element, window_title: &str, hit: Option<&Hit>) -> bool {
    hit.is_some_and(|h| wins(target, window_title, h))
}
