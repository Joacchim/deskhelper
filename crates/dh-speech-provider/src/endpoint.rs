//! Where an utterance starts and ends, from the microphone's loudness.

/// Length of one analysed frame.
const FRAME_MS: u32 = 20;
/// Loudness (RMS of samples in -1..1) above which a frame is speech.
const SPEECH_RMS: f32 = 0.02;
/// Speech frames in a row that start an utterance, so a click is ignored.
const START_FRAMES: u32 = 3;
/// Silence after speech that ends the utterance.
const END_SILENCE_MS: u32 = 800;
/// Longest utterance kept.
const MAX_UTTERANCE_MS: u32 = 30_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    /// Nothing said yet.
    Waiting,
    Speaking,
    /// The utterance ended; its samples are ready.
    Done,
}

/// Fed microphone samples, keeps the utterance from its start to its end.
#[derive(Debug)]
pub struct Endpointer {
    frame_len: usize,
    pending: Vec<f32>,
    /// Frames since the last silence, before the utterance started.
    loud_run: u32,
    /// Frames kept just before the start, so the first syllable is not cut.
    lead: Vec<f32>,
    kept: Vec<f32>,
    silent_ms: u32,
    state: Heard,
}

impl Endpointer {
    pub fn new(rate: u32) -> Self {
        let frame_len = (rate * FRAME_MS / 1000).max(1) as usize;
        Self {
            frame_len,
            pending: Vec::new(),
            loud_run: 0,
            lead: Vec::new(),
            kept: Vec::new(),
            silent_ms: 0,
            state: Heard::Waiting,
        }
    }

    pub fn state(&self) -> Heard {
        self.state
    }

    /// The utterance's samples, once `Done`.
    pub fn take(self) -> Vec<f32> {
        self.kept
    }

    fn frame_ms(&self) -> u32 {
        FRAME_MS
    }

    pub fn feed(&mut self, samples: &[f32]) -> Heard {
        self.pending.extend_from_slice(samples);
        while self.state != Heard::Done && self.pending.len() >= self.frame_len {
            let frame: Vec<f32> = self.pending.drain(..self.frame_len).collect();
            let rms = (frame.iter().map(|s| s * s).sum::<f32>() / frame.len() as f32).sqrt();
            let loud = rms >= SPEECH_RMS;
            match self.state {
                Heard::Waiting => {
                    self.lead.extend_from_slice(&frame);
                    let max_lead = self.frame_len * (START_FRAMES as usize + 5);
                    if self.lead.len() > max_lead {
                        let cut = self.lead.len() - max_lead;
                        self.lead.drain(..cut);
                    }
                    self.loud_run = if loud { self.loud_run + 1 } else { 0 };
                    if self.loud_run >= START_FRAMES {
                        self.kept = std::mem::take(&mut self.lead);
                        self.state = Heard::Speaking;
                    }
                }
                Heard::Speaking => {
                    self.kept.extend_from_slice(&frame);
                    self.silent_ms = if loud { 0 } else { self.silent_ms + self.frame_ms() };
                    let long = self.kept.len() / self.frame_len * FRAME_MS as usize >= MAX_UTTERANCE_MS as usize;
                    if self.silent_ms >= END_SILENCE_MS || long {
                        self.state = Heard::Done;
                    }
                }
                Heard::Done => {}
            }
        }
        self.state
    }
}
