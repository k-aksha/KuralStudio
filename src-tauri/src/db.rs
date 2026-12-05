use std::collections::BTreeMap;
use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use chrono::{SecondsFormat, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Deserializer, Serialize};
use uuid::Uuid;

use crate::error::AppError;

const KEY_CONSENT_ACCEPTED: &str = "consent_accepted";
const KEY_CONSENT_TIMESTAMP: &str = "consent_timestamp";
const KEY_COMPUTE_DEVICE: &str = "compute_device";
const KEY_IDLE_UNLOAD_MINUTES: &str = "idle_unload_minutes";
const KEY_ACTIVE_MODEL_PATH: &str = "active_model_path";
const KEY_UI_LANGUAGE: &str = "ui_language";
const KEY_NORMALIZE_NUMBERS: &str = "normalize_numbers";
const KEY_TANGLISH_ASSIST: &str = "tanglish_assist";
const KEY_TTS_PROVIDER: &str = "tts_provider";
const KEY_OPENAI_VOICE: &str = "openai_voice";
const KEY_GEMINI_VOICE: &str = "gemini_voice";
const KEY_OLLAMA_HOST: &str = "ollama_host";
const KEY_OLLAMA_MODEL: &str = "ollama_model";
const KEY_OLLAMA_VOICE: &str = "ollama_voice";

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS app_settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS voice_profiles (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    audio_path TEXT NOT NULL,
    ref_text TEXT NOT NULL,
    duration_sec REAL NOT NULL,
    created_at TEXT NOT NULL,
    script_language TEXT NOT NULL DEFAULT 'ta',
    style_refs TEXT NOT NULL DEFAULT '{}'
);

CREATE TABLE IF NOT EXISTS generations (
    id TEXT PRIMARY KEY,
    voice_profile_id TEXT NOT NULL,
    input_text TEXT NOT NULL,
    normalized_text TEXT NOT NULL,
    audio_path TEXT NOT NULL,
    duration_sec REAL NOT NULL,
    generation_time_ms INTEGER NOT NULL,
    created_at TEXT NOT NULL,
    FOREIGN KEY (voice_profile_id) REFERENCES voice_profiles(id) ON DELETE CASCADE
);
";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ComputeDevice {
    Auto,
    Mps,
    Cpu,
}

