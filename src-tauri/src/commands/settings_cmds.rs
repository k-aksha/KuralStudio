use std::sync::Arc;

use serde::Serialize;
use tauri::State;

use crate::db::{AppSettings, SettingsPatch};
use crate::error::AppError;
use crate::keychain;
use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSecrets {
    pub has_hf_token: bool,
    pub has_openai_key: bool,
    pub has_gemini_key: bool,
}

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
pub fn get_provider_secrets() -> Result<ProviderSecrets, AppError> {
    Ok(ProviderSecrets {
        has_hf_token: keychain::has_hf_token()?,
        has_openai_key: keychain::get_openai_key()?.is_some(),
        has_gemini_key: keychain::get_gemini_key()?.is_some(),
    })
}

#[tauri::command]
pub fn save_hf_token(token: String) -> Result<(), AppError> {
    keychain::save_hf_token(&token)
}

#[tauri::command]
pub fn clear_hf_token() -> Result<(), AppError> {
    keychain::clear_hf_token()
}

#[tauri::command]
pub fn save_openai_key(token: String) -> Result<(), AppError> {
    keychain::save_openai_key(&token)
}

#[tauri::command]
pub fn clear_openai_key() -> Result<(), AppError> {
    keychain::clear_openai_key()
}

#[tauri::command]
pub fn save_gemini_key(token: String) -> Result<(), AppError> {
    keychain::save_gemini_key(&token)
}

#[tauri::command]
pub fn clear_gemini_key() -> Result<(), AppError> {
    keychain::clear_gemini_key()
}
