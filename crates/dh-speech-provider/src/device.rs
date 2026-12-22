//! The default microphone and speakers, through cpal.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, StreamConfig};
use dh_ports::{Audio, PortResult};

use crate::{audio_error, decode, Endpointer, Heard, Pcm, Player, Recorder};

fn to_mono(data: &[f32], channels: usize) -> Vec<f32> {
    data.chunks(channels.max(1)).map(|c| c.iter().sum::<f32>() / c.len() as f32).collect()
}

/// Records from the default input device until the utterance ends.
#[derive(Debug, Default)]
pub struct CpalRecorder;

impl Recorder for CpalRecorder {
    fn record(&mut self, timeout: Duration) -> PortResult<Option<Pcm>> {
        let device = cpal::default_host().default_input_device().ok_or_else(|| audio_error("no microphone"))?;
        let supported = device.default_input_config().map_err(audio_error)?;
        let format = supported.sample_format();
        let config: StreamConfig = supported.into();
        let channels = usize::from(config.channels);
        let rate = config.sample_rate.0;
        let (tx, rx) = mpsc::channel::<Vec<f32>>();
        let on_error = |e| tracing::warn!(error = %e, "microphone stream error");
        let stream = match format {
            SampleFormat::F32 => device.build_input_stream(
                &config,
                move |data: &[f32], _: &_| {
                    let _ = tx.send(to_mono(data, channels));
                },
                on_error,
                None,
            ),
            SampleFormat::I16 => device.build_input_stream(
                &config,
                move |data: &[i16], _: &_| {
                    let f: Vec<f32> = data.iter().map(|s| f32::from(*s) / f32::from(i16::MAX)).collect();
                    let _ = tx.send(to_mono(&f, channels));
                },
                on_error,
                None,
            ),
            other => return Err(audio_error(format!("unsupported microphone format {other:?}"))),
        }
        .map_err(audio_error)?;
        stream.play().map_err(audio_error)?;
        let mut endpointer = Endpointer::new(rate);
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            // The timeout bounds the wait for speech to start, never an utterance in progress.
            if left.is_zero() && endpointer.state() == Heard::Waiting {
                return Ok(None);
            }
            match rx.recv_timeout(left.max(Duration::from_millis(50))) {
                Ok(chunk) => {
                    if endpointer.feed(&chunk) == Heard::Done {
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(audio_error("microphone stopped")),
            }
        }
        drop(stream);
        Ok(Some(Pcm { rate, samples: endpointer.take() }))
    }
}

/// Plays on the default output device; `play` returns when the clip ends or `stop` is called
/// from another thread through `stop_handle`.
#[derive(Debug, Default)]
pub struct CpalPlayer {
    stop: Arc<AtomicBool>,
}

impl CpalPlayer {
    pub fn stop_handle(&self) -> Arc<AtomicBool> {
        self.stop.clone()
    }
}

/// Linear resampling, enough for speech.
fn resample(samples: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || samples.is_empty() {
        return samples.to_vec();
    }
    let len = (samples.len() as u64 * u64::from(to) / u64::from(from)) as usize;
    (0..len)
        .map(|i| {
            let pos = i as f64 * f64::from(from) / f64::from(to);
            let j = pos as usize;
            let frac = (pos - j as f64) as f32;
            let a = samples[j.min(samples.len() - 1)];
            let b = samples[(j + 1).min(samples.len() - 1)];
            a + (b - a) * frac
        })
        .collect()
}

impl Player for CpalPlayer {
    fn play(&mut self, audio: &Audio) -> PortResult<()> {
        self.stop.store(false, Ordering::SeqCst);
        let pcm = decode(&audio.bytes)?;
        let device = cpal::default_host().default_output_device().ok_or_else(|| audio_error("no speakers"))?;
        let supported = device.default_output_config().map_err(audio_error)?;
        if supported.sample_format() != SampleFormat::F32 {
            return Err(audio_error(format!("unsupported speaker format {:?}", supported.sample_format())));
        }
        let config: StreamConfig = supported.into();
        let channels = usize::from(config.channels).max(1);
        let samples = Arc::new(resample(&pcm.samples, pcm.rate, config.sample_rate.0));
        let position = Arc::new(AtomicUsize::new(0));
        let (data, pos) = (samples.clone(), position.clone());
        let stream = device
            .build_output_stream(
                &config,
                move |out: &mut [f32], _: &_| {
                    for frame in out.chunks_mut(channels) {
                        let i = pos.fetch_add(1, Ordering::Relaxed);
                        let s = data.get(i).copied().unwrap_or(0.0);
                        frame.iter_mut().for_each(|o| *o = s);
                    }
                },
                |e| tracing::warn!(error = %e, "speaker stream error"),
                None,
            )
            .map_err(audio_error)?;
        stream.play().map_err(audio_error)?;
        while position.load(Ordering::Relaxed) < samples.len() && !self.stop.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    }

    fn stop(&mut self) -> PortResult<()> {
        self.stop.store(true, Ordering::SeqCst);
        Ok(())
    }
}
