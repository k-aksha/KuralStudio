use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use serde_json::{json, Value};
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_shell::process::{CommandChild, CommandEvent};
use tauri_plugin_shell::ShellExt;
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;

use super::{call_engine, worker_python, worker_script, ActorMsg, SynthOptions, TtsEngine};
use crate::error::AppError;

struct LiveProcess {
    child: CommandChild,
    events: tauri::async_runtime::Receiver<CommandEvent>,
}

impl LiveProcess {
    /// Kill the worker. Dropping a CommandChild only closes its pipes, which
    /// leaves the process running until it notices, so always do this when a
    /// worker is let go.
    fn stop(self) {
        let _ = self.child.kill();
    }
}

pub struct SidecarEngine {
    tx: mpsc::Sender<ActorMsg>,
    loaded: Arc<AtomicBool>,
    device_used: Arc<Mutex<String>>,
    /// Written after the first successful load of this app + runtime version,
    /// so the UI can say "first time only" while the OS scans new files.
    warm_marker: Option<PathBuf>,
}

impl SidecarEngine {
    pub fn start<R: Runtime>(app: AppHandle<R>) -> Self {
        let (tx, rx) = mpsc::channel(16);
        let loaded = Arc::new(AtomicBool::new(false));
        let device_used = Arc::new(Mutex::new(String::from("cpu")));
        let loaded_flag = Arc::clone(&loaded);
        let device_flag = Arc::clone(&device_used);
        let warm_marker = app.path().app_data_dir().ok().map(|dir| super::warm_marker(&dir));
        tauri::async_runtime::spawn(async move {
            run_actor(app, rx, loaded_flag, device_flag).await;
        });
        Self {
            tx,
            loaded,
            device_used,
            warm_marker,
        }
    }

    pub fn device_used(&self) -> String {
        self.device_used
            .lock()
            .map(|device| device.clone())
            .unwrap_or_else(|_| "cpu".into())
    }
}

#[async_trait]
impl TtsEngine for SidecarEngine {
    async fn ensure_loaded(&self, model_dir: &Path, device: &str) -> Result<(), AppError> {
        let id = Uuid::new_v4().to_string();
        let response = call_engine(
            &self.tx,
            json!({
                "id": id,
                "cmd": "load",
                "model_dir": model_dir,
                "device": device,
            }),
        )
        .await?;
        ensure_ok(&response)?;
        if let Some(device) = response.get("device_used").and_then(|value| value.as_str()) {
            if let Ok(mut slot) = self.device_used.lock() {
                *slot = device.to_string();
            }
        }
        self.loaded.store(true, Ordering::SeqCst);
        if let Some(marker) = &self.warm_marker {
            if !marker.exists() {
                if let Some(parent) = marker.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::write(marker, b"");
            }
        }
        Ok(())
    }

    async fn synthesize_chunk(
        &self,
        text: &str,
        ref_audio_path: &Path,
        ref_text: &str,
        output_wav_path: &Path,
        options: SynthOptions,
    ) -> Result<f64, AppError> {
        let id = Uuid::new_v4().to_string();
        let response = call_engine(
            &self.tx,
            json!({
                "id": id,
                "cmd": "synthesize",
                "text": text,
                "ref_audio_path": ref_audio_path,
                "ref_text": ref_text,
                "output_path": output_wav_path,
                "speed": options.speed,
                "cfg_strength": options.cfg_strength,
                "post_gain": options.post_gain,
            }),
        )
        .await?;
        ensure_ok(&response)?;
        if let Some(device) = response.get("device_used").and_then(|value| value.as_str()) {
            if let Ok(mut slot) = self.device_used.lock() {
                *slot = device.to_string();
            }
        }
        Ok(response
            .get("duration_sec")
            .and_then(|value| value.as_f64())
            .unwrap_or(0.0))
    }

    async fn transcribe(
        &self,
        model_dir: &Path,
        audio_path: &Path,
        language: &str,
    ) -> Result<String, AppError> {
        let response = call_engine(
            &self.tx,
            json!({
                "id": Uuid::new_v4().to_string(),
                "cmd": "transcribe",
                "model_dir": model_dir,
                "audio_path": audio_path,
                "language": language,
            }),
        )
        .await?;
        ensure_ok(&response)?;
        // Something is resident now, so the idle watchdog may unload it later.
        self.loaded.store(true, Ordering::SeqCst);
        Ok(response
            .get("text")
            .and_then(|value| value.as_str())
            .unwrap_or("")
            .trim()
            .to_string())
    }

