use dh_types::PictureHint;

use crate::PortResult;

/// The panel's caption line and picture area: every sentence deskhelper says is also shown (F06),
/// and an off-PC step shows its annotated picture (F21).
pub trait Captions {
    fn show(&mut self, text: &str) -> PortResult<()>;
    fn picture(&mut self, hint: &PictureHint) -> PortResult<()>;
}
