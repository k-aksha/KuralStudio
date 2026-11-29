use std::fs::File;
use std::path::{Path, PathBuf};

use hound::{SampleFormat, WavReader, WavSpec, WavWriter};
use rubato::{
    Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType, WindowFunction,
};
use symphonia::core::audio::AudioBufferRef;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::error::AppError;

pub const TARGET_RATE: u32 = 24_000;
const SILENCE_ABS: f32 = 0.0056;
const PAD_SAMPLES: usize = 1_200;
const PEAK_TARGET: f32 = 0.891;
const MIN_DURATION_SEC: f64 = 1.5;
const WARN_SHORT_SEC: f64 = 5.0;
const WARN_LONG_SEC: f64 = 12.0;
const SILENT_RMS_DB: f64 = -50.0;
const GAP_SAMPLES: usize = 6_000;
const FADE_SAMPLES: usize = 240;

#[derive(Debug, Clone, PartialEq)]
pub struct AudioValidationResult {
    pub is_valid: bool,
    pub duration_sec: f64,
    pub peak_amplitude: f32,
    pub rms_db: f64,
    pub warnings: Vec<String>,
}

struct AnalyzedAudio {
    samples: Vec<f32>,
    duration_sec: f64,
    peak_amplitude: f32,
    rms_db: f64,
    warnings: Vec<String>,
    rejection: Option<String>,
}

pub fn preview_validate(path: &Path) -> Result<AudioValidationResult, AppError> {
    let analyzed = analyze(path)?;
    Ok(validation_from(&analyzed))
}