    /// Stops the whole worker rather than only dropping its models: the Python
    /// runtime and the GPU context alone hold over 600 MB. The next call starts
    /// a fresh worker.
    async fn unload(&self) -> Result<(), AppError> {
        let (done, finished) = oneshot::channel();
        if self.tx.send(ActorMsg::Stop { done }).await.is_ok() {
            let _ = finished.await;
        }
        self.loaded.store(false, Ordering::SeqCst);
        Ok(())
    }

    /// Stops the worker for good. Returns once the process has been killed.
    async fn shutdown(&self) -> Result<(), AppError> {
        let (done, finished) = oneshot::channel();
        if self.tx.send(ActorMsg::Shutdown { done }).await.is_ok() {
            let _ = finished.await;
        }
        self.loaded.store(false, Ordering::SeqCst);
        Ok(())
    }

    async fn cancel(&self) -> Result<(), AppError> {
        let _ = self.tx.send(ActorMsg::Cancel).await;
        Ok(())
    }

    fn is_loaded(&self) -> bool {
        self.loaded.load(Ordering::SeqCst)
    }

    fn device_name(&self) -> String {
        self.device_used()
    }
}

async fn run_actor<R: Runtime>(
    app: AppHandle<R>,
    mut rx: mpsc::Receiver<ActorMsg>,
    loaded: Arc<AtomicBool>,
    device_used: Arc<Mutex<String>>,
) {
    let mut live: Option<LiveProcess> = None;
    // Calls that arrive while another is running wait here instead of
    // failing (e.g. Generate pressed while the startup preload is loading).
    let mut queued: VecDeque<ActorMsg> = VecDeque::new();
    loop {
        let message = match queued.pop_front() {
            Some(message) => message,
            None => match rx.recv().await {
                Some(message) => message,
                None => break,
            },
        };
        match message {
            ActorMsg::Call { body, reply } => {
                if live.is_none() {
                    match spawn_worker(&app) {
                        Ok(process) => live = Some(process),
                        Err(error) => {
                            let _ = reply.send(Err(error));
                            continue;
                        }
                    }
                }
                let result = drive_call(live.as_mut().unwrap(), &mut rx, &mut queued, body).await;
                if result.is_err() {
                    if let Some(process) = live.take() {
                        process.stop();
                    }
                    loaded.store(false, Ordering::SeqCst);
                } else if let Ok(value) = &result {
                    if let Some(device) = value.get("device_used").and_then(|item| item.as_str()) {
                        if let Ok(mut slot) = device_used.lock() {
                            *slot = device.to_string();
                        }
                    }
                }
                let _ = reply.send(result);
            }
            ActorMsg::Cancel => {
                if let Some(process) = live.as_mut() {
                    let _ = write_line(
                        process,
                        &json!({"id": "cancel", "cmd": "cancel"}),
                    );
                }
            }
            ActorMsg::Stop { done } => {
                if let Some(process) = live.take() {
                    process.stop();
                }
                loaded.store(false, Ordering::SeqCst);
                let _ = done.send(());
            }
            ActorMsg::Shutdown { done } => {
                if let Some(process) = live.take() {
                    process.stop();
                }
                loaded.store(false, Ordering::SeqCst);
                let _ = done.send(());
                break;
            }
        }
    }
}

