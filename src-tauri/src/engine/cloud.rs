//! Cloud / remote TTS: OpenAI, Gemini, and Ollama (Phonon).
//! Provider adapters consume a compiled Performance Score from `expression`.

use std::path::Path;

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use hound::{SampleFormat, WavReader, WavSpec, WavWriter};
use serde_json::{json, Value};

use crate::db::{AppSettings, TtsProvider};
use crate::error::AppError;
use crate::expression::{adapt_gemini, adapt_ollama, adapt_openai, PerformanceScore};
use crate::keychain;

pub async fn synthesize(
    settings: &AppSettings,
    score: &PerformanceScore,
    output_wav_path: &Path,
) -> Result<f64, AppError> {
    match settings.tts_provider {
        TtsProvider::Openai => openai_speak(settings, score, output_wav_path).await,
        TtsProvider::Gemini => gemini_speak(settings, score, output_wav_path).await,
        TtsProvider::Ollama => ollama_speak(settings, score, output_wav_path).await,
        TtsProvider::Local => Err(AppError::io("Local speech needs the sidecar engine.")),
    }
}

async fn openai_speak(
    settings: &AppSettings,
    score: &PerformanceScore,
    output_wav_path: &Path,
) -> Result<f64, AppError> {
    let key = keychain::get_openai_key()?
        .filter(|value| !value.is_empty())
        .ok_or_else(|| AppError::io("Add an OpenAI API key in Settings."))?;
    let instructions = adapt_openai(score);
    let mut body = json!({
        "model": "gpt-4o-mini-tts",
        "input": score.text,
        "voice": settings.openai_voice,
        "response_format": "wav",
    });
    if !instructions.trim().is_empty() {
        body["instructions"] = Value::String(instructions);
    }
    let bytes = post_bytes(
        "https://api.openai.com/v1/audio/speech",
        body,
        &[("Authorization", &format!("Bearer {key}"))],
    )
    .await?;
    write_audio_bytes(output_wav_path, &bytes)?;
    duration_of_wav(output_wav_path)
}

async fn gemini_speak(
    settings: &AppSettings,
    score: &PerformanceScore,
    output_wav_path: &Path,
) -> Result<f64, AppError> {
    let key = keychain::get_gemini_key()?
        .filter(|value| !value.is_empty())
        .ok_or_else(|| AppError::io("Add a Gemini API key in Settings."))?;
    let prompt = adapt_gemini(score);
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash-preview-tts:generateContent?key={key}"
    );
    let body = json!({
        "contents": [{ "parts": [{ "text": prompt }] }],
        "generationConfig": {
            "responseModalities": ["AUDIO"],
            "speechConfig": {
                "voiceConfig": {
                    "prebuiltVoiceConfig": {
                        "voiceName": settings.gemini_voice
                    }
                }
            }
        }
    });
    let response = post_json(&url, body).await?;
    let part = response
        .pointer("/candidates/0/content/parts/0")
        .ok_or_else(|| AppError::io("Gemini did not return speech audio."))?;
    let data = part
        .get("inlineData")
        .or_else(|| part.get("inline_data"))
        .and_then(|value| value.get("data"))
        .and_then(|value| value.as_str())
        .ok_or_else(|| AppError::io("Gemini did not return speech audio."))?;
    let mime = part
        .get("inlineData")
        .or_else(|| part.get("inline_data"))
        .and_then(|value| value.get("mimeType").or_else(|| value.get("mime_type")))
        .and_then(|value| value.as_str())
        .unwrap_or("audio/L16;rate=24000");
    let raw = BASE64
        .decode(data.trim())
        .map_err(|_| AppError::io("Gemini audio could not be decoded."))?;
    if looks_like_wav(&raw) {
        write_audio_bytes(output_wav_path, &raw)?;
        return duration_of_wav(output_wav_path);
    }
    let sample_rate = parse_pcm_rate(mime).unwrap_or(24_000);
    write_pcm16_wav(output_wav_path, &raw, sample_rate)?;
    Ok(raw.len() as f64 / 2.0 / f64::from(sample_rate.max(1)))
}