pub fn prepare_voice_file(source: &Path, dest: &Path) -> Result<AudioValidationResult, AppError> {
    let analyzed = analyze(source)?;
    if let Some(reason) = analyzed.rejection.clone() {
        return Err(AppError::InvalidAudio(reason));
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temp = temp_beside(dest);
    write_wav(&temp, &analyzed.samples)?;
    std::fs::rename(&temp, dest).map_err(|_| AppError::io("Could not save the voice clip."))?;
    Ok(validation_from(&analyzed))
}

#[derive(Debug, Clone)]
pub enum StitchPiece {
    Wav(PathBuf),
    Silence { samples: usize },
}

pub fn stitch_wav_files(chunks: &[PathBuf], dest: &Path) -> Result<f64, AppError> {
    let mut pieces = Vec::new();
    for (index, chunk) in chunks.iter().enumerate() {
        if index > 0 {
            pieces.push(StitchPiece::Silence {
                samples: GAP_SAMPLES,
            });
        }
        pieces.push(StitchPiece::Wav(chunk.clone()));
    }
    stitch_pieces(&pieces, dest)
}

pub fn silence_samples_for_ms(millis: u32) -> usize {
    ((u64::from(TARGET_RATE) * u64::from(millis)) / 1000) as usize
}

pub fn stitch_pieces(pieces: &[StitchPiece], dest: &Path) -> Result<f64, AppError> {
    if pieces.is_empty() || !pieces.iter().any(|piece| matches!(piece, StitchPiece::Wav(_))) {
        return Err(AppError::io("There was no speech to join together."));
    }
    let mut joined = Vec::new();
    for piece in pieces {
        match piece {
            StitchPiece::Silence { samples } => {
                joined.extend(std::iter::repeat(0.0).take(*samples));
            }
            StitchPiece::Wav(path) => {
                let mut samples = read_wav_mono(path)?;
                apply_edge_fades(&mut samples);
                joined.extend(samples);
            }
        }
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temp = temp_beside(dest);
    write_wav(&temp, &joined)?;
    std::fs::rename(&temp, dest).map_err(|_| AppError::io("Could not save the generated speech."))?;
    Ok(joined.len() as f64 / f64::from(TARGET_RATE))
}

fn analyze(path: &Path) -> Result<AnalyzedAudio, AppError> {
    let (mut samples, sample_rate) = decode_mono(path)?;
    if sample_rate != TARGET_RATE {
        samples = resample(&samples, sample_rate)?;
    }
    samples = trim_silence(&samples);
    let duration_sec = samples.len() as f64 / f64::from(TARGET_RATE);
    let raw_peak = peak(&samples);
    let mut warnings = Vec::new();
    if raw_peak >= 0.99 {
        warnings.push("This clip is clipping.".to_string());
    }
    if raw_peak > 0.01 {
        let gain = PEAK_TARGET / raw_peak;
        for sample in &mut samples {
            *sample *= gain;
        }
    }
    let peak_amplitude = peak(&samples);
    let rms_db = rms_db(&samples);
    let mut rejection = None;
    if duration_sec < MIN_DURATION_SEC {
        rejection = Some("This clip is shorter than 1.5 seconds.".to_string());
    } else if rms_db < SILENT_RMS_DB {
        rejection = Some("This clip is silent.".to_string());
    }
    if duration_sec < WARN_SHORT_SEC {
        warnings.push("Clip is shorter than the recommended 5 seconds.".to_string());
    } else if duration_sec > WARN_LONG_SEC {
        warnings.push("Clip is longer than the recommended 12 seconds.".to_string());
    }
    Ok(AnalyzedAudio {
        samples,
        duration_sec,
        peak_amplitude,
        rms_db,
        warnings,
        rejection,
    })
}

fn validation_from(analyzed: &AnalyzedAudio) -> AudioValidationResult {
    let mut warnings = analyzed.warnings.clone();
    if let Some(reason) = &analyzed.rejection {
        warnings.insert(0, reason.clone());
    }
    AudioValidationResult {
        is_valid: analyzed.rejection.is_none(),
        duration_sec: analyzed.duration_sec,
        peak_amplitude: analyzed.peak_amplitude,
        rms_db: analyzed.rms_db,
        warnings,
    }
}

fn decode_mono(path: &Path) -> Result<(Vec<f32>, u32), AppError> {
    let file = File::open(path).map_err(|_| AppError::io("Could not open the audio file."))?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|ext| ext.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            stream,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|_| AppError::InvalidAudio("This audio file could not be read.".into()))?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|track| track.codec_params.sample_rate.is_some())
        .ok_or_else(|| AppError::InvalidAudio("This file has no audio track.".into()))?;
    let track_id = track.id;
    let sample_rate = track.codec_params.sample_rate.unwrap_or(TARGET_RATE);
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|_| AppError::InvalidAudio("This audio format is not supported.".into()))?;

    let mut mono = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(SymphoniaError::IoError(error))
                if error.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(SymphoniaError::ResetRequired) => break,
            Err(_) => break,
        };
        if packet.track_id() != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(decoded) => append_mono(&decoded, &mut mono),
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(_) => break,
        }
    }
    if mono.is_empty() {
        return Err(AppError::InvalidAudio(
            "This audio file has no samples.".into(),
        ));
    }
    Ok((mono, sample_rate))
}

fn append_mono(decoded: &AudioBufferRef<'_>, out: &mut Vec<f32>) {
    match decoded {
        AudioBufferRef::F32(buf) => mix(buf.planes().planes(), out, |sample| sample),
        AudioBufferRef::F64(buf) => mix(buf.planes().planes(), out, |sample| sample as f32),
        AudioBufferRef::S16(buf) => mix(buf.planes().planes(), out, |sample| {
            f32::from(sample) / 32768.0
        }),
        AudioBufferRef::S32(buf) => mix(buf.planes().planes(), out, |sample| {
            sample as f32 / 2_147_483_648.0
        }),
        AudioBufferRef::S8(buf) => mix(buf.planes().planes(), out, |sample| f32::from(sample) / 128.0),
        AudioBufferRef::U8(buf) => mix(buf.planes().planes(), out, |sample| {
            (f32::from(sample) - 128.0) / 128.0
        }),
        AudioBufferRef::U16(buf) => mix(buf.planes().planes(), out, |sample| {
            (f32::from(sample) - 32768.0) / 32768.0
        }),
        AudioBufferRef::S24(buf) => mix(buf.planes().planes(), out, |sample| {
            sample.inner() as f32 / 8_388_608.0
        }),
        AudioBufferRef::U24(buf) => mix(buf.planes().planes(), out, |sample| {
            (sample.inner() as f32 - 8_388_608.0) / 8_388_608.0
        }),
        AudioBufferRef::U32(buf) => mix(buf.planes().planes(), out, |sample| {
            (sample as f32 - 2_147_483_648.0) / 2_147_483_648.0
        }),
    }
}