async fn drive_call(
    live: &mut LiveProcess,
    rx: &mut mpsc::Receiver<ActorMsg>,
    queued: &mut VecDeque<ActorMsg>,
    body: Value,
) -> Result<Value, AppError> {
    let expected = body
        .get("id")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_string();
    write_line(live, &body)?;
    loop {
        tokio::select! {
            biased;
            event = live.events.recv() => {
                match event {
                    Some(CommandEvent::Stdout(bytes)) => {
                        let line = String::from_utf8_lossy(&bytes);
                        let line = line.trim();
                        if line.is_empty() || !line.starts_with('{') {
                            if !line.is_empty() {
                                eprintln!("voice engine: {line}");
                            }
                            continue;
                        }
                        let Ok(value) = serde_json::from_str::<Value>(line) else {
                            eprintln!("voice engine: {line}");
                            continue;
                        };
                        let id = value.get("id").and_then(|item| item.as_str()).unwrap_or("");
                        if id == expected {
                            return Ok(value);
                        }
                    }
                    Some(CommandEvent::Stderr(bytes)) => {
                        eprint!("{}", String::from_utf8_lossy(&bytes));
                    }
                    Some(CommandEvent::Error(message)) => {
                        return Err(AppError::EngineCrashed(message));
                    }
                    Some(CommandEvent::Terminated(_)) | Some(_) | None => {
                        return Err(AppError::EngineCrashed("The voice engine stopped.".into()));
                    }
                }
            }
            incoming = rx.recv() => {
                match incoming {
                    Some(ActorMsg::Cancel) => {
                        let _ = write_line(live, &json!({"id": "cancel", "cmd": "cancel"}));
                    }
                    Some(waiting @ (ActorMsg::Call { .. } | ActorMsg::Stop { .. })) => {
                        queued.push_back(waiting);
                    }
                    Some(quit @ ActorMsg::Shutdown { .. }) => {
                        // Hand it back to the actor so it stops the worker and ends.
                        queued.push_front(quit);
                        return Err(AppError::EngineCrashed("The voice engine stopped.".into()));
                    }
                    None => {
                        return Err(AppError::EngineCrashed("The voice engine stopped.".into()));
                    }
                }
            }
        }
    }
}

fn write_line(live: &mut LiveProcess, body: &Value) -> Result<(), AppError> {
    let mut line = serde_json::to_string(body)
        .map_err(|_| AppError::EngineCrashed("Could not talk to the voice engine.".into()))?;
    line.push('\n');
    live.child
        .write(line.as_bytes())
        .map_err(|_| AppError::EngineCrashed("Could not talk to the voice engine.".into()))
}

fn spawn_worker<R: Runtime>(app: &AppHandle<R>) -> Result<LiveProcess, AppError> {
    let command = match pick_engine(app) {
        EngineLaunch::Bundle(exe) => app.shell().command(exe.to_string_lossy().to_string()),
        EngineLaunch::Script { python, script } => app
            .shell()
            .command(python.to_string_lossy().to_string())
            .args([script.to_string_lossy().to_string()]),
    };
    let cache_dir = app
        .path()
        .app_data_dir()
        .map(|dir| dir.join("cache"))
        .unwrap_or_else(|_| std::env::temp_dir().join("kuralstudio-cache"));
    let _ = std::fs::create_dir_all(&cache_dir);
    let (events, child) = command
        // Windows Python reads pipes as cp1252 by default; Indic text needs UTF-8.
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        // Persistent library caches (matplotlib fonts) so launches stay fast.
        .env("KURAL_CACHE_DIR", cache_dir.to_string_lossy().to_string())
        .env("MPLBACKEND", "Agg")
        .env("PYTORCH_ENABLE_MPS_FALLBACK", "1")
        .env("HF_HUB_OFFLINE", "1")
        .env("TRANSFORMERS_OFFLINE", "1")
        .env("PYTHONUNBUFFERED", "1")
        .env("HF_HUB_DISABLE_PROGRESS_BARS", "1")
        .env("TQDM_DISABLE", "1")
        .env("TRANSFORMERS_VERBOSITY", "error")
        .env("TOKENIZERS_PARALLELISM", "false")
        .spawn()
        .map_err(|_| AppError::EngineCrashed("The voice engine could not start.".into()))?;
    Ok(LiveProcess { child, events })
}

enum EngineLaunch {
    Bundle(PathBuf),
    Script { python: PathBuf, script: PathBuf },
}

/// Which engine to start, in order:
/// 1. Debug builds: the live tts_worker.py in the dev venv (starts in ~1 s and
///    picks up edits). `KURAL_ENGINE=bundle` or `=runtime` skips this.
/// 2. An engine bundled in the app (the large offline installer).
/// 3. The runtime installed on first launch, running the bundled worker script.
/// 4. Otherwise the script with the system Python, which will fail to load
///    and send the user back to setup.
fn pick_engine<R: Runtime>(app: &AppHandle<R>) -> EngineLaunch {
    let script = worker_script(app);
    if let Some(python) = dev_python(&script) {
        return EngineLaunch::Script { python, script };
    }
    if let Some(exe) = bundled_engine(app) {
        return EngineLaunch::Bundle(exe);
    }
    if let Some(python) = app
        .path()
        .app_data_dir()
        .ok()
        .and_then(|dir| crate::runtime::ready_python(&dir))
    {
        return EngineLaunch::Script { python, script };
    }
    EngineLaunch::Script {
        python: worker_python(&script),
        script,
    }
}

