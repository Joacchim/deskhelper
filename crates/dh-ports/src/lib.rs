//! Traits for every capability outside the core, and their test fakes (feature `fakes`).
//! Holds no decision: adapters implement these, core crates call them.

mod captions;
mod clock;
mod error;
#[cfg(feature = "fakes")]
pub mod fakes;
mod mail;
mod model;
mod screen;
mod system;
mod update;

pub use captions::Captions;
pub use clock::{Clock, SystemClock};
pub use error::PortError;
pub use mail::{Draft, Drafted, MailDraft};
pub use model::{
    Audio, ChatMessage, ChatReply, ChatRequest, ChatRole, KeyStore, ModelTransport, Part, Secret, SpeechIn, SpeechOut,
};
pub use screen::{BoxDrawer, Hit, InstallInspector, ScreenCapture, ScreenReader};
pub use system::{Cert, FileTrust, ProgramControl, RootCert, SessionId, Signer, Thumbprint, TrustStore};
pub use update::{Asset, FeedRelease, UpdateFeed};

pub type PortResult<T> = Result<T, PortError>;
