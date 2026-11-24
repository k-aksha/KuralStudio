use tauri::State;
use uuid::Uuid;

use crate::audio::{self, AudioValidationResult};
use crate::db::NewVoiceProfile;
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
pub fn delete_voice_profile(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    if let Some(deleted) = state.db.delete_voice_profile(&id)? {
        let _ = std::fs::remove_file(deleted.audio_path);
        for path in deleted.generation_audio_paths {
            let _ = std::fs::remove_file(path);
        }
    }
    Ok(())
}
