//! The Model Gateway: the one door to the model (F26). Builds requests with page text marked
//! as data (D10), parses replies strictly, and tests assigned models (D18). It holds no session logic.

mod error;
mod gateway;
mod http;
mod presets;
mod render;
mod tests_roles;

pub use error::Error;
pub use gateway::{Gateway, GoalTurn, StepRequest, Turn};
pub use http::{chat_body, HttpTransport};
pub use presets::{presets, BLADE_BASE_URL};
pub use render::{data_block, png_bytes};
pub use tests_roles::{role_tests, RoleTestOutcome};