fn mix<S, F>(planes: &[&[S]], out: &mut Vec<f32>, convert: F)
where
    S: Copy,
    F: Fn(S) -> f32,
{
    if planes.is_empty() || planes[0].is_empty() {
        return;
    }
    let frames = planes[0].len();
    let channels = planes.len() as f32;
    for frame in 0..frames {
        let mut sum = 0.0;
        for plane in planes {
            sum += convert(plane[frame]);
        }
        out.push(sum / channels);
    }
}

fn resample(samples: &[f32], source_rate: u32) -> Result<Vec<f32>, AppError> {
    let params = SincInterpolationParameters {
        sinc_len: 256,
        f_cutoff: 0.95,
        oversampling_factor: 128,
        interpolation: SincInterpolationType::Linear,
        window: WindowFunction::BlackmanHarris2,
    };
    let chunk_size = 1024;
    let ratio = f64::from(TARGET_RATE) / f64::from(source_rate);
    let mut resampler = SincFixedIn::<f32>::new(ratio, 2.0, params, chunk_size, 1)
        .map_err(|_| AppError::io("Could not resample this clip."))?;
    let mut output = Vec::new();
    let mut offset = 0;
    while offset + chunk_size <= samples.len() {
        let input = vec![samples[offset..offset + chunk_size].to_vec()];
        let processed = resampler
            .process(&input, None)
            .map_err(|_| AppError::io("Could not resample this clip."))?;
        output.extend_from_slice(&processed[0]);
        offset += chunk_size;
    }
    let tail = samples[offset..].to_vec();
    if !tail.is_empty() {
        let input = vec![tail];
        let processed = resampler
            .process_partial(Some(input.as_slice()), None)
            .map_err(|_| AppError::io("Could not resample this clip."))?;
        output.extend_from_slice(&processed[0]);
    }
    let flushed = resampler
        .process_partial(None::<&[Vec<f32>]>, None)
        .map_err(|_| AppError::io("Could not resample this clip."))?;
    output.extend_from_slice(&flushed[0]);
    Ok(output)
}

fn trim_silence(samples: &[f32]) -> Vec<f32> {
    let Some(start) = samples.iter().position(|sample| sample.abs() >= SILENCE_ABS) else {
        return Vec::new();
    };
    let end = samples
        .iter()
        .rposition(|sample| sample.abs() >= SILENCE_ABS)
        .unwrap_or(start);
    let from = start.saturating_sub(PAD_SAMPLES);
    let to = (end + 1 + PAD_SAMPLES).min(samples.len());
    samples[from..to].to_vec()
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().map(|sample| sample.abs()).fold(0.0, f32::max)
}

fn rms_db(samples: &[f32]) -> f64 {
    if samples.is_empty() {
        return -120.0;
    }
    let mean_square = samples
        .iter()
        .map(|sample| f64::from(*sample) * f64::from(*sample))
        .sum::<f64>()
        / samples.len() as f64;
    20.0 * mean_square.max(1e-12).log10()
}

fn apply_edge_fades(samples: &mut [f32]) {
    let fade = FADE_SAMPLES.min(samples.len() / 2);
    for index in 0..fade {
        let gain = index as f32 / fade as f32;
        samples[index] *= gain;
        samples[samples.len() - 1 - index] *= gain;
    }
}

