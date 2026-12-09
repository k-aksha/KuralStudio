use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use crate::error::AppError;

pub mod cloud;
pub mod sidecar;

#[derive(Debug, Clone, Copy)]
pub struct SynthOptions {
    pub speed: f64,
    pub cfg_strength: f64,
    pub post_gain: f64,
}

impl Default for SynthOptions {
    fn default() -> Self {
        Self {
            speed: 1.0,
            cfg_strength: 2.0,
            post_gain: 1.0,
        }
    }
}

#[async_trait]
pub trait TtsEngine: Send + Sync {
    async fn ensure_loaded(&self, model_dir: &Path, device: &str) -> Result<(), AppError>;
    async fn synthesize_chunk(
        &self,
        text: &str,
        ref_audio_path: &Path,
        ref_text: &str,
        output_wav_path: &Path,
        options: SynthOptions,
    ) -> Result<f64, AppError>;
    /// Speech-to-text for dictation (Whisper in the same worker).
    async fn transcribe(
        &self,
        _model_dir: &Path,
        _audio_path: &Path,
        _language: &str,
    ) -> Result<String, AppError> {
        Err(AppError::io("Dictation is not available in this engine."))
    }
    async fn unload(&self) -> Result<(), AppError>;
    async fn shutdown(&self) -> Result<(), AppError>;
    async fn cancel(&self) -> Result<(), AppError>;
    fn is_loaded(&self) -> bool;
    fn device_name(&self) -> String {
        "cpu".into()
    }
}

pub struct JobControl {
    gate: tokio::sync::Mutex<()>,
    last_used: Mutex<Instant>,
    running: AtomicBool,
    cancel: Mutex<Option<CancellationToken>>,
}

pub struct JobGuard<'a> {
    control: &'a JobControl,
    _guard: tokio::sync::MutexGuard<'a, ()>,
}

impl JobControl {
    pub fn new() -> Self {
        Self {
            gate: tokio::sync::Mutex::new(()),
            last_used: Mutex::new(Instant::now()),
            running: AtomicBool::new(false),
            cancel: Mutex::new(None),
        }
    }

    pub async fn try_begin(&self) -> Result<JobGuard<'_>, AppError> {
        let guard = self.gate.try_lock().map_err(|_| AppError::EngineBusy)?;
        self.running.store(true, Ordering::SeqCst);
        self.touch();
        let token = CancellationToken::new();
        *self.cancel_lock() = Some(token);
        Ok(JobGuard {
            control: self,
            _guard: guard,
        })
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn touch(&self) {
        if let Ok(mut instant) = self.last_used.lock() {
            *instant = Instant::now();
        }
    }

    pub fn idle_for(&self) -> Duration {
        self.last_used
            .lock()
            .map(|instant| instant.elapsed())
            .unwrap_or(Duration::ZERO)
    }

    pub fn cancel_generation(&self) {
        if let Some(token) = self.cancel_lock().as_ref() {
            token.cancel();
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel_lock()
            .as_ref()
            .map(|token| token.is_cancelled())
            .unwrap_or(false)
    }

    fn cancel_lock(&self) -> std::sync::MutexGuard<'_, Option<CancellationToken>> {
        self.cancel
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Drop for JobGuard<'_> {
    fn drop(&mut self) {
        self.control.running.store(false, Ordering::SeqCst);
        self.control.touch();
        *self.control.cancel_lock() = None;
    }
}

/// Exists once the engine has loaded at least once for this app and runtime
/// version. Until then, the first load can take minutes (the OS scans the
/// freshly installed engine files) and the UI says so.
pub fn warm_marker(app_data: &Path) -> PathBuf {
    app_data.join("cache").join(format!(
        "engine-warm-{}-{}",
        env!("CARGO_PKG_VERSION"),
        crate::runtime::runtime_id()
    ))
}

#[derive(Debug, Clone, Serialize)]
pub struct EngineStatusEvent {
    pub status: String,
    pub device: String,
}

pub fn spawn_idle_watchdog(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(60));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tick.tick().await;
            let state = app.state::<crate::state::AppState>();
            let minutes = state
                .db
                .get_settings()
                .map(|settings| settings.idle_unload_minutes)
                .unwrap_or(10);
            let running = state.jobs.is_running();
            let idle = state.jobs.idle_for();
            let loaded = state.engine.is_loaded();
            let engine = Arc::clone(&state.engine);
            drop(state);
            if minutes <= 0 || running || !loaded {
                continue;
            }
            if idle < Duration::from_secs((minutes as u64).saturating_mul(60)) {
                continue;
            }
            if engine.unload().await.is_ok() {
                let _ = app.emit(
                    "engine-status",
                    EngineStatusEvent {
                        status: "unloaded".into(),
                        device: String::new(),
                    },
                );
            }
        }
    });
}

