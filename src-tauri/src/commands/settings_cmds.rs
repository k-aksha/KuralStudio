use std::sync::Arc;

use tauri::State;

use crate::db::{AppSettings, SettingsPatch};
use crate::error::AppError;
use crate::keychain;
use crate::state::AppState;

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, AppError> {
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || db.get_settings())
        .await
        .map_err(|_| AppError::db("Could not read settings."))?
}

#[tauri::command]
pub async fn update_settings(
    state: State<'_, AppState>,
    settings: SettingsPatch,
) -> Result<AppSettings, AppError> {
    let db = Arc::clone(&state.db);
    let (before, after) = tokio::task::spawn_blocking(move || {
        let before = db.get_settings()?;
        let after = db.update_settings(&settings)?;
        Ok::<_, AppError>((before, after))
    })
    .await
    .map_err(|_| AppError::db("Could not save settings."))??;

    state.note_compute_device(before.compute_device, after.compute_device);
    Ok(after)
}

#[tauri::command]
pub async fn accept_consent(state: State<'_, AppState>) -> Result<(), AppError> {
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || db.accept_consent())
        .await
        .map_err(|_| AppError::db("Could not save consent."))?
}

#[tauri::command]
pub fn save_hf_token(token: String) -> Result<(), AppError> {
    keychain::save_hf_token(&token)
}

#[tauri::command]
pub fn clear_hf_token() -> Result<(), AppError> {
    keychain::clear_hf_token()
}
