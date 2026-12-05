use std::path::PathBuf;

use tauri::{AppHandle, Emitter, State};

use crate::downloader::{self, ModelStatus, ModelStatusState, INDICF5_REPO};
use crate::error::AppError;
use crate::hf_access;
use crate::keychain;
use crate::state::AppState;

#[tauri::command]
pub fn get_model_status(state: State<'_, AppState>) -> Result<ModelStatus, AppError> {
    status_for(&state)
}

#[tauri::command]
pub async fn download_indicf5_model(
    app: AppHandle,
    state: State<'_, AppState>,
    token: Option<String>,
    repo: Option<String>,
) -> Result<ModelStatus, AppError> {
    if state.download_active.load(std::sync::atomic::Ordering::SeqCst) {
        return Err(AppError::DownloadFailed(
            "A model download is already running.".into(),
        ));
    }
    let repo = downloader::normalize_hf_repo(
        repo.as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(INDICF5_REPO),
    )?;
    let typed = token.unwrap_or_default();
    let typed = typed.trim();
    if !typed.is_empty() {
        keychain::save_hf_token(typed)?;
    }
    // Public repos can download with an empty token; gated repos need a Read token.
    let token = keychain::get_hf_token()?
        .unwrap_or_default()
        .trim()
        .to_string();
    let dest = state
        .app_data
        .join("models")
        .join(repo.replace('/', "__"));
    let cancel = state.begin_download();
    let _awake = crate::keep_awake::KeepAwake::start();
    state
        .download_active
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let app_for_progress = app.clone();
    let outcome = async {
        // Catch a wrong token or unaccepted terms now, with a precise message,
        // rather than a vague failure partway through.
        if repo.eq_ignore_ascii_case(INDICF5_REPO) {
            if let Some(error) = hf_access::into_error(&hf_access::check(&token).await) {
                return Err(error);
            }
        }
        let files = downloader::hf_repo_files(&repo, &token).await?;
        if files.is_empty() {
            return Err(AppError::DownloadFailed(
                "Hugging Face did not list any model files.".into(),
            ));
        }
        let client = downloader::http_client()?;
        downloader::download_files(&client, &files, &dest, &token, &cancel, |event| {
            let _ = app_for_progress.emit("download-progress", &event);
        })
        .await?;
        if downloader::needs_vocos_companion(&repo) {
            let vocos_dir = dest
                .parent()
                .map(|parent| parent.join("vocos"))
                .unwrap_or_else(|| dest.join("vocos"));
            downloader::download_files(
                &client,
                &downloader::vocos_files(&token).await?,
                &vocos_dir,
                &token,
                &cancel,
                |event| {
                    let _ = app_for_progress.emit("download-progress", &event);
                },
            )
            .await?;
        }
        if !downloader::has_weights(&dest) {
            return Err(AppError::DownloadFailed(
                "That repo does not look like a voice checkpoint (need config.json and weights)."
                    .into(),
            ));
        }
        let path = dest.to_string_lossy().to_string();
        let db = std::sync::Arc::clone(&state.db);
        tokio::task::spawn_blocking(move || {
            db.update_settings(&crate::db::SettingsPatch {
                active_model_path: Some(Some(path)),
                ..crate::db::SettingsPatch::default()
            })
        })
        .await
        .map_err(|_| AppError::db("Could not save the model location."))??;
        Ok(())
    }
    .await;
    state.finish_download();
    state
        .download_active
        .store(false, std::sync::atomic::Ordering::SeqCst);
    if let Err(error) = &outcome {
        if !matches!(error, AppError::DownloadCancelled) {
            state.note_error("voice model download", &error.to_string());
        }
    }
    outcome?;
    status_for(&state)
}

/// Check a token (the typed one, else the saved one) against IndicF5 without
/// saving it or downloading anything.
#[tauri::command]
pub async fn check_hf_access(token: Option<String>) -> Result<hf_access::HfAccess, AppError> {
    let typed = token.unwrap_or_default();
    let token = if typed.trim().is_empty() {
        keychain::get_hf_token()?.unwrap_or_default()
    } else {
        typed
    };
    Ok(hf_access::check(&token).await)
}

#[tauri::command]
pub fn cancel_model_download(state: State<'_, AppState>) -> Result<(), AppError> {
    state.cancel_download();
    Ok(())
}

#[tauri::command]
pub fn import_custom_model(
    state: State<'_, AppState>,
    folder_path: String,
) -> Result<ModelStatus, AppError> {
    let folder = PathBuf::from(&folder_path);
    if !downloader::has_weights(&folder) {
        return Err(AppError::io(
            "Choose a folder that contains config.json and a model weight file.",
        ));
    }
    let mut verified = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&folder) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("")
                .to_string();
            if name.starts_with('.') {
                continue;
            }
            let bytes = std::fs::read(&path).map_err(|_| AppError::io("Could not read the model folder."))?;
            use sha2::Digest;
            let digest = sha2::Sha256::digest(&bytes);
            verified.push(downloader::VerifiedFile {
                filename: name,
                size_bytes: bytes.len() as u64,
                sha256: hex::encode(digest),
            });
        }
    }
    let body = serde_json::to_vec_pretty(&verified)
        .map_err(|_| AppError::io("Could not verify the model folder."))?;
    let temp = folder.join(".verified.tmp");
    std::fs::write(&temp, body).map_err(|_| AppError::io("Could not verify the model folder."))?;
    std::fs::rename(temp, folder.join(".verified"))
        .map_err(|_| AppError::io("Could not verify the model folder."))?;
    state.db.update_settings(&crate::db::SettingsPatch {
        active_model_path: Some(Some(folder_path)),
        ..crate::db::SettingsPatch::default()
    })?;
    status_for(&state)
}

#[tauri::command]
pub fn open_model_page() -> Result<(), AppError> {
    open_url("https://huggingface.co/ai4bharat/IndicF5")
}

fn status_for(state: &AppState) -> Result<ModelStatus, AppError> {
    let settings = state.db.get_settings()?;
    let active = settings
        .active_model_path
        .clone()
        .unwrap_or_else(|| state.model_dir().to_string_lossy().to_string());
    let (mut model_state, size) = downloader::inspect_directory(std::path::Path::new(&active));
    if state
        .download_active
        .load(std::sync::atomic::Ordering::SeqCst)
    {
        model_state = ModelStatusState::Downloading;
    }
    let model_name = if active.contains("indicf5") {
        INDICF5_REPO.to_string()
    } else {
        std::path::Path::new(&active)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(INDICF5_REPO)
            .to_string()
    };
    Ok(ModelStatus {
        state: model_state,
        active_model_path: Some(active),
        model_name,
        installed_size_bytes: size,
        has_hf_token: keychain::has_hf_token().unwrap_or(false),
    })
}

fn open_url(url: &str) -> Result<(), AppError> {
    let mut command = {
        #[cfg(target_os = "macos")]
        {
            let mut command = std::process::Command::new("open");
            command.arg(url);
            command
        }
        #[cfg(target_os = "windows")]
        {
            let mut command = std::process::Command::new("cmd");
            command.args(["/C", "start", "", url]);
            command
        }
        #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
        {
            let mut command = std::process::Command::new("xdg-open");
            command.arg(url);
            command
        }
    };
    command
        .spawn()
        .map(|_| ())
        .map_err(|_| AppError::io("Could not open the model page."))
}
