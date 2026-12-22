use dh_types::{Element, Image, InstallFacts, InstallTarget, Point, Rect, Snapshot};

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

/// A capture of the foreground window, before redaction.
pub trait ScreenCapture {
    fn capture_foreground(&self) -> PortResult<Image>;
}

/// Checks on the installer the person downloaded, for the program a plan step names (D26).
pub trait InstallInspector {
    fn inspect(&self, target: &InstallTarget) -> PortResult<InstallFacts>;
}