async fn ollama_speak(
    settings: &AppSettings,
    score: &PerformanceScore,
    output_wav_path: &Path,
) -> Result<f64, AppError> {
    let host = settings.ollama_host.trim_end_matches('/');
    let url = format!("{host}/v1/audio/speech");
    let instructions = adapt_ollama(score);
    let mut body = json!({
        "model": settings.ollama_model,
        "input": score.text,
        "voice": settings.ollama_voice,
        "response_format": "wav",
    });
    // Best-effort: OpenAI-compatible servers may honor instructions.
    if !instructions.trim().is_empty() {
        body["instructions"] = Value::String(instructions);
    }
    let bytes = match post_bytes(&url, body, &[]).await {
        Ok(bytes) => bytes,
        Err(error) => {
            let detail = error.to_string();
            if detail.contains("reach") || detail.contains("connection") {
                return Err(AppError::io(
                    "Could not reach Ollama. Start Ollama, pull phonon (`ollama pull phonon`), then try again.",
                ));
            }
            return Err(error);
        }
    };
    write_audio_bytes(output_wav_path, &bytes)?;
    duration_of_wav(output_wav_path)
}

async fn post_bytes(
    url: &str,
    body: Value,
    headers: &[(&str, &str)],
) -> Result<Vec<u8>, AppError> {
    let client = reqwest::Client::builder()
        .user_agent("kuralstudio/0.1")
        .build()
        .map_err(|_| AppError::io("Could not start the speech request."))?;
    let mut request = client.post(url).json(&body);
    for (key, value) in headers {
        request = request.header(*key, *value);
    }
    let response = request
        .send()
        .await
        .map_err(|_| AppError::io("Could not reach the speech service."))?;
    if !response.status().is_success() {
        let status = response.status();
        let detail = response.text().await.unwrap_or_default();
        let clipped = detail.chars().take(180).collect::<String>();
        return Err(AppError::io(format!(
            "Speech service returned {status}. {clipped}"
        )));
    }
    response
        .bytes()
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| AppError::io("Could not download the spoken audio."))
}

async fn post_json(url: &str, body: Value) -> Result<Value, AppError> {
    let client = reqwest::Client::builder()
        .user_agent("kuralstudio/0.1")
        .build()
        .map_err(|_| AppError::io("Could not start the speech request."))?;
    let response = client
        .post(url)
        .json(&body)
        .send()
        .await
        .map_err(|_| AppError::io("Could not reach the speech service."))?;
    if !response.status().is_success() {
        let status = response.status();
        let detail = response.text().await.unwrap_or_default();
        let clipped = detail.chars().take(180).collect::<String>();
        return Err(AppError::io(format!(
            "Speech service returned {status}. {clipped}"
        )));
    }
    response
        .json::<Value>()
        .await
        .map_err(|_| AppError::io("The speech service sent an unreadable response."))
}

fn write_audio_bytes(path: &Path, bytes: &[u8]) -> Result<(), AppError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if looks_like_wav(bytes) {
        std::fs::write(path, bytes).map_err(|_| AppError::io("Could not save the spoken audio."))?;
        return Ok(());
    }
    write_pcm16_wav(path, bytes, 24_000)
}

fn looks_like_wav(bytes: &[u8]) -> bool {
    bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE"
}

fn write_pcm16_wav(path: &Path, pcm: &[u8], sample_rate: u32) -> Result<(), AppError> {
    if pcm.len() < 2 {
        return Err(AppError::io("The speech service returned empty audio."));
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let spec = WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let mut writer = WavWriter::create(path, spec)
        .map_err(|_| AppError::io("Could not save the spoken audio."))?;
    for chunk in pcm.chunks_exact(2) {
        let sample = i16::from_le_bytes([chunk[0], chunk[1]]);
        writer
            .write_sample(sample)
            .map_err(|_| AppError::io("Could not save the spoken audio."))?;
    }
    writer
        .finalize()
        .map_err(|_| AppError::io("Could not save the spoken audio."))?;
    Ok(())
}

fn duration_of_wav(path: &Path) -> Result<f64, AppError> {
    let reader =
        WavReader::open(path).map_err(|_| AppError::io("Could not read the spoken audio."))?;
    let spec = reader.spec();
    let len = reader.duration() as f64;
    Ok(len / f64::from(spec.sample_rate.max(1)))
}

fn parse_pcm_rate(mime: &str) -> Option<u32> {
    mime.split(';')
        .find_map(|part| {
            let part = part.trim();
            part.strip_prefix("rate=")
                .or_else(|| part.strip_prefix("rate:"))
                .and_then(|value| value.trim().parse().ok())
        })
}

