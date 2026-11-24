use std::path::PathBuf;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};
use uuid::Uuid;

use crate::audio;
use crate::db::NewGeneration;
use crate::error::AppError;
use crate::state::AppState;
use crate::tamil_text::prepare_tamil_text;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerationRequest {
    pub voice_profile_id: String,
    pub text: String,
    pub normalize_numbers: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerationProgressEvent {
    pub job_id: String,
    pub stage: String,
    pub current_chunk: u32,
    pub total_chunks: u32,
    pub percent: f64,
}

#[tauri::command]
pub async fn generate_speech(
    app: AppHandle,
    state: State<'_, AppState>,
    req: GenerationRequest,
) -> Result<crate::db::GenerationRecord, AppError> {
    let settings = state.db.get_settings()?;
    if !settings.consent_accepted {
        return Err(AppError::ConsentRequired);
    }
    let text = req.text.trim();
    if text.is_empty() {
        return Err(AppError::io("Enter Tamil text to speak."));
    }
    let model_path = settings.active_model_path.clone().ok_or(AppError::ModelNotInstalled)?;
    let (model_state, _) = crate::downloader::inspect_directory(std::path::Path::new(&model_path));
    if model_state != crate::downloader::ModelStatusState::Ready {
        return Err(AppError::ModelNotInstalled);
    }
    let voice = state
        .db
        .get_voice_profile(&req.voice_profile_id)?
        .ok_or_else(|| AppError::io("Choose a voice profile."))?;
    let job = state.jobs.try_begin().await?;
    let started = Instant::now();
    let (normalized, chunks) = prepare_tamil_text(text, req.normalize_numbers);
    if chunks.is_empty() {
        return Err(AppError::io("Enter Tamil text to speak."));
    }
    let device = settings.compute_device.as_str();
    if state.take_engine_reload() {
        state.engine.unload().await?;
    }
    let job_id = Uuid::new_v4().to_string();
    emit_progress(
        &app,
        &job_id,
        "loading_model",
        0,
        chunks.len() as u32,
        2.0,
    );
    let _ = app.emit(
        "engine-status",
        crate::engine::EngineStatusEvent {
            status: "loading".into(),
            device: device.to_string(),
        },
    );
    state
        .engine
        .ensure_loaded(std::path::Path::new(&model_path), device)
        .await?;
    let ready_device = state.engine.device_name();
    let _ = app.emit(
        "engine-status",
        crate::engine::EngineStatusEvent {
            status: "ready".into(),
            device: ready_device,
        },
    );

    let mut chunk_paths = Vec::new();
    let result = async {
        for (index, chunk) in chunks.iter().enumerate() {
            if state.jobs.is_cancelled() {
                return Err(AppError::GenerationCancelled);
            }
            let path = state
                .temp_dir()
                .join(format!("{job_id}_chunk_{index:02}.wav"));
            emit_progress(
                &app,
                &job_id,
                "synthesizing",
                index as u32 + 1,
                chunks.len() as u32,
                ((index as f64) / chunks.len() as f64) * 90.0 + 5.0,
            );
            state
                .engine
                .synthesize_chunk(chunk, std::path::Path::new(&voice.audio_path), &voice.ref_text, &path)
                .await?;
            if state.jobs.is_cancelled() {
                let _ = std::fs::remove_file(&path);
                return Err(AppError::GenerationCancelled);
            }
            chunk_paths.push(path);
            state.jobs.touch();
        }
        emit_progress(
            &app,
            &job_id,
            "stitching",
            chunks.len() as u32,
            chunks.len() as u32,
            96.0,
        );
        let output = state.outputs_dir().join(format!("{job_id}.wav"));
        let duration = audio::stitch_wav_files(&chunk_paths, &output)?;
        for path in &chunk_paths {
            let _ = std::fs::remove_file(path);
        }
        let record = state.db.insert_generation(NewGeneration {
            voice_profile_id: voice.id.clone(),
            input_text: req.text.clone(),
            normalized_text: normalized,
            audio_path: output.to_string_lossy().to_string(),
            duration_sec: duration,
            generation_time_ms: started.elapsed().as_millis() as i64,
        })?;
        emit_progress(&app, &job_id, "done", chunks.len() as u32, chunks.len() as u32, 100.0);
        Ok(record)
    }
    .await;
    drop(job);
    if result.is_err() {
        for path in &chunk_paths {
            let _ = std::fs::remove_file(path);
        }
    }
    result
}

#[tauri::command]
pub async fn cancel_generation(state: State<'_, AppState>) -> Result<(), AppError> {
    state.jobs.cancel_generation();
    state.engine.cancel().await?;
    Ok(())
}

#[tauri::command]
pub fn list_generations(
    state: State<'_, AppState>,
    limit: i64,
) -> Result<Vec<crate::db::GenerationRecord>, AppError> {
    state.db.list_generations(limit.min(200))
}

#[tauri::command]
pub fn delete_generation(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    if let Some(path) = state.db.delete_generation(&id)? {
        let _ = std::fs::remove_file(path);
    }
    Ok(())
}

#[tauri::command]
pub fn export_audio(
    state: State<'_, AppState>,
    generation_id: String,
    dest_path: String,
) -> Result<(), AppError> {
    let records = state.db.list_generations(200)?;
    let record = records
        .into_iter()
        .find(|record| record.id == generation_id)
        .ok_or_else(|| AppError::io("That recording is no longer available."))?;
    let dest = PathBuf::from(&dest_path);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let extension = dest
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("wav")
        .to_ascii_lowercase();
    if extension == "mp3" {
        encode_mp3(std::path::Path::new(&record.audio_path), &dest)?;
    } else {
        std::fs::copy(&record.audio_path, &dest)
            .map_err(|_| AppError::io("Could not export the recording."))?;
    }
    Ok(())
}

#[tauri::command]
pub async fn unload_model_now(app: AppHandle, state: State<'_, AppState>) -> Result<(), AppError> {
    state.engine.unload().await?;
    let _ = app.emit(
        "engine-status",
        crate::engine::EngineStatusEvent {
            status: "unloaded".into(),
            device: String::new(),
        },
    );
    Ok(())
}

fn emit_progress(app: &AppHandle, job_id: &str, stage: &str, current: u32, total: u32, percent: f64) {
    let _ = app.emit(
        "generation-progress",
        GenerationProgressEvent {
            job_id: job_id.to_string(),
            stage: stage.to_string(),
            current_chunk: current,
            total_chunks: total,
            percent,
        },
    );
}

fn encode_mp3(source: &std::path::Path, dest: &std::path::Path) -> Result<(), AppError> {
    let mut reader = hound::WavReader::open(source)
        .map_err(|_| AppError::io("Could not read the recording."))?;
    let spec = reader.spec();
    let samples = reader
        .samples::<i16>()
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::io("Could not read the recording."))?;
    let mut encoder = mp3lame_encoder::Builder::new().ok_or_else(|| {
        AppError::io("Could not prepare an MP3 file. Export WAV instead.")
    })?;
    encoder
        .set_num_channels(spec.channels as u8)
        .map_err(|_| AppError::io("Could not prepare an MP3 file. Export WAV instead."))?;
    encoder
        .set_sample_rate(spec.sample_rate)
        .map_err(|_| AppError::io("Could not prepare an MP3 file. Export WAV instead."))?;
    encoder
        .set_brate(mp3lame_encoder::Bitrate::Kbps128)
        .map_err(|_| AppError::io("Could not prepare an MP3 file. Export WAV instead."))?;
    encoder
        .set_quality(mp3lame_encoder::Quality::Best)
        .map_err(|_| AppError::io("Could not prepare an MP3 file. Export WAV instead."))?;
    let mut encoder = encoder
        .build()
        .map_err(|_| AppError::io("Could not prepare an MP3 file. Export WAV instead."))?;
    let mut output = Vec::new();
    encoder
        .encode_to_vec(mp3lame_encoder::MonoPcm(&samples), &mut output)
        .map_err(|_| AppError::io("Could not write the MP3 file."))?;
    encoder
        .flush_to_vec::<mp3lame_encoder::FlushNoGap>(&mut output)
        .map_err(|_| AppError::io("Could not write the MP3 file."))?;
    std::fs::write(dest, output).map_err(|_| AppError::io("Could not write the MP3 file."))?;
    Ok(())
}
