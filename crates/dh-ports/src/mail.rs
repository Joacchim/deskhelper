use std::path::PathBuf;

use crate::PortResult;

/// An email for the person to send from their own mail program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    /// Empty when the helper has no address in the profile.
    pub to: Option<String>,
    pub subject: String,
    pub body: String,
    pub attachment: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drafted {
    /// The compose window is open; the person sends it.
    Opened,
    /// No desktop mail program can take a draft.
    NoMailProgram,
}

/// Opens a draft in the person's mail program. It never sends (F13).
pub trait MailDraft {
    fn open(&mut self, draft: &Draft) -> PortResult<Drafted>;
}
