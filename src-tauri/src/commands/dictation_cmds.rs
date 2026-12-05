//! Offline dictation: speak Tamil / Hindi / Kannada / Malayalam / Telugu into
//! the script editor. Whisper runs inside the same local voice engine; nothing
//! leaves the computer after the one-time model download.

use std::path::PathBuf;
use std::sync::atomic::Ordering;

use base64::Engine as _;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::downloader::{self, ModelStatusState};
use crate::error::AppError;
use crate::state::AppState;

/// Best open model for Indic speech that still runs well on a laptop.
pub const DICTATION_REPO: &str = "openai/whisper-large-v3-turbo";
/// Commit we tested; downloads are checked against its published hashes.
const DICTATION_REVISION: &str = "41f01f3fe87f28c78e2fbf8b568835947dd65ed9";
/// Shown before download; the real total comes from Hugging Face.
pub const DICTATION_APPROX_BYTES: u64 = 1_625_000_000;
const MAX_AUDIO_BYTES: usize = 40 * 1024 * 1024; // ~20 minutes of 16 kHz mono

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationStatus {
    pub state: ModelStatusState,
    pub model_name: String,
    pub installed_size_bytes: u64,
    pub download_size_bytes: u64,
}

fn dictation_dir(state: &AppState) -> PathBuf {
    state.app_data.join("models").join("whisper")
}

fn status_for(state: &AppState) -> DictationStatus {
    let (model_state, size) = downloader::inspect_directory(&dictation_dir(state));
    let downloading = state.download_active.load(Ordering::SeqCst)
        && state.dictation_downloading.load(Ordering::SeqCst);
    DictationStatus {
        state: if downloading {
            ModelStatusState::Downloading
        } else {
            model_state
        },
        model_name: "Whisper large-v3 turbo".into(),
        installed_size_bytes: size,
        download_size_bytes: DICTATION_APPROX_BYTES,
    }
}

/// Only what transformers needs: one weights file plus configs and tokenizer.
/// The repo also carries other weight formats we must not pull twice.
fn wanted(relative_path: &str) -> bool {
    let name = relative_path.rsplit('/').next().unwrap_or(relative_path);
    name == "model.safetensors" || name.ends_with(".json") || name.ends_with(".txt")
}

#[tauri::command]
pub fn get_dictation_status(state: State<'_, AppState>) -> DictationStatus {
    status_for(&state)
}

#[tauri::command]
pub async fn download_dictation_model(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<DictationStatus, AppError> {
    if state.download_active.load(Ordering::SeqCst) {
        return Err(AppError::DownloadFailed(
            "A model download is already running.".into(),
        ));
    }
    let dest = dictation_dir(&state);
    let cancel = state.begin_download();
    let _awake = crate::keep_awake::KeepAwake::start();
    state.download_active.store(true, Ordering::SeqCst);
    state.dictation_downloading.store(true, Ordering::SeqCst);
    let outcome = async {
        let files =
            downloader::hf_repo_files_at(DICTATION_REPO, "", DICTATION_REVISION, wanted).await?;
        if !files.iter().any(|file| file.relative_path.ends_with("model.safetensors")) {
            return Err(AppError::DownloadFailed(
                "Hugging Face did not list the dictation model weights.".into(),
            ));
        }
        let client = downloader::http_client()?;
        let app_for_progress = app.clone();
        downloader::download_files(&client, &files, &dest, "", &cancel, |event| {
            let _ = app_for_progress.emit("dictation-download-progress", &event);
        })
        .await
    }
    .await;
    state.finish_download();
    state.dictation_downloading.store(false, Ordering::SeqCst);
    state.download_active.store(false, Ordering::SeqCst);
    if let Err(error) = &outcome {
        if !matches!(error, AppError::DownloadCancelled) {
            state.note_error("dictation download", &error.to_string());
        }
    }
    outcome?;
    Ok(status_for(&state))
}

/// Transcribe a short WAV recorded in the editor. `audio_base64` is a 16-bit
/// mono WAV; `language` is ta / hi / kn / ml / te.
#[tauri::command]
pub async fn transcribe_dictation(
    state: State<'_, AppState>,
    audio_base64: String,
    language: String,
) -> Result<String, AppError> {
    let model_dir = dictation_dir(&state);
    let (model_state, _) = downloader::inspect_directory(&model_dir);
    if model_state != ModelStatusState::Ready {
        return Err(AppError::io(
            "Download the dictation model first (Settings → Downloads).",
        ));
    }
    if state.jobs.is_running() {
        return Err(AppError::io(
            "Speech is being generated. Dictate again when it finishes.",
        ));
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(audio_base64.as_bytes())
        .map_err(|_| AppError::io("The recording could not be read."))?;
    if bytes.len() < 44 || bytes.len() > MAX_AUDIO_BYTES || &bytes[0..4] != b"RIFF" {
        return Err(AppError::io("The recording could not be read."));
    }
    let language = match language.trim().to_ascii_lowercase().as_str() {
        code @ ("ta" | "hi" | "kn" | "ml" | "te" | "en") => code.to_string(),
        _ => "ta".to_string(),
    };
    let path = state
        .temp_dir()
        .join(format!("dictation_{}.wav", uuid::Uuid::new_v4()));
    std::fs::write(&path, &bytes)?;
    state.jobs.touch();
    let result = state.engine.transcribe(&model_dir, &path, &language).await;
    let _ = std::fs::remove_file(&path);
    state.jobs.touch();
    result
}