fn write_wav(path: &Path, samples: &[f32]) -> Result<(), AppError> {
    let spec = WavSpec {
        channels: 1,
        sample_rate: TARGET_RATE,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let mut writer = WavWriter::create(path, spec)
        .map_err(|_| AppError::io("Could not write the audio file."))?;
    for sample in samples {
        let clamped = sample.clamp(-1.0, 1.0);
        let integer = (clamped * 32_767.0).round() as i16;
        writer
            .write_sample(integer)
            .map_err(|_| AppError::io("Could not write the audio file."))?;
    }
    writer
        .finalize()
        .map_err(|_| AppError::io("Could not write the audio file."))?;
    Ok(())
}

fn read_wav_mono(path: &Path) -> Result<Vec<f32>, AppError> {
    let mut reader =
        WavReader::open(path).map_err(|_| AppError::io("Could not read a speech chunk."))?;
    let spec = reader.spec();
    if spec.channels != 1 || spec.sample_rate != TARGET_RATE {
        return Err(AppError::io("A speech chunk was not 24 kHz mono audio."));
    }
    let samples = reader
        .samples::<i16>()
        .map(|sample| sample.map(|value| value as f32 / 32_768.0))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::io("Could not read a speech chunk."))?;
    Ok(samples)
}

fn temp_beside(dest: &Path) -> PathBuf {
    let mut name = dest
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_default();
    name.push(".tmp");
    dest.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kuralstudio-audio-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_tone(path: &Path, rate: u32, channels: u16, seconds: f64, amplitude: f32) {
        let spec = WavSpec {
            channels,
            sample_rate: rate,
            bits_per_sample: 16,
            sample_format: SampleFormat::Int,
        };
        let mut writer = WavWriter::create(path, spec).unwrap();
        let frames = (seconds * f64::from(rate)) as usize;
        for frame in 0..frames {
            let time = frame as f32 / rate as f32;
            let sample = (time * 440.0 * std::f32::consts::TAU).sin() * amplitude;
            let integer = (sample * 32_767.0) as i16;
            for _ in 0..channels {
                writer.write_sample(integer).unwrap();
            }
        }
        writer.finalize().unwrap();
    }

    #[test]
    fn stereo_44100_becomes_24000_mono_16bit() {
        let dir = temp_dir();
        let source = dir.join("stereo.wav");
        let dest = dir.join("voice.wav");
        write_tone(&source, 44_100, 2, 2.0, 0.4);
        let result = prepare_voice_file(&source, &dest).unwrap();
        assert!(result.is_valid);
        assert!(result.duration_sec > 1.5);
        let reader = WavReader::open(&dest).unwrap();
        let spec = reader.spec();
        assert_eq!(spec.sample_rate, 24_000);
        assert_eq!(spec.channels, 1);
        assert_eq!(spec.bits_per_sample, 16);
        assert_eq!(spec.sample_format, SampleFormat::Int);
        assert!(reader.duration() > 24_000);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn clips_shorter_than_one_and_a_half_seconds_are_rejected() {
        let dir = temp_dir();
        let source = dir.join("short.wav");
        write_tone(&source, 24_000, 1, 0.4, 0.4);
        let error = prepare_voice_file(&source, &dir.join("out.wav")).unwrap_err();
        assert_eq!(error.code(), "INVALID_AUDIO");
        let preview = preview_validate(&source).unwrap();
        assert!(!preview.is_valid);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stitch_inserts_a_quarter_second_gap() {
        let dir = temp_dir();
        let first = dir.join("a.wav");
        let second = dir.join("b.wav");
        let dest = dir.join("joined.wav");
        write_tone(&first, 24_000, 1, 1000.0 / 24_000.0, 0.2);
        write_tone(&second, 24_000, 1, 1000.0 / 24_000.0, 0.2);
        let duration = stitch_wav_files(&[first, second], &dest).unwrap();
        let reader = WavReader::open(&dest).unwrap();
        assert_eq!(reader.duration(), 1000 + GAP_SAMPLES as u32 + 1000);
        assert!((duration - (8000.0 / 24_000.0)).abs() < 0.001);
        let _ = std::fs::remove_dir_all(dir);
    }
}
