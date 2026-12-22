//! The Redactor: which areas of a window capture are blacked out, and the masking itself
//! (D5, D31). It never decides whether a screenshot is sent.

use dh_types::{ControlType, Element, Image, Rect, Snapshot};

/// What to black out of a window capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Redaction {
    /// The walk could not read every element, so nothing of the window is shown.
    Whole,
    Areas(Vec<Rect>),
}

fn accepts_typing(e: &Element) -> bool {
    e.control_type == ControlType::Edit || e.editable || e.is_password
}

/// The areas to black out. `unmask` is the one area the person allowed for this step; it is
/// never honoured on a password field.
pub fn black_out(snapshot: &Snapshot, unmask: Option<Rect>) -> Redaction {
    if snapshot.unreadable > 0 {
        return Redaction::Whole;
    }
    let areas = snapshot
        .elements
        .iter()
        .filter(|e| accepts_typing(e) && e.rect.has_area())
        .filter(|e| e.is_password || Some(e.rect) != unmask)
        .map(|e| e.rect)
        .collect();
    Redaction::Areas(areas)
}

/// Paints the redaction black on a capture whose `origin` is in screen coordinates.
pub fn mask(image: &Image, redaction: &Redaction) -> Image {
    let mut out = image.clone();
    let rects = match redaction {
        Redaction::Whole => vec![image.rect()],
        Redaction::Areas(r) => r.clone(),
    };
    for r in rects {
        let left = (r.left - image.origin.x).clamp(0, image.width as i32) as u32;
        let right = (r.right - image.origin.x).clamp(0, image.width as i32) as u32;
        let top = (r.top - image.origin.y).clamp(0, image.height as i32) as u32;
        let bottom = (r.bottom - image.origin.y).clamp(0, image.height as i32) as u32;
        for y in top..bottom {
            let row = (y * image.width) as usize * 4;
            for x in left..right {
                let i = row + x as usize * 4;
                if let Some(px) = out.rgba.get_mut(i..i + 4) {
                    px.copy_from_slice(&[0, 0, 0, 255]);
                }
            }
        }
    }
    out
}