/// Warm the local model in the background at startup so the first Generate
/// does not wait on a cold load. The worker ignores repeat loads, so a job that
/// starts mid-preload just waits for the same load instead of doing it twice.
pub fn spawn_preload(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let state = app.state::<crate::state::AppState>();
        let Ok(settings) = state.db.get_settings() else {
            return;
        };
        if !settings.consent_accepted || settings.tts_provider.is_cloud() {
            return;
        }
        let Some(model_path) = settings.active_model_path.clone() else {
            return;
        };
        let (model_state, _) =
            crate::downloader::inspect_directory(std::path::Path::new(&model_path));
        if model_state != crate::downloader::ModelStatusState::Ready {
            return;
        }
        let engine = Arc::clone(&state.engine);
        let device = settings.compute_device.as_str().to_string();
        drop(state);
        let _ = app.emit(
            "engine-status",
            EngineStatusEvent {
                status: "loading".into(),
                device: device.clone(),
            },
        );
        let status = match engine.ensure_loaded(std::path::Path::new(&model_path), &device).await {
            Ok(()) => "ready",
            Err(_) => "unloaded",
        };
        app.state::<crate::state::AppState>().jobs.touch();
        let _ = app.emit(
            "engine-status",
            EngineStatusEvent {
                status: status.into(),
                device: engine.device_name(),
            },
        );
    });
}

pub struct NullEngine;

#[async_trait]
impl TtsEngine for NullEngine {
    async fn ensure_loaded(&self, _model_dir: &Path, _device: &str) -> Result<(), AppError> {
        Ok(())
    }

    async fn synthesize_chunk(
        &self,
        _text: &str,
        _ref_audio_path: &Path,
        _ref_text: &str,
        output_wav_path: &Path,
        _options: SynthOptions,
    ) -> Result<f64, AppError> {
        if let Some(parent) = output_wav_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(output_wav_path, b"")?;
        Ok(0.0)
    }

    async fn unload(&self) -> Result<(), AppError> {
        Ok(())
    }

    async fn shutdown(&self) -> Result<(), AppError> {
        Ok(())
    }

    async fn cancel(&self) -> Result<(), AppError> {
        Ok(())
    }

    fn is_loaded(&self) -> bool {
        false
    }
}

type CallReply = oneshot::Sender<Result<serde_json::Value, AppError>>;

pub enum ActorMsg {
    Call {
        body: serde_json::Value,
        reply: CallReply,
    },
    Cancel,
    /// Stop the worker process now, which hands all of its memory back to the
    /// system. The next call starts a fresh one.
    Stop { done: oneshot::Sender<()> },
    /// Stop the worker and end the actor for good (the app is quitting).
    Shutdown { done: oneshot::Sender<()> },
}

pub fn worker_python(script: &Path) -> PathBuf {
    let mut dir = script.parent().map(|path| path.to_path_buf());
    for _ in 0..6 {
        let Some(current) = dir.as_ref() else {
            break;
        };
        for venv in [current.join(".venv"), current.join("sidecar").join(".venv")] {
            let candidate = venv_python(&venv);
            if candidate.is_file() {
                return candidate;
            }
        }
        dir = current.parent().map(|path| path.to_path_buf());
    }
    // On Windows `python3` is usually the Microsoft Store alias; `python` is the real one.
    PathBuf::from(if cfg!(windows) { "python" } else { "python3" })
}

/// Interpreter inside a venv: `Scripts\python.exe` on Windows, `bin/python` elsewhere.
fn venv_python(venv: &Path) -> PathBuf {
    if cfg!(windows) {
        venv.join("Scripts").join("python.exe")
    } else {
        venv.join("bin").join("python")
    }
}

pub fn worker_script<R: Runtime>(app: &AppHandle<R>) -> PathBuf {
    // Dev builds copy resources into target/debug and would keep a stale worker.
    // Prefer the live sidecar script whenever we are running a debug binary.
    // (Compiled out of release builds, so they carry no build-machine paths.)
    #[cfg(debug_assertions)]
    {
        let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../sidecar/tts_worker.py");
        if source.is_file() {
            return source;
        }
    }
    // The bundled worker; if it is missing, the engine reports that path when it fails to start.
    app.path()
        .resource_dir()
        .map(|resource| resource.join("tts_worker.py"))
        .unwrap_or_else(|_| PathBuf::from("tts_worker.py"))
}

pub async fn call_engine(
    tx: &mpsc::Sender<ActorMsg>,
    body: serde_json::Value,
) -> Result<serde_json::Value, AppError> {
    let (reply_tx, reply_rx) = oneshot::channel();
    tx.send(ActorMsg::Call {
        body,
        reply: reply_tx,
    })
    .await
    .map_err(|_| AppError::EngineCrashed("The voice engine is not running.".into()))?;
    reply_rx
        .await
        .map_err(|_| AppError::EngineCrashed("The voice engine stopped.".into()))?
}
