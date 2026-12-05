use tauri::State;
use uuid::Uuid;

use crate::audio::{self, AudioValidationResult};
use crate::db::{normalize_style_delivery, NewVoiceProfile, StyleRef};
use crate::error::AppError;
use crate::state::AppState;

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioValidationDto {
    pub is_valid: bool,
    pub duration_sec: f64,
    pub peak_amplitude: f32,
    pub rms_db: f64,
    pub warnings: Vec<String>,
}

impl From<AudioValidationResult> for AudioValidationDto {
    fn from(result: AudioValidationResult) -> Self {
        Self {
            is_valid: result.is_valid,
            duration_sec: result.duration_sec,
            peak_amplitude: result.peak_amplitude,
            rms_db: result.rms_db,
            warnings: result.warnings,
        }
    }
}

#[tauri::command]
pub fn list_voice_profiles(state: State<'_, AppState>) -> Result<Vec<crate::db::VoiceProfile>, AppError> {
    state.db.list_voice_profiles()
}

#[tauri::command]
pub fn preview_validate_audio(source_path: String) -> Result<AudioValidationDto, AppError> {
    Ok(audio::preview_validate(std::path::Path::new(&source_path))?.into())
}

#[tauri::command]
pub fn create_voice_profile(
    state: State<'_, AppState>,
    name: String,
    source_audio_path: String,
    ref_text: String,
    script_language: String,
) -> Result<crate::db::VoiceProfile, AppError> {
    let name = name.trim();
    let ref_text = ref_text.trim();
    if name.is_empty() {
        return Err(AppError::io("Give this voice a name."));
    }
    if ref_text.is_empty() {
        return Err(AppError::io("Enter the words spoken in the clip."));
    }
    let script_language = crate::db::ScriptLanguage::parse(&script_language)?;
    let id = Uuid::new_v4().to_string();
    let dest = state.voices_dir().join(format!("{id}.wav"));
    let validation = audio::prepare_voice_file(std::path::Path::new(&source_audio_path), &dest)?;
    match state.db.insert_voice_with_id(
        &id,
        NewVoiceProfile {
            name: name.to_string(),
            audio_path: dest.to_string_lossy().to_string(),
            ref_text: ref_text.to_string(),
            duration_sec: validation.duration_sec,
            script_language,
        },
    ) {
        Ok(profile) => Ok(profile),
        Err(error) => {
            let _ = std::fs::remove_file(dest);
            Err(error)
        }
    }
}

#[tauri::command]
pub fn upsert_voice_style_ref(
    state: State<'_, AppState>,
    voice_id: String,
    delivery: String,
    source_audio_path: String,
    ref_text: String,
) -> Result<crate::db::VoiceProfile, AppError> {
    let ref_text = ref_text.trim();
    if ref_text.is_empty() {
        return Err(AppError::io("Enter the words spoken in the style take."));
    }
    // Validate both inputs before they become part of a file name on disk.
    let delivery = normalize_style_delivery(&delivery)?;
    let voice = state
        .db
        .get_voice_profile(&voice_id)?
        .ok_or_else(|| AppError::io("Choose a voice profile."))?;
    // Use the id stored in the database, never the raw string from the webview.
    let dest = state
        .voices_dir()
        .join(format!("{}_style_{delivery}.wav", voice.id));
    let validation = audio::prepare_voice_file(std::path::Path::new(&source_audio_path), &dest)?;
    let previous = voice
        .style_refs
        .get(&delivery)
        .map(|s| s.audio_path.clone());
    match state.db.upsert_voice_style_ref(
        &voice.id,
        &delivery,
        StyleRef {
            audio_path: dest.to_string_lossy().to_string(),
            ref_text: ref_text.to_string(),
            duration_sec: validation.duration_sec,
        },
    ) {
        Ok(profile) => {
            if let Some(old) = previous {
                if old != dest.to_string_lossy() {
                    let _ = std::fs::remove_file(old);
                }
            }
            Ok(profile)
        }
        Err(error) => {
            // Keep the file if it is still the take the database points at.
            if previous.as_deref() != Some(&*dest.to_string_lossy()) {
                let _ = std::fs::remove_file(&dest);
            }
            Err(error)
        }
    }
}

#[tauri::command]
pub fn clear_voice_style_ref(
    state: State<'_, AppState>,
    voice_id: String,
    delivery: String,
) -> Result<crate::db::VoiceProfile, AppError> {
    let (profile, removed) = state.db.clear_voice_style_ref(&voice_id, &delivery)?;
    if let Some(path) = removed {
        let _ = std::fs::remove_file(path);
    }
    Ok(profile)
}

#[tauri::command]
pub fn delete_voice_profile(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    if let Some(deleted) = state.db.delete_voice_profile(&id)? {
        let _ = std::fs::remove_file(deleted.audio_path);
        for path in deleted.style_audio_paths {
            let _ = std::fs::remove_file(path);
        }
        for path in deleted.generation_audio_paths {
            let _ = std::fs::remove_file(path);
        }
    }
    Ok(())
}
