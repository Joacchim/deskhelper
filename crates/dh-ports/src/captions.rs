use crate::PortResult;

/// The panel's caption line: every sentence deskhelper says is also shown (F06).
pub trait Captions {
    fn show(&mut self, text: &str) -> PortResult<()>;
}
