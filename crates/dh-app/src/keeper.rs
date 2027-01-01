//! Keeping the help button on screen: where its circle sits in its window, when deskhelper
//! looks at the screen to see it drawn, and how a screen pixel reads as drawn.
//!
//! A button window created at sign-in is sometimes never shown, though its page draws; a
//! window created later in the same process is. Nothing tells deskhelper, so it looks.

use std::time::{Duration, Instant};

/// The help button's fill and its hover fill: `--warm` and `--warm-dark` in the panel's style.
const FILLS: [[u8; 3]; 2] = [[0xc2, 0x50, 0x1f], [0x8f, 0x36, 0x10]];
/// How far each channel may drift from a fill, for the stream's and the scaler's rounding.
const TOLERANCE: u8 = 40;
/// How far below the circle's top deskhelper reads, in page pixels: inside the 6 px border,
/// above the label.
const SAMPLE_DEPTH: f64 = 14.0;

/// When deskhelper looks after start, after a screen change and after recreating the window.
const AFTER_START: [Duration; 3] = [Duration::from_secs(10), Duration::from_secs(60), Duration::from_secs(300)];
const AFTER_CHANGE: Duration = Duration::from_secs(3);
const AFTER_RECREATE: Duration = Duration::from_secs(10);
/// Recreations in a row before deskhelper stops until the next screen change: a window
/// covering the button reads as not drawn too.
const MAX_RECREATES: u32 = 3;

/// The circle inside a window of `width` by `height` physical pixels: its left, top and
/// diameter, centred as the page's style centres it.
pub fn circle(width: u32, height: u32, scale: f64, page_diameter: f64) -> (i32, i32, i32) {
    let diameter = (page_diameter * scale).round() as i32;
    ((width as i32 - diameter) / 2, (height as i32 - diameter) / 2, diameter)
}

/// The screen point deskhelper reads, for a window whose top left is at (`x`, `y`).
pub fn sample_point(x: i32, y: i32, width: u32, height: u32, scale: f64, page_diameter: f64) -> (i32, i32) {
    let (_, top, _) = circle(width, height, scale, page_diameter);
    (x + width as i32 / 2, y + top + (SAMPLE_DEPTH * scale).round() as i32)
}

/// Whether a screen pixel shows the button's fill.
pub fn is_drawn(pixel: [u8; 3]) -> bool {
    FILLS.iter().any(|fill| fill.iter().zip(pixel).all(|(&f, p)| f.abs_diff(p) <= TOLERANCE))
}

/// The looks still due.
pub struct Checks {
    due: Vec<Instant>,
    recreates: u32,
}

impl Checks {
    pub fn at_start(now: Instant) -> Self {
        Checks { due: AFTER_START.iter().map(|&after| now + after).collect(), recreates: 0 }
    }

    pub fn screen_changed(&mut self, now: Instant) {
        self.recreates = 0;
        self.due.push(now + AFTER_CHANGE);
    }

    pub fn next(&self) -> Option<Instant> {
        self.due.iter().min().copied()
    }

    /// Drops the looks due by `now`; true if there were any.
    pub fn take_due(&mut self, now: Instant) -> bool {
        let before = self.due.len();
        self.due.retain(|&at| at > now);
        self.due.len() < before
    }

    /// The button read as not drawn: true if deskhelper should recreate its window, in which
    /// case one more look is due.
    pub fn failed(&mut self, now: Instant) -> bool {
        if self.recreates >= MAX_RECREATES {
            return false;
        }
        self.recreates += 1;
        self.due.push(now + AFTER_RECREATE);
        true
    }

    /// The button read as drawn.
    pub fn passed(&mut self) {
        self.recreates = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_fills_read_as_drawn_within_tolerance() {
        assert!(is_drawn([0xc2, 0x50, 0x1f]));
        assert!(is_drawn([0x8f, 0x36, 0x10]));
        assert!(is_drawn([0xc2 + 30, 0x50 - 30, 0x1f + 30]));
        assert!(is_drawn([0xc2 + 40, 0x50, 0x1f]));
    }

    #[test]
    fn what_a_missing_button_shows_reads_as_not_drawn() {
        // Black window, the old title bar, the paper border, the desktop, a white label.
        for pixel in [[0, 0, 0], [0xd9, 0xe4, 0xf1], [0xff, 0xf4, 0xe4], [0x1f, 0x1f, 0x1f], [0xff, 0xff, 0xff]] {
            assert!(!is_drawn(pixel), "{pixel:?}");
        }
        assert!(!is_drawn([0xc2 + 41, 0x50, 0x1f]));
    }

    #[test]
    fn the_circle_is_centred_and_scaled() {
        // The VM at 175 %: a 232 by 210 window around a 168 px circle.
        assert_eq!(circle(232, 210, 1.75, 96.0), (32, 21, 168));
        assert_eq!(circle(120, 120, 1.0, 96.0), (12, 12, 96));
    }

    #[test]
    fn the_sample_sits_in_the_fill_above_the_label() {
        assert_eq!(sample_point(1000, 500, 232, 210, 1.75, 96.0), (1000 + 116, 500 + 21 + 25));
        assert_eq!(sample_point(0, 0, 120, 120, 1.0, 96.0), (60, 12 + 14));
    }

    #[test]
    fn looks_follow_start_then_stop() {
        let t = Instant::now();
        let mut checks = Checks::at_start(t);
        assert_eq!(checks.next(), Some(t + Duration::from_secs(10)));
        assert!(!checks.take_due(t + Duration::from_secs(9)));
        assert!(checks.take_due(t + Duration::from_secs(10)));
        assert_eq!(checks.next(), Some(t + Duration::from_secs(60)));
        assert!(checks.take_due(t + Duration::from_secs(300)));
        assert_eq!(checks.next(), None);
    }

    #[test]
    fn recreations_stop_after_three_in_a_row_until_the_screen_changes() {
        let t = Instant::now();
        let mut checks = Checks { due: Vec::new(), recreates: 0 };
        for _ in 0..3 {
            assert!(checks.failed(t));
        }
        assert_eq!(checks.due.len(), 3);
        assert!(!checks.failed(t));
        assert_eq!(checks.due.len(), 3);
        checks.screen_changed(t);
        assert_eq!(checks.next(), Some(t + Duration::from_secs(3)));
        assert!(checks.failed(t));
    }

    #[test]
    fn a_drawn_button_resets_the_count() {
        let t = Instant::now();
        let mut checks = Checks { due: Vec::new(), recreates: 0 };
        for _ in 0..3 {
            assert!(checks.failed(t));
        }
        checks.passed();
        assert!(checks.failed(t));
    }
}
