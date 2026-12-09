//! First-run setup: computer checks, installing the voice engine runtime,
//! and a diagnostics report people can paste into a bug report.

use std::path::Path;
use std::sync::atomic::Ordering;

use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::downloader::{self, ModelStatusState};
use crate::error::AppError;
use crate::runtime::{self, RuntimeStatus};
use crate::state::AppState;
use crate::system;

const INDICF5_BYTES: u64 = 1_500_000_000;
const DICTATION_BYTES: u64 = 1_650_000_000;
/// Breathing room so the disk is never filled to the last byte.
const MARGIN_BYTES: u64 = 500_000_000;
const MIN_MACOS_MAJOR: u32 = 14;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckLevel {
    Ok,
    Warn,
    Block,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreflightCheck {
    pub id: &'static str,
    pub level: CheckLevel,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preflight {
    pub os: String,
    pub os_version: String,
    pub arch: String,
    pub ram_bytes: u64,
    pub free_disk_bytes: u64,
    pub needed_disk_bytes: u64,
    pub checks: Vec<PreflightCheck>,
}

fn runtime_needed(app: &AppHandle) -> bool {
    !crate::engine::sidecar::has_builtin_engine(app)
}

fn model_ready(state: &AppState) -> bool {
    let path = state
        .db
        .get_settings()
        .ok()
        .and_then(|settings| settings.active_model_path)
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| state.model_dir());
    downloader::inspect_directory(&path).0 == ModelStatusState::Ready
}

fn dictation_ready(state: &AppState) -> bool {
    downloader::inspect_directory(&state.app_data.join("models").join("whisper")).0 == ModelStatusState::Ready
}

#[tauri::command]
pub fn get_preflight(app: AppHandle, state: State<'_, AppState>) -> Preflight {
    let os = system::os_name().to_string();
    let os_version = system::os_version();
    let arch = system::arch();
    let ram = system::ram_bytes();
    let free = system::free_disk_bytes(&state.app_data);
    let needs_runtime = runtime_needed(&app) && runtime::ready_python(&state.app_data).is_none();
    let mut need = 0u64;
    if needs_runtime {
        need += runtime::RUNTIME_PEAK_BYTES;
    }
    if !model_ready(&state) {
        need += INDICF5_BYTES;
    }
    let need_core = if need > 0 { need + MARGIN_BYTES } else { 0 };
    let mut checks = Vec::new();
    let gb = |bytes: u64| format!("{:.1} GB", bytes as f64 / 1e9);

    // Can this computer run the local engine at all?
    let platform = if os == "macOS" && arch != "aarch64" {
        (CheckLevel::Block, "This Mac has an Intel processor. The offline voice engine needs Apple Silicon (M1 or newer). You can still use cloud voices (OpenAI or Gemini) from Settings.".to_string())
    } else if os == "macOS"
        && os_version
            .split('.')
            .next()
            .and_then(|major| major.parse::<u32>().ok())
            .is_some_and(|major| major < MIN_MACOS_MAJOR)
    {
        (CheckLevel::Block, format!("macOS {os_version} is too old for the voice engine. Update to macOS {MIN_MACOS_MAJOR} (Sonoma) or newer in System Settings → General → Software Update."))
    } else if os == "Windows" && arch != "x86_64" {
        (CheckLevel::Warn, "This is an ARM Windows PC. The voice engine runs in x64 emulation and will be slow.".to_string())
    } else if !runtime::supported() && runtime_needed(&app) {
        (CheckLevel::Block, "The offline voice engine is not available for this system.".to_string())
    } else {
        (CheckLevel::Ok, format!("{os} {os_version} on {arch}").trim().to_string())
    };
    checks.push(PreflightCheck { id: "platform", level: platform.0, message: platform.1 });

    let memory = if ram == 0 {
        (CheckLevel::Ok, "Memory size unknown".to_string())
    } else if ram < 8_000_000_000 {
        (CheckLevel::Warn, format!("{} of memory. The voice engine needs about 4 GB free while it speaks; close other apps, and expect it to be slow.", gb(ram)))
    } else {
        (CheckLevel::Ok, format!("{} of memory", gb(ram)))
    };
    checks.push(PreflightCheck { id: "memory", level: memory.0, message: memory.1 });

    let disk = if !system::writable(&state.app_data) {
        (CheckLevel::Block, "Kural Studio cannot save files in its data folder. Check the folder permissions or security software.".to_string())
    } else if free > 0 && free < need_core {
        (CheckLevel::Block, format!("Setup needs {} free but only {} is available. Free up {} and check again.", gb(need_core), gb(free), gb(need_core - free)))
    } else if free > 0 && !dictation_ready(&state) && free < need_core + DICTATION_BYTES {
        (CheckLevel::Warn, format!("{} free: enough for the voice engine, but dictation needs another {}.", gb(free), gb(DICTATION_BYTES)))
    } else {
        (CheckLevel::Ok, format!("{} free", gb(free)))
    };
    checks.push(PreflightCheck { id: "disk", level: disk.0, message: disk.1 });

    Preflight {
        os,
        os_version,
        arch,
        ram_bytes: ram,
        free_disk_bytes: free,
        needed_disk_bytes: need_core,
        checks,
    }
}

#[tauri::command]
pub fn get_runtime_status(app: AppHandle, state: State<'_, AppState>) -> RuntimeStatus {
    runtime::status(
        &state.app_data,
        runtime_needed(&app),
        state.runtime_installing.load(Ordering::SeqCst),
    )
}

/// Install the voice engine runtime; with `repair`, reinstall it from scratch.
#[tauri::command]
pub async fn install_engine_runtime(
    app: AppHandle,
    state: State<'_, AppState>,
    repair: Option<bool>,
) -> Result<RuntimeStatus, AppError> {
    if state.runtime_installing.swap(true, Ordering::SeqCst) {
        return Err(AppError::io("The voice engine is already being installed."));
    }
    let cancel = state.begin_runtime_install();
    let _awake = crate::keep_awake::KeepAwake::start();
    // A running engine may hold files open (Windows) and would keep using the
    // old interpreter; stop it first. It starts again on its next use.
    let _ = state.engine.unload().await;
    let script = crate::engine::worker_script(&app);
    let outcome = runtime::install(&app, &state.app_data, &script, repair.unwrap_or(false), &cancel).await;
    state.finish_runtime_install();
    state.runtime_installing.store(false, Ordering::SeqCst);
    if let Err(error) = &outcome {
        if !matches!(error, AppError::DownloadCancelled) {
            state.note_error("engine install", &error.to_string());
        }
    }
    outcome?;
    if model_ready(&state) {
        crate::engine::spawn_preload(app.clone());
    }
    Ok(get_runtime_status(app.clone(), app.state::<AppState>()))
}

#[tauri::command]
pub fn cancel_engine_runtime(state: State<'_, AppState>) {
    state.cancel_runtime_install();
}

/// True until the engine has loaded once for this app version: the first
/// load can take a couple of minutes while the OS checks the new files.
#[tauri::command]
pub fn is_first_engine_load(state: State<'_, AppState>) -> bool {
    !crate::engine::warm_marker(&state.app_data).exists()
}

/// Plain-text report for support. Never includes tokens, keys, voice audio,
/// scripts or the user's name: home folders are shown as `~`.
#[tauri::command]
pub fn get_diagnostics(app: AppHandle, state: State<'_, AppState>) -> String {
    let preflight = get_preflight(app.clone(), app.state::<AppState>());
    let runtime = get_runtime_status(app.clone(), app.state::<AppState>());
    let settings = state.db.get_settings().ok();
    let model_path = settings
        .as_ref()
        .and_then(|settings| settings.active_model_path.clone())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| state.model_dir());
    let (model_state, model_size) = downloader::inspect_directory(&model_path);
    let (dictation_state, _) = downloader::inspect_directory(&state.app_data.join("models").join("whisper"));
    let engine_source = if crate::engine::sidecar::has_builtin_engine(&app) {
        "built-in"
    } else if runtime::ready_python(&state.app_data).is_some() {
        "installed runtime"
    } else {
        "not installed"
    };
    let mut lines = vec![
        format!("Kural Studio {}", app.package_info().version),
        format!("System: {} {} ({})", preflight.os, preflight.os_version, preflight.arch),
        format!("Memory: {:.1} GB · Free disk: {:.1} GB", preflight.ram_bytes as f64 / 1e9, preflight.free_disk_bytes as f64 / 1e9),
    ];
    for check in &preflight.checks {
        lines.push(format!("Check {}: {:?} — {}", check.id, check.level, check.message));
    }
    lines.push(format!("Engine: {engine_source} · runtime {:?} ({})", runtime.state, runtime.runtime_id));
    lines.push(format!("First engine load pending: {}", !crate::engine::warm_marker(&state.app_data).exists()));
    lines.push(format!("Voice model: {:?}, {:.2} GB at {}", model_state, model_size as f64 / 1e9, redact(&model_path)));
    lines.push(format!("Dictation model: {dictation_state:?}"));
    lines.push(format!("Hugging Face token saved: {}", if crate::keychain::has_hf_token().unwrap_or(false) { "yes" } else { "no" }));
    if let Some(settings) = &settings {
        lines.push(format!("Provider: {:?} · Device: {}", settings.tts_provider, settings.compute_device.as_str()));
    }
    lines.push(format!("Downloading now: {} · Installing now: {}", state.download_active.load(Ordering::SeqCst), state.runtime_installing.load(Ordering::SeqCst)));
    let errors = state.recent_errors();
    if errors.is_empty() {
        lines.push("Recent errors: none".into());
    } else {
        lines.push("Recent errors:".into());
        lines.extend(errors.iter().map(|error| format!("  {error}")));
    }
    lines.join("\n")
}

fn redact(path: &Path) -> String {
    let text = path.to_string_lossy().to_string();
    match std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) {
        Some(home) if !home.is_empty() => text.replace(&*home.to_string_lossy(), "~"),
        _ => text,
    }
}