impl ComputeDevice {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Mps => "mps",
            Self::Cpu => "cpu",
        }
    }

    fn parse(value: &str) -> Result<Self, AppError> {
        match value {
            "auto" => Ok(Self::Auto),
            "mps" => Ok(Self::Mps),
            "cpu" => Ok(Self::Cpu),
            _ => Err(AppError::io(
                "Choose Auto, MPS, or CPU for the compute device.",
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UiLanguage {
    En,
    Ta,
    Hi,
    Kn,
    Ml,
    Te,
}

impl UiLanguage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Ta => "ta",
            Self::Hi => "hi",
            Self::Kn => "kn",
            Self::Ml => "ml",
            Self::Te => "te",
        }
    }

    fn parse(value: &str) -> Result<Self, AppError> {
        match value {
            "en" => Ok(Self::En),
            "ta" => Ok(Self::Ta),
            "hi" => Ok(Self::Hi),
            "kn" => Ok(Self::Kn),
            "ml" => Ok(Self::Ml),
            "te" => Ok(Self::Te),
            _ => Err(AppError::io(
                "Choose English, Tamil, Hindi, Kannada, Malayalam, or Telugu for the interface.",
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TtsProvider {
    Local,
    Openai,
    Gemini,
    Ollama,
}

impl TtsProvider {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Openai => "openai",
            Self::Gemini => "gemini",
            Self::Ollama => "ollama",
        }
    }

    pub fn parse(value: &str) -> Result<Self, AppError> {
        match value {
            "local" => Ok(Self::Local),
            "openai" => Ok(Self::Openai),
            "gemini" => Ok(Self::Gemini),
            "ollama" => Ok(Self::Ollama),
            _ => Err(AppError::io(
                "Choose Local, OpenAI, Gemini, or Ollama for speech.",
            )),
        }
    }

    pub fn is_cloud(self) -> bool {
        !matches!(self, Self::Local)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ScriptLanguage {
    Ta,
    Hi,
    Kn,
    Ml,
    Te,
}

impl ScriptLanguage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ta => "ta",
            Self::Hi => "hi",
            Self::Kn => "kn",
            Self::Ml => "ml",
            Self::Te => "te",
        }
    }

    pub fn parse(value: &str) -> Result<Self, AppError> {
        match value {
            "ta" => Ok(Self::Ta),
            "hi" => Ok(Self::Hi),
            "kn" => Ok(Self::Kn),
            "ml" => Ok(Self::Ml),
            "te" => Ok(Self::Te),
            _ => Err(AppError::io(
                "Choose Tamil, Hindi, Kannada, Malayalam, or Telugu.",
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub consent_accepted: bool,
    pub compute_device: ComputeDevice,
    pub idle_unload_minutes: i64,
    pub ui_language: UiLanguage,
    pub normalize_numbers: bool,
    pub tanglish_assist: bool,
    pub tts_provider: TtsProvider,
    pub openai_voice: String,
    pub gemini_voice: String,
    pub ollama_host: String,
    pub ollama_model: String,
    pub ollama_voice: String,
    pub active_model_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleRef {
    pub audio_path: String,
    pub ref_text: String,
    pub duration_sec: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceProfile {
    pub id: String,
    pub name: String,
    pub audio_path: String,
    pub ref_text: String,
    pub duration_sec: f64,
    pub created_at: String,
    pub script_language: ScriptLanguage,
    pub style_refs: BTreeMap<String, StyleRef>,
}

#[derive(Debug, Clone)]
pub struct NewVoiceProfile {
    pub name: String,
    pub audio_path: String,
    pub ref_text: String,
    pub duration_sec: f64,
    pub script_language: ScriptLanguage,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerationRecord {
    pub id: String,
    pub voice_profile_id: String,
    pub input_text: String,
    pub normalized_text: String,
    pub audio_path: String,
    pub duration_sec: f64,
    pub generation_time_ms: i64,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct NewGeneration {
    pub voice_profile_id: String,
    pub input_text: String,
    pub normalized_text: String,
    pub audio_path: String,
    pub duration_sec: f64,
    pub generation_time_ms: i64,
}

#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone)]
pub struct DeletedVoice {
    pub audio_path: String,
    pub style_audio_paths: Vec<String>,
    pub generation_audio_paths: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SettingsPatch {
    pub consent_accepted: Option<bool>,
    pub compute_device: Option<String>,
    pub idle_unload_minutes: Option<i64>,
    pub ui_language: Option<String>,
    pub normalize_numbers: Option<bool>,
    pub tanglish_assist: Option<bool>,
    pub tts_provider: Option<String>,
    pub openai_voice: Option<String>,
    pub gemini_voice: Option<String>,
    pub ollama_host: Option<String>,
    pub ollama_model: Option<String>,
    pub ollama_voice: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_string")]
    pub active_model_path: Option<Option<String>>,
}

fn deserialize_optional_string<'de, D>(deserializer: D) -> Result<Option<Option<String>>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<String>::deserialize(deserializer)?;
    Ok(Some(value))
}

pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, AppError> {
        if let Some(parent) = path.as_ref().parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        conn.execute_batch(SCHEMA)?;
        migrate(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn get_settings(&self) -> Result<AppSettings, AppError> {
        let conn = self.lock();
        Ok(AppSettings {
            consent_accepted: setting_on(&conn, KEY_CONSENT_ACCEPTED)?.as_deref() == Some("true"),
            compute_device: setting_on(&conn, KEY_COMPUTE_DEVICE)?
                .and_then(|value| ComputeDevice::parse(&value).ok())
                .unwrap_or(ComputeDevice::Auto),
            idle_unload_minutes: setting_on(&conn, KEY_IDLE_UNLOAD_MINUTES)?
                .and_then(|value| value.parse::<i64>().ok())
                .filter(|minutes| *minutes >= 0)
                .unwrap_or(10),
            ui_language: setting_on(&conn, KEY_UI_LANGUAGE)?
                .and_then(|value| UiLanguage::parse(&value).ok())
                .unwrap_or(UiLanguage::En),
            normalize_numbers: setting_on(&conn, KEY_NORMALIZE_NUMBERS)?.as_deref()
                != Some("false"),
            tanglish_assist: setting_on(&conn, KEY_TANGLISH_ASSIST)?.as_deref() != Some("false"),
            tts_provider: setting_on(&conn, KEY_TTS_PROVIDER)?
                .and_then(|value| TtsProvider::parse(&value).ok())
                .unwrap_or(TtsProvider::Local),
            openai_voice: setting_on(&conn, KEY_OPENAI_VOICE)?
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| "nova".into()),
            gemini_voice: setting_on(&conn, KEY_GEMINI_VOICE)?
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| "Kore".into()),
            ollama_host: setting_on(&conn, KEY_OLLAMA_HOST)?
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| "http://127.0.0.1:11434".into()),
            ollama_model: setting_on(&conn, KEY_OLLAMA_MODEL)?
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| "phonon".into()),
            ollama_voice: setting_on(&conn, KEY_OLLAMA_VOICE)?
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| "Zoey".into()),
            active_model_path: setting_on(&conn, KEY_ACTIVE_MODEL_PATH)?
                .map(|path| path.trim().to_string())
                .filter(|path| !path.is_empty()),
        })
    }

    pub fn update_settings(&self, patch: &SettingsPatch) -> Result<AppSettings, AppError> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;

        if let Some(accepted) = patch.consent_accepted {
            put_setting(
                &tx,
                KEY_CONSENT_ACCEPTED,
                if accepted { "true" } else { "false" },
            )?;
            if accepted {
                if setting_on(&tx, KEY_CONSENT_TIMESTAMP)?.is_none() {
                    put_setting(&tx, KEY_CONSENT_TIMESTAMP, &utc_now())?;
                }
            } else {
                remove_setting(&tx, KEY_CONSENT_TIMESTAMP)?;
            }
        }

        if let Some(device) = &patch.compute_device {
            let parsed = ComputeDevice::parse(device)?;
            put_setting(&tx, KEY_COMPUTE_DEVICE, parsed.as_str())?;
        }

        if let Some(minutes) = patch.idle_unload_minutes {
            if minutes < 0 {
                return Err(AppError::io(
                    "Idle unload time cannot be negative. Use 0 to keep the model loaded.",
                ));
            }
            put_setting(&tx, KEY_IDLE_UNLOAD_MINUTES, &minutes.to_string())?;
        }

        if let Some(language) = &patch.ui_language {
            let parsed = UiLanguage::parse(language)?;
            put_setting(&tx, KEY_UI_LANGUAGE, parsed.as_str())?;
        }

        if let Some(normalize) = patch.normalize_numbers {
            put_setting(
                &tx,
                KEY_NORMALIZE_NUMBERS,
                if normalize { "true" } else { "false" },
            )?;
        }

        if let Some(assist) = patch.tanglish_assist {
            put_setting(
                &tx,
                KEY_TANGLISH_ASSIST,
                if assist { "true" } else { "false" },
            )?;
        }

        if let Some(provider) = &patch.tts_provider {
            let parsed = TtsProvider::parse(provider)?;
            put_setting(&tx, KEY_TTS_PROVIDER, parsed.as_str())?;
        }
        if let Some(voice) = &patch.openai_voice {
            put_setting(&tx, KEY_OPENAI_VOICE, voice.trim())?;
        }
        if let Some(voice) = &patch.gemini_voice {
            put_setting(&tx, KEY_GEMINI_VOICE, voice.trim())?;
        }
        if let Some(host) = &patch.ollama_host {
            put_setting(&tx, KEY_OLLAMA_HOST, host.trim())?;
        }
        if let Some(model) = &patch.ollama_model {
            put_setting(&tx, KEY_OLLAMA_MODEL, model.trim())?;
        }
        if let Some(voice) = &patch.ollama_voice {
            put_setting(&tx, KEY_OLLAMA_VOICE, voice.trim())?;
        }

        if let Some(path) = &patch.active_model_path {
            match path
                .as_deref()
                .map(str::trim)
                .filter(|path| !path.is_empty())
            {
                Some(path) => put_setting(&tx, KEY_ACTIVE_MODEL_PATH, path)?,
                None => remove_setting(&tx, KEY_ACTIVE_MODEL_PATH)?,
            }
        }

        tx.commit()?;
        drop(conn);
        self.get_settings()
    }

    pub fn accept_consent(&self) -> Result<(), AppError> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        put_setting(&tx, KEY_CONSENT_ACCEPTED, "true")?;
        put_setting(&tx, KEY_CONSENT_TIMESTAMP, &utc_now())?;
        tx.commit()?;
        Ok(())
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn consent_timestamp(&self) -> Result<Option<String>, AppError> {
        let conn = self.lock();
        setting_on(&conn, KEY_CONSENT_TIMESTAMP)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn insert_voice_profile(&self, voice: NewVoiceProfile) -> Result<VoiceProfile, AppError> {
        self.insert_voice_with_id(&Uuid::new_v4().to_string(), voice)
    }

    pub fn insert_voice_with_id(
        &self,
        id: &str,
        voice: NewVoiceProfile,
    ) -> Result<VoiceProfile, AppError> {
        self.insert_voice_profile_at(id, voice, &utc_now())
    }

    fn insert_voice_profile_at(
        &self,
        id: &str,
        voice: NewVoiceProfile,
        created_at: &str,
    ) -> Result<VoiceProfile, AppError> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO voice_profiles (id, name, audio_path, ref_text, duration_sec, created_at, script_language, style_refs)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                id,
                voice.name,
                voice.audio_path,
                voice.ref_text,
                voice.duration_sec,
                created_at,
                voice.script_language.as_str(),
                "{}"
            ],
        )?;
        Ok(VoiceProfile {
            id: id.to_string(),
            name: voice.name,
            audio_path: voice.audio_path,
            ref_text: voice.ref_text,
            duration_sec: voice.duration_sec,
            created_at: created_at.to_string(),
            script_language: voice.script_language,
            style_refs: BTreeMap::new(),
        })
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn list_voice_profiles(&self) -> Result<Vec<VoiceProfile>, AppError> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, name, audio_path, ref_text, duration_sec, created_at, script_language, style_refs
             FROM voice_profiles
             ORDER BY created_at DESC",
        )?;
        let profiles = stmt
            .query_map([], map_voice)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(profiles)
    }

    pub fn get_voice_profile(&self, id: &str) -> Result<Option<VoiceProfile>, AppError> {
        let conn = self.lock();
        let profile = conn
            .query_row(
                "SELECT id, name, audio_path, ref_text, duration_sec, created_at, script_language, style_refs
                 FROM voice_profiles WHERE id = ?1",
                params![id],
                map_voice,
            )
            .optional()?;
        Ok(profile)
    }

    pub fn upsert_voice_style_ref(
        &self,
        voice_id: &str,
        delivery: &str,
        style: StyleRef,
    ) -> Result<VoiceProfile, AppError> {
        let delivery = normalize_style_delivery(delivery)?;
        let mut profile = self
            .get_voice_profile(voice_id)?
            .ok_or_else(|| AppError::io("Choose a voice profile."))?;
        profile.style_refs.insert(delivery, style);
        self.write_style_refs(voice_id, &profile.style_refs)?;
        Ok(profile)
    }

    pub fn clear_voice_style_ref(
        &self,
        voice_id: &str,
        delivery: &str,
    ) -> Result<(VoiceProfile, Option<String>), AppError> {
        let delivery = normalize_style_delivery(delivery)?;
        let mut profile = self
            .get_voice_profile(voice_id)?
            .ok_or_else(|| AppError::io("Choose a voice profile."))?;
        let removed = profile
            .style_refs
            .remove(&delivery)
            .map(|style| style.audio_path);
        self.write_style_refs(voice_id, &profile.style_refs)?;
        Ok((profile, removed))
    }

    fn write_style_refs(
        &self,
        voice_id: &str,
        style_refs: &BTreeMap<String, StyleRef>,
    ) -> Result<(), AppError> {
        let json = serde_json::to_string(style_refs).map_err(|_| AppError::db("style refs"))?;
        let conn = self.lock();
        let updated = conn.execute(
            "UPDATE voice_profiles SET style_refs = ?1 WHERE id = ?2",
            params![json, voice_id],
        )?;
        if updated == 0 {
            return Err(AppError::io("Choose a voice profile."));
        }
        Ok(())
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn delete_voice_profile(&self, id: &str) -> Result<Option<DeletedVoice>, AppError> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let row: Option<(String, String)> = tx
            .query_row(
                "SELECT audio_path, style_refs FROM voice_profiles WHERE id = ?1",
                params![id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((audio_path, style_refs_json)) = row else {
            return Ok(None);
        };
        let style_audio_paths = parse_style_refs(&style_refs_json)
            .into_values()
            .map(|style| style.audio_path)
            .collect::<Vec<_>>();
        let mut stmt =
            tx.prepare("SELECT audio_path FROM generations WHERE voice_profile_id = ?1")?;
        let generation_audio_paths = stmt
            .query_map(params![id], |row| row.get(0))?
            .collect::<Result<Vec<String>, _>>()?;
        drop(stmt);
        tx.execute("DELETE FROM voice_profiles WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(Some(DeletedVoice {
            audio_path,
            style_audio_paths,
            generation_audio_paths,
        }))
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn insert_generation(
        &self,
        generation: NewGeneration,
    ) -> Result<GenerationRecord, AppError> {
        self.insert_generation_at(generation, &utc_now())
    }

    fn insert_generation_at(
        &self,
        generation: NewGeneration,
        created_at: &str,
    ) -> Result<GenerationRecord, AppError> {
        let id = Uuid::new_v4().to_string();
        let conn = self.lock();
        conn.execute(
            "INSERT INTO generations (
                id, voice_profile_id, input_text, normalized_text, audio_path,
                duration_sec, generation_time_ms, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                id,
                generation.voice_profile_id,
                generation.input_text,
                generation.normalized_text,
                generation.audio_path,
                generation.duration_sec,
                generation.generation_time_ms,
                created_at
            ],
        )?;
        Ok(GenerationRecord {
            id,
            voice_profile_id: generation.voice_profile_id,
            input_text: generation.input_text,
            normalized_text: generation.normalized_text,
            audio_path: generation.audio_path,
            duration_sec: generation.duration_sec,
            generation_time_ms: generation.generation_time_ms,
            created_at: created_at.to_string(),
        })
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn list_generations(&self, limit: i64) -> Result<Vec<GenerationRecord>, AppError> {
        let limit = limit.max(0);
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, voice_profile_id, input_text, normalized_text, audio_path,
                    duration_sec, generation_time_ms, created_at
             FROM generations
             ORDER BY created_at DESC
             LIMIT ?1",
        )?;
        let records = stmt
            .query_map(params![limit], map_generation)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(records)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn delete_generation(&self, id: &str) -> Result<Option<String>, AppError> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let audio_path: Option<String> = tx
            .query_row(
                "SELECT audio_path FROM generations WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()?;
        if audio_path.is_some() {
            tx.execute("DELETE FROM generations WHERE id = ?1", params![id])?;
        }
        tx.commit()?;
        Ok(audio_path)
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

fn utc_now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn setting_on(conn: &Connection, key: &str) -> Result<Option<String>, AppError> {
    let value = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()?;
    Ok(value)
}

fn migrate(conn: &Connection) -> Result<(), AppError> {
    let mut stmt = conn.prepare("PRAGMA table_info(voice_profiles)")?;
    let mut rows = stmt.query([])?;
    let mut has_language = false;
    let mut has_style_refs = false;
    while let Some(row) = rows.next()? {
        let name: String = row.get(1)?;
        if name == "script_language" {
            has_language = true;
        }
        if name == "style_refs" {
            has_style_refs = true;
        }
    }
    if !has_language {
        conn.execute(
            "ALTER TABLE voice_profiles ADD COLUMN script_language TEXT NOT NULL DEFAULT 'ta'",
            [],
        )?;
    }
    if !has_style_refs {
        conn.execute(
            "ALTER TABLE voice_profiles ADD COLUMN style_refs TEXT NOT NULL DEFAULT '{}'",
            [],
        )?;
    }
    Ok(())
}

/// Deliveries that can carry a style take. Also used to build file names,
/// so anything outside this list must be rejected before touching disk.
pub const STYLE_DELIVERIES: [&str; 6] = ["excited", "calm", "firm", "warm", "quiet", "urgent"];

pub fn normalize_style_delivery(delivery: &str) -> Result<String, AppError> {
    let delivery = delivery.trim().to_ascii_lowercase();
    if STYLE_DELIVERIES.contains(&delivery.as_str()) {
        Ok(delivery)
    } else {
        Err(AppError::io("Choose a valid delivery style for this take."))
    }
}

fn parse_style_refs(raw: &str) -> BTreeMap<String, StyleRef> {
    serde_json::from_str(raw).unwrap_or_default()
}

fn put_setting(conn: &Connection, key: &str, value: &str) -> Result<(), AppError> {
    conn.execute(
        "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

fn remove_setting(conn: &Connection, key: &str) -> Result<(), AppError> {
    conn.execute("DELETE FROM app_settings WHERE key = ?1", params![key])?;
    Ok(())
}

fn map_voice(row: &rusqlite::Row<'_>) -> rusqlite::Result<VoiceProfile> {
    let style_refs_raw: String = row.get(7).unwrap_or_else(|_| "{}".into());
    Ok(VoiceProfile {
        id: row.get(0)?,
        name: row.get(1)?,
        audio_path: row.get(2)?,
        ref_text: row.get(3)?,
        duration_sec: row.get(4)?,
        created_at: row.get(5)?,
        script_language: ScriptLanguage::parse(&row.get::<_, String>(6)?).unwrap_or(ScriptLanguage::Ta),
        style_refs: parse_style_refs(&style_refs_raw),
    })
}

fn map_generation(row: &rusqlite::Row<'_>) -> rusqlite::Result<GenerationRecord> {
    Ok(GenerationRecord {
        id: row.get(0)?,
        voice_profile_id: row.get(1)?,
        input_text: row.get(2)?,
        normalized_text: row.get(3)?,
        audio_path: row.get(4)?,
        duration_sec: row.get(5)?,
        generation_time_ms: row.get(6)?,
        created_at: row.get(7)?,
    })
}

#[cfg(test)]
pub fn temp_database() -> (Database, PathBuf) {
    let dir = std::env::temp_dir().join(format!("kuralstudio-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let db = Database::open(dir.join("kuralstudio.db")).expect("open db");
    (db, dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::DateTime;
    use std::path::PathBuf;

    fn cleanup(dir: PathBuf) {
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn fresh_database_uses_setting_defaults() {
        let (db, dir) = temp_database();
        let settings = db.get_settings().unwrap();
        assert_eq!(
            settings,
            AppSettings {
                consent_accepted: false,
                compute_device: ComputeDevice::Auto,
                idle_unload_minutes: 10,
                ui_language: UiLanguage::En,
                normalize_numbers: true,
                tanglish_assist: true,
                tts_provider: TtsProvider::Local,
                openai_voice: "nova".into(),
                gemini_voice: "Kore".into(),
                ollama_host: "http://127.0.0.1:11434".into(),
                ollama_model: "phonon".into(),
                ollama_voice: "Zoey".into(),
                active_model_path: None,
            }
        );
        drop(db);
        cleanup(dir);
    }

    #[test]
    fn partial_settings_round_trip_and_reopen() {
        let (db, dir) = temp_database();
        let path = dir.join("kuralstudio.db");
        let updated = db
            .update_settings(&SettingsPatch {
                ui_language: Some("ta".into()),
                normalize_numbers: Some(false),
                active_model_path: Some(Some("/Users/me/models/indicf5".into())),
                ..SettingsPatch::default()
            })
            .unwrap();
        assert_eq!(updated.ui_language, UiLanguage::Ta);
        assert!(!updated.normalize_numbers);
        assert_eq!(updated.compute_device, ComputeDevice::Auto);
        assert_eq!(updated.idle_unload_minutes, 10);
        assert!(!updated.consent_accepted);
        assert_eq!(
            updated.active_model_path.as_deref(),
            Some("/Users/me/models/indicf5")
        );

        let cleared = db
            .update_settings(&SettingsPatch {
                active_model_path: Some(None),
                idle_unload_minutes: Some(0),
                ..SettingsPatch::default()
            })
            .unwrap();
        assert_eq!(cleared.active_model_path, None);
        assert_eq!(cleared.idle_unload_minutes, 0);
        assert_eq!(cleared.ui_language, UiLanguage::Ta);

        drop(db);
        let reopened = Database::open(&path).unwrap();
        let persisted = reopened.get_settings().unwrap();
        assert_eq!(persisted.ui_language, UiLanguage::Ta);
        assert!(!persisted.normalize_numbers);
        assert_eq!(persisted.idle_unload_minutes, 0);
        assert_eq!(persisted.active_model_path, None);
        drop(reopened);
        cleanup(dir);
    }

    #[test]
    fn invalid_settings_are_rejected() {
        let (db, dir) = temp_database();
        let device = db
            .update_settings(&SettingsPatch {
                compute_device: Some("gpu".into()),
                ..SettingsPatch::default()
            })
            .unwrap_err();
        assert_eq!(device.code(), "IO_ERROR");

        let language = db
            .update_settings(&SettingsPatch {
                ui_language: Some("fr".into()),
                ..SettingsPatch::default()
            })
            .unwrap_err();
        assert_eq!(language.code(), "IO_ERROR");

        let idle = db
            .update_settings(&SettingsPatch {
                idle_unload_minutes: Some(-1),
                ..SettingsPatch::default()
            })
            .unwrap_err();
        assert_eq!(idle.code(), "IO_ERROR");

        let settings = db.get_settings().unwrap();
        assert_eq!(settings.compute_device, ComputeDevice::Auto);
        assert_eq!(settings.ui_language, UiLanguage::En);
        drop(db);
        cleanup(dir);
    }

    #[test]
    fn accept_consent_stores_a_utc_timestamp() {
        let (db, dir) = temp_database();
        db.accept_consent().unwrap();
        let settings = db.get_settings().unwrap();
        assert!(settings.consent_accepted);
        let stamp = db.consent_timestamp().unwrap().expect("timestamp");
        DateTime::parse_from_rfc3339(&stamp).expect("iso-8601");
        assert!(stamp.ends_with('Z'));
        drop(db);
        cleanup(dir);
    }

    #[test]
    fn style_delivery_rejects_paths_and_unknown_names() {
        assert_eq!(normalize_style_delivery(" Excited ").unwrap(), "excited");
        for bad in ["", "normal", "../../x", "..\\x", "calm/../x", "c:alm"] {
            assert!(normalize_style_delivery(bad).is_err(), "{bad} should be rejected");
        }
    }

    #[test]
    fn style_refs_round_trip_and_clear() {
        let (db, dir) = temp_database();
        let voice = db
            .insert_voice_profile(NewVoiceProfile {
                name: "style".into(),
                audio_path: "/voices/base.wav".into(),
                ref_text: "வணக்கம்".into(),
                duration_sec: 5.0,
                script_language: ScriptLanguage::Ta,
            })
            .unwrap();
        assert!(voice.style_refs.is_empty());
        let updated = db
            .upsert_voice_style_ref(
                &voice.id,
                "excited",
                StyleRef {
                    audio_path: "/voices/excited.wav".into(),
                    ref_text: "சந்தோஷம்".into(),
                    duration_sec: 6.0,
                },
            )
            .unwrap();
        assert_eq!(updated.style_refs["excited"].audio_path, "/voices/excited.wav");
        let (cleared, removed) = db.clear_voice_style_ref(&voice.id, "excited").unwrap();
        assert!(cleared.style_refs.is_empty());
        assert_eq!(removed.as_deref(), Some("/voices/excited.wav"));
        drop(db);
        cleanup(dir);
    }

    #[test]
    fn voice_and_generation_crud_orders_newest_first_and_cascades() {
        let (db, dir) = temp_database();
        let stamped = db
            .insert_voice_profile(NewVoiceProfile {
                name: "சோதனை".into(),
                audio_path: "/voices/stamped.wav".into(),
                ref_text: "சோதனை குரல்".into(),
                duration_sec: 5.0,
                script_language: ScriptLanguage::Ta,
            })
            .unwrap();
        let spoken = db
            .insert_generation(NewGeneration {
                voice_profile_id: stamped.id.clone(),
                input_text: "வணக்கம்".into(),
                normalized_text: "வணக்கம்".into(),
                audio_path: "/outputs/stamped.wav".into(),
                duration_sec: 1.0,
                generation_time_ms: 500,
            })
            .unwrap();
        assert!(spoken.created_at.ends_with('Z'));
        db.delete_generation(&spoken.id).unwrap();
        db.delete_voice_profile(&stamped.id).unwrap();

        let older = db
            .insert_voice_profile_at(
                "older",
                NewVoiceProfile {
                    name: "அம்மா".into(),
                    audio_path: "/voices/older.wav".into(),
                    ref_text: "வணக்கம்".into(),
                    duration_sec: 6.5,
                    script_language: ScriptLanguage::Ta,
                },
                "2026-01-01T00:00:00.000Z",
            )
            .unwrap();
        let newer = db
            .insert_voice_profile_at(
                "newer",
                NewVoiceProfile {
                    name: "நானே".into(),
                    audio_path: "/voices/newer.wav".into(),
                    ref_text: "यह मेरी आवाज़ है".into(),
                    duration_sec: 8.0,
                    script_language: ScriptLanguage::Hi,
                },
                "2026-02-01T00:00:00.000Z",
            )
            .unwrap();

        let voices = db.list_voice_profiles().unwrap();
        assert_eq!(voices[0].id, newer.id);
        assert_eq!(voices[0].script_language, ScriptLanguage::Hi);
        assert_eq!(voices[1].name, "அம்மா");
        assert_eq!(voices[1].script_language, ScriptLanguage::Ta);

        let first = db
            .insert_generation_at(
                NewGeneration {
                    voice_profile_id: newer.id.clone(),
                    input_text: "வணக்கம்".into(),
                    normalized_text: "வணக்கம்".into(),
                    audio_path: "/outputs/first.wav".into(),
                    duration_sec: 1.2,
                    generation_time_ms: 900,
                },
                "2026-02-02T00:00:00.000Z",
            )
            .unwrap();
        let second = db
            .insert_generation_at(
                NewGeneration {
                    voice_profile_id: newer.id.clone(),
                    input_text: "20".into(),
                    normalized_text: "இருபது".into(),
                    audio_path: "/outputs/second.wav".into(),
                    duration_sec: 1.4,
                    generation_time_ms: 1100,
                },
                "2026-02-03T00:00:00.000Z",
            )
            .unwrap();

        let recent = db.list_generations(1).unwrap();
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].id, second.id);
        assert_eq!(recent[0].normalized_text, "இருபது");

        let removed = db.delete_generation(&first.id).unwrap().unwrap();
        assert_eq!(removed, "/outputs/first.wav");
        assert!(db.delete_generation(&first.id).unwrap().is_none());

        let deleted = db.delete_voice_profile(&newer.id).unwrap().unwrap();
        assert_eq!(deleted.audio_path, "/voices/newer.wav");
        assert_eq!(
            deleted.generation_audio_paths,
            vec!["/outputs/second.wav".to_string()]
        );
        assert!(db.list_generations(10).unwrap().is_empty());
        assert_eq!(db.list_voice_profiles().unwrap().len(), 1);
        assert!(db.delete_voice_profile(&older.id).unwrap().is_some());
        assert!(db.list_voice_profiles().unwrap().is_empty());
        drop(db);
        cleanup(dir);
    }

    #[test]
    fn settings_patch_distinguishes_missing_and_null_model_path() {
        let missing: SettingsPatch = serde_json::from_str(r#"{"uiLanguage":"ta"}"#).unwrap();
        assert_eq!(missing.ui_language.as_deref(), Some("ta"));
        assert!(missing.active_model_path.is_none());

        let cleared: SettingsPatch = serde_json::from_str(r#"{"activeModelPath":null}"#).unwrap();
        assert_eq!(cleared.active_model_path, Some(None));

        let set: SettingsPatch =
            serde_json::from_str(r#"{"activeModelPath":"/models/indicf5"}"#).unwrap();
        assert_eq!(set.active_model_path, Some(Some("/models/indicf5".into())));
    }

    #[test]
    fn settings_json_uses_camel_case() {
        let settings = AppSettings {
            consent_accepted: true,
            compute_device: ComputeDevice::Mps,
            idle_unload_minutes: 30,
            ui_language: UiLanguage::Ta,
            normalize_numbers: false,
            tanglish_assist: true,
            tts_provider: TtsProvider::Local,
            openai_voice: "nova".into(),
            gemini_voice: "Kore".into(),
            ollama_host: "http://127.0.0.1:11434".into(),
            ollama_model: "phonon".into(),
            ollama_voice: "Zoey".into(),
            active_model_path: None,
        };
        let value = serde_json::to_value(settings).unwrap();
        assert_eq!(value["consentAccepted"], true);
        assert_eq!(value["computeDevice"], "mps");
        assert_eq!(value["idleUnloadMinutes"], 30);
        assert_eq!(value["uiLanguage"], "ta");
        assert_eq!(value["normalizeNumbers"], false);
        assert_eq!(value["tanglishAssist"], true);
        assert_eq!(value["ttsProvider"], "local");
        assert!(value["activeModelPath"].is_null());
    }
}
