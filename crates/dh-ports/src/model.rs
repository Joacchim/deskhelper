use std::time::Duration;

use crate::PortResult;

/// A key. It has no `Debug` or `Display`, so it cannot reach a log by accident.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }
    pub fn expose(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatRole {
    System,
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    Text(String),
    /// A PNG image.
    Png(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessage {
    pub role: ChatRole,
    pub parts: Vec<Part>,
}

impl ChatMessage {
    pub fn text(role: ChatRole, text: impl Into<String>) -> Self {
        Self { role, parts: vec![Part::Text(text.into())] }
    }
}

/// One chat request. `kind` names the request for diagnostics and fakes; it is not sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatRequest {
    pub kind: &'static str,
    pub model: String,
    pub messages: Vec<ChatMessage>,
    /// Ask the provider for a JSON object reply.
    pub json: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatReply {
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Audio {
    /// E.g. `audio/wav`.
    pub mime: String,
    pub bytes: Vec<u8>,
}

/// The provider's OpenAI-compatible routes.
pub trait ModelTransport {
    fn chat(&self, request: &ChatRequest) -> PortResult<ChatReply>;
    fn transcribe(&self, model: &str, audio: &Audio) -> PortResult<String>;
    fn speech(&self, model: &str, text: &str) -> PortResult<Audio>;
}

/// Provider keys (D17).
pub trait KeyStore {
    fn get(&self, provider: &str) -> PortResult<Option<Secret>>;
    fn set(&mut self, provider: &str, key: Secret) -> PortResult<()>;
    fn delete(&mut self, provider: &str) -> PortResult<()>;
}

pub trait SpeechOut {
    fn speak(&mut self, text: &str) -> PortResult<()>;
    fn stop(&mut self) -> PortResult<()>;
}

pub trait SpeechIn {
    /// What the person said within `timeout`, or `None` when they said nothing.
    fn listen(&mut self, timeout: Duration) -> PortResult<Option<String>>;
}