fn dev_python(script: &Path) -> Option<PathBuf> {
    let forced = std::env::var("KURAL_ENGINE").unwrap_or_default();
    if !cfg!(debug_assertions) || forced == "bundle" || forced == "runtime" {
        return None;
    }
    let python = worker_python(script);
    (python.is_absolute() && python.is_file()).then_some(python)
}

fn bundled_engine<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    if std::env::var("KURAL_ENGINE").unwrap_or_default() == "runtime" {
        return None;
    }
    let exe_name = if cfg!(windows) { "tts-engine.exe" } else { "tts-engine" };
    let mut bundles = Vec::new();
    if let Ok(resources) = app.path().resource_dir() {
        bundles.push(resources.join("tts-engine").join(exe_name));
    }
    // Developer builds only, so release binaries carry no build-machine paths.
    #[cfg(debug_assertions)]
    bundles.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("binaries")
            .join("tts-engine")
            .join(exe_name),
    );
    bundles.into_iter().find(|path| path.is_file())
}

/// True when this build already has an engine and needs no first-run install.
pub fn has_builtin_engine<R: Runtime>(app: &AppHandle<R>) -> bool {
    dev_python(&worker_script(app)).is_some() || bundled_engine(app).is_some()
}

fn ensure_ok(response: &Value) -> Result<(), AppError> {
    if response.get("ok").and_then(|value| value.as_bool()) == Some(true) {
        return Ok(());
    }
    let code = response
        .get("error_code")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    let message = response
        .get("error_message")
        .and_then(|value| value.as_str())
        .unwrap_or("The voice engine could not finish this request.")
        .to_string();
    if code == "GENERATION_CANCELLED" {
        return Err(AppError::GenerationCancelled);
    }
    Err(AppError::EngineCrashed(message))
}

/// Starts the real worker (the dev venv, debug builds only) and checks that
/// nothing is left running after an unload or a shutdown.
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::process::Command;
    use std::time::{Duration, Instant};

    fn running_workers() -> usize {
        let output = Command::new("pgrep")
            .args(["-f", "sidecar/tts_worker.py"])
            .output()
            .expect("pgrep");
        String::from_utf8_lossy(&output.stdout).lines().count()
    }

    async fn wait_until(target: usize, within: Duration) -> bool {
        let deadline = Instant::now() + within;
        while Instant::now() < deadline {
            if running_workers() == target {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        running_workers() == target
    }

    #[test]
    fn unload_and_shutdown_leave_no_worker_running() {
        let venv = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sidecar/.venv");
        if !venv.is_dir() {
            eprintln!("skipped: no sidecar/.venv");
            return;
        }
        let app = tauri::test::mock_builder()
            .plugin(tauri_plugin_shell::init())
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .expect("mock app");
        let engine = SidecarEngine::start(app.handle().clone());
        let missing = Path::new("/nonexistent-model-dir");
        tauri::async_runtime::block_on(async {
            let baseline = running_workers();

            // Any call starts the worker; this one fails because there is no model.
            assert!(engine.ensure_loaded(missing, "cpu").await.is_err());
            assert_eq!(running_workers(), baseline + 1, "a worker should be running");

            engine.unload().await.unwrap();
            assert!(
                wait_until(baseline, Duration::from_secs(5)).await,
                "unload must stop the worker process"
            );

            // The engine stays usable: the next call starts a fresh worker.
            assert!(engine.ensure_loaded(missing, "cpu").await.is_err());
            assert_eq!(running_workers(), baseline + 1, "a new worker should start");

            engine.shutdown().await.unwrap();
            assert!(
                wait_until(baseline, Duration::from_secs(5)).await,
                "shutdown must stop the worker process"
            );
            let after = engine.ensure_loaded(missing, "cpu").await.unwrap_err();
            assert!(after.to_string().contains("not running"), "{after}");
            assert_eq!(running_workers(), baseline, "no worker after shutdown");
        });
    }
}
