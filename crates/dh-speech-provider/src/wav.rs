use std::io::Cursor;

use dh_ports::PortResult;

use crate::audio_error;

/// Mono samples in -1..1.
#[derive(Debug, Clone, PartialEq)]
pub struct Pcm {
    pub rate: u32,
    pub samples: Vec<f32>,
}

/// 16-bit mono WAV, the format every transcription route accepts.
pub fn encode(pcm: &Pcm) -> PortResult<Vec<u8>> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: pcm.rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut out = Cursor::new(Vec::new());
    let mut writer = hound::WavWriter::new(&mut out, spec).map_err(audio_error)?;
    for s in &pcm.samples {
        writer.write_sample((s.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16).map_err(audio_error)?;
    }
    writer.finalize().map_err(audio_error)?;
    Ok(out.into_inner())
}

/// A WAV file as mono samples; several channels are averaged.
pub fn decode(bytes: &[u8]) -> PortResult<Pcm> {
    let mut reader = hound::WavReader::new(Cursor::new(bytes)).map_err(audio_error)?;
    let spec = reader.spec();
    let channels = usize::from(spec.channels.max(1));
    let interleaved: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().collect::<Result<_, _>>().map_err(audio_error)?,
        hound::SampleFormat::Int => {
            let scale = (1_i64 << (spec.bits_per_sample.clamp(1, 32) - 1)) as f32;
            reader
                .samples::<i32>()
                .map(|s| s.map(|v| v as f32 / scale))
                .collect::<Result<_, _>>()
                .map_err(audio_error)?
        }
    };
    let samples = interleaved.chunks(channels).map(|c| c.iter().sum::<f32>() / c.len() as f32).collect();
    Ok(Pcm { rate: spec.sample_rate, samples })
}
