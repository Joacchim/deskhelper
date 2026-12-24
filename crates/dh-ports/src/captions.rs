use dh_types::{Button, PictureHint};

use crate::PortResult;

/// The panel's caption line, picture area and buttons: every sentence deskhelper says is also
/// shown (F06), and an off-PC step shows its annotated picture (F21).
pub trait Captions {
    fn show(&mut self, text: &str) -> PortResult<()>;
    fn picture(&mut self, hint: &PictureHint) -> PortResult<()>;
    /// A longer text for the person to read, shown and not spoken, such as the helper summary (D45).
    fn document(&mut self, text: &str) -> PortResult<()>;
    /// Shows these buttons, each with its label, in place of the step buttons, until the next call;
    /// an empty list brings the step buttons back.
    fn offer(&mut self, buttons: &[(Button, String)]) -> PortResult<()>;
    /// Closes the panel; the help button stays.
    fn close(&mut self) -> PortResult<()>;
}
