//! Speaking and listening through the active provider's speech and transcription models (D9).

#[cfg(feature = "device")]
mod device;
mod endpoint;
mod wav;

use std::time::Duration;

use dh_ports::{Audio, ModelTransport, PortError, PortResult, SpeechIn, SpeechOut};

#[cfg(feature = "device")]
pub use device::{CpalPlayer, CpalRecorder};
pub use endpoint::{Endpointer, Heard};
pub use wav::{decode, encode, Pcm};

/// Records one utterance from the microphone.
pub trait Recorder {
    /// The person's utterance, or `None` when they said nothing within `timeout`.
    fn record(&mut self, timeout: Duration) -> PortResult<Option<Pcm>>;
}

/// Plays audio on the speakers.
pub trait Player {
    fn play(&mut self, audio: &Audio) -> PortResult<()>;
    fn stop(&mut self) -> PortResult<()>;
}

pub struct ProviderSpeechIn<'a, R> {
    pub transport: &'a dyn ModelTransport,
    pub model: String,
    pub recorder: R,
}

impl<R: Recorder> SpeechIn for ProviderSpeechIn<'_, R> {
    fn listen(&mut self, timeout: Duration) -> PortResult<Option<String>> {
        let Some(pcm) = self.recorder.record(timeout)? else { return Ok(None) };
        let audio = Audio { mime: "audio/wav".into(), bytes: encode(&pcm)? };
        let text = self.transport.transcribe(&self.model, &audio)?;
        let text = text.trim();
        Ok((!text.is_empty()).then(|| text.to_string()))
    }
}

pub struct ProviderSpeechOut<'a, P> {
    pub transport: &'a dyn ModelTransport,
    pub model: String,
    pub player: P,
}

impl<P: Player> SpeechOut for ProviderSpeechOut<'_, P> {
    fn speak(&mut self, text: &str) -> PortResult<()> {
        let audio = self.transport.speech(&self.model, text)?;
        self.player.play(&audio)
    }
    fn stop(&mut self) -> PortResult<()> {
        self.player.stop()
    }
}

pub(crate) fn audio_error(message: impl std::fmt::Display) -> PortError {
    PortError::new("Speech", false, message.to_string())
}
