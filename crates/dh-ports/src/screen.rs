use dh_types::{Element, Point, Rect, Snapshot};

use crate::PortResult;

/// The element under a point, and the title of the window it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub element: Element,
    pub window_title: String,
}

/// The Observer's reading of the screen.
pub trait ScreenReader {
    /// The foreground window's tree, deskhelper's own windows excluded.
    fn snapshot(&self) -> PortResult<Snapshot>;
    /// The innermost element at `point`, in whichever window is on top there.
    fn element_at(&self, point: Point) -> PortResult<Option<Hit>>;
}

/// The Overlay's target box.
pub trait BoxDrawer {
    fn show(&mut self, rect: Rect, label: &str) -> PortResult<()>;
    fn hide(&mut self) -> PortResult<()>;
}
