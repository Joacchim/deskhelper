#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Duration;

use dh_ports::fakes::ScriptedModel;
use dh_ports::{PortResult, SpeechIn};
use dh_speech_provider::{decode, encode, Endpointer, Heard, Pcm, ProviderSpeechIn, Recorder};

const RATE: u32 = 16_000;

fn tone(ms: u32) -> Vec<f32> {
    (0..RATE * ms / 1000).map(|i| 0.3 * (i as f32 * 0.07).sin()).collect()
}

fn silence(ms: u32) -> Vec<f32> {
    vec![0.0; (RATE * ms / 1000) as usize]
}

#[test]
fn an_utterance_ends_after_800_ms_of_silence() {
    let mut e = Endpointer::new(RATE);
    assert_eq!(e.feed(&silence(500)), Heard::Waiting);
    assert_eq!(e.feed(&tone(600)), Heard::Speaking);
    assert_eq!(e.feed(&silence(700)), Heard::Speaking);
    assert_eq!(e.feed(&silence(200)), Heard::Done);
    let kept = e.take().len() as u32 * 1000 / RATE;
    assert!((1_300..=1_600).contains(&kept), "kept {kept} ms: the tone, a short lead and the closing silence");
}

#[test]
fn a_click_does_not_start_an_utterance() {
    let mut e = Endpointer::new(RATE);
    assert_eq!(e.feed(&tone(40)), Heard::Waiting);
    assert_eq!(e.feed(&silence(1_000)), Heard::Waiting);
}

#[test]
fn wav_round_trips_mono_samples() {
    let pcm = Pcm { rate: RATE, samples: tone(100) };
    let back = decode(&encode(&pcm).unwrap()).unwrap();
    assert_eq!(back.rate, RATE);
    assert_eq!(back.samples.len(), pcm.samples.len());
    assert!(back.samples.iter().zip(&pcm.samples).all(|(a, b)| (a - b).abs() < 1e-3));
}

struct Canned(Option<Pcm>);
impl Recorder for Canned {
    fn record(&mut self, _: Duration) -> PortResult<Option<Pcm>> {
        Ok(self.0.take())
    }
}

#[test]
fn listening_transcribes_the_utterance_and_silence_is_none() {
    let model = ScriptedModel { transcript: Some("  Je veux payer ma facture. ".into()), ..ScriptedModel::default() };
    let mut mic = ProviderSpeechIn {
        transport: &model,
        model: "whisper-1".into(),
        recorder: Canned(Some(Pcm { rate: RATE, samples: tone(500) })),
    };
    assert_eq!(mic.listen(Duration::from_secs(8)).unwrap().as_deref(), Some("Je veux payer ma facture."));
    assert_eq!(mic.listen(Duration::from_secs(8)).unwrap(), None);
}
