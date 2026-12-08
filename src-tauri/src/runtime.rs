//! The voice engine's Python runtime, installed on first launch so the app
//! download stays small.
//!
//! `uv` (shipped with the app) fetches a standalone Python 3.12 and then the
//! exact packages in the platform lock file, every one checked against the
//! sha256 recorded there. It builds into `env-<id>.partial`, proves the engine
//! imports with `tts_worker.py --self-check`, and only then renames the folder
//! into place, so a half-finished install is never mistaken for a working one.
//! `<id>` comes from the lock contents: changing the lock installs a fresh
//! runtime beside the old one and removes the old one afterwards.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio_util::sync::CancellationToken;

use crate::error::AppError;

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const LOCK: &str = include_str!("../../sidecar/runtime/lock-macos-arm64.txt");
#[cfg(all(windows, target_arch = "x86_64"))]
const LOCK: &str = include_str!("../../sidecar/runtime/lock-windows-x64.txt");
#[cfg(not(any(
    all(target_os = "macos", target_arch = "aarch64"),
    all(windows, target_arch = "x86_64")
)))]
const LOCK: &str = "";

/// IndicF5's inference code (MIT), built from ai4bharat/IndicF5@13f7c4d.
const F5_WHEEL: &[u8] = include_bytes!("../../sidecar/runtime/wheels/f5_tts-0.1.0-py3-none-any.whl");
const F5_WHEEL_NAME: &str = "f5_tts-0.1.0-py3-none-any.whl";
const PYTHON_VERSION: &str = "3.12";

/// Size once installed, and the most it needs while installing (download
/// cache plus the unpacked packages), for the disk check.
pub const RUNTIME_INSTALLED_BYTES: u64 = 1_150_000_000;
pub const RUNTIME_PEAK_BYTES: u64 = 2_600_000_000;
/// Roughly what the package cache grows to; drives the progress bar.
const PACKAGES_CACHE_BYTES: u64 = 1_200_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RuntimeState {
    /// Not installed yet.
    Missing,
    Installing,
    Ready,
    /// This computer cannot run the local engine (e.g. Intel Mac).
    Unsupported,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeStatus {
    pub state: RuntimeState,
    /// False when this build already carries an engine (offline installer or
    /// a developer checkout), so no install step is shown.
    pub needed: bool,
    pub runtime_id: String,
    pub installed_bytes: u64,
    pub download_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeProgress {
    /// python | packages | engine | check | done
    pub stage: &'static str,
    pub percent: f64,
    pub detail: String,
}

pub fn supported() -> bool {
    !LOCK.is_empty()
}

pub fn runtime_id() -> String {
    let mut hasher = Sha256::new();
    hasher.update(PYTHON_VERSION.as_bytes());
    hasher.update(LOCK.as_bytes());
    hasher.update(F5_WHEEL);
    hex::encode(hasher.finalize())[..12].to_string()
}

fn root(app_data: &Path) -> PathBuf {
    app_data.join("runtime")
}

fn env_dir(app_data: &Path) -> PathBuf {
    root(app_data).join(format!("env-{}", runtime_id()))
}

fn venv_python(venv: &Path) -> PathBuf {
    if cfg!(windows) {
        venv.join("Scripts").join("python.exe")
    } else {
        venv.join("bin").join("python")
    }
}

/// The installed runtime's interpreter, if a finished install is present.
pub fn ready_python(app_data: &Path) -> Option<PathBuf> {
    let env = env_dir(app_data);
    let marker = std::fs::read_to_string(env.join(".ready")).ok()?;
    let python = venv_python(&env);
    (marker.trim() == runtime_id() && python.is_file()).then_some(python)
}

pub fn status(app_data: &Path, needed: bool, installing: bool) -> RuntimeStatus {
    let state = if !supported() {
        RuntimeState::Unsupported
    } else if installing {
        RuntimeState::Installing
    } else if ready_python(app_data).is_some() {
        RuntimeState::Ready
    } else {
        RuntimeState::Missing
    };
    RuntimeStatus {
        state,
        needed,
        runtime_id: runtime_id(),
        installed_bytes: if state == RuntimeState::Ready {
            RUNTIME_INSTALLED_BYTES
        } else {
            0
        },
        download_bytes: RUNTIME_INSTALLED_BYTES,
    }
}

/// `uv` shipped beside the app, else one on this machine (developer setups).
fn find_uv<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    let exe = if cfg!(windows) { "uv.exe" } else { "uv" };
    let mut candidates = Vec::new();
    if let Ok(resources) = app.path().resource_dir() {
        candidates.push(resources.join("uv").join(exe));
    }
    // Developer builds only, so release binaries carry no build-machine paths.
    #[cfg(debug_assertions)]
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries").join("uv").join(exe));
    if let Ok(path) = std::env::var("KURAL_UV") {
        candidates.push(PathBuf::from(path));
    }
    if let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) {
        let home = PathBuf::from(home);
        candidates.push(home.join(".local").join("bin").join(exe));
        candidates.push(home.join(".cargo").join("bin").join(exe));
    }
    if let Some(paths) = std::env::var_os("PATH") {
        candidates.extend(std::env::split_paths(&paths).map(|dir| dir.join(exe)));
    }
    candidates.into_iter().find(|path| path.is_file())
}

/// Install (or repair) the runtime. `repair` throws away the current one first.
pub async fn install<R: Runtime>(
    app: &AppHandle<R>,
    app_data: &Path,
    worker_script: &Path,
    repair: bool,
    cancel: &CancellationToken,
) -> Result<(), AppError> {
    if !supported() {
        return Err(AppError::io(
            "The local voice engine needs an Apple Silicon Mac (M1 or newer) or 64-bit Windows.",
        ));
    }
    let uv = find_uv(app).ok_or_else(|| {
        AppError::io("Kural Studio is missing its installer component. Reinstall the app and try again.")
    })?;
    let root = root(app_data);
    let env = env_dir(app_data);
    let partial = root.join(format!("env-{}.partial", runtime_id()));
    let cache = root.join("cache");
    let pythons = root.join("python");
    let scratch = root.join("tmp");
    for dir in [&root, &cache, &pythons, &scratch] {
        std::fs::create_dir_all(dir).map_err(|_| AppError::io("Could not create the engine folder."))?;
    }
    if repair {
        let _ = std::fs::remove_dir_all(&env);
    } else if ready_python(app_data).is_some() {
        return Ok(());
    }
    let _ = std::fs::remove_dir_all(&partial);

    let emit = |stage: &'static str, percent: f64, detail: &str| {
        let _ = app.emit(
            "runtime-progress",
            RuntimeProgress {
                stage,
                percent,
                detail: detail.to_string(),
            },
        );
    };
    let run = |args: Vec<String>| UvRun {
        uv: uv.clone(),
        args,
        cache: cache.clone(),
        pythons: pythons.clone(),
    };

    emit("python", 2.0, "Getting Python 3.12");
    run(vec![
        "venv".into(),
        path_arg(&partial),
        "--python".into(),
        PYTHON_VERSION.into(),
        "--python-preference".into(),
        "only-managed".into(),
        "--no-project".into(),
        "--no-config".into(),
    ])
    .exec(cancel, None)
    .await?;
    let python = venv_python(&partial);

    emit("packages", 8.0, "Downloading voice engine packages");
    let lock = scratch.join("runtime-lock.txt");
    std::fs::write(&lock, LOCK).map_err(|_| AppError::io("Could not prepare the engine install."))?;
    let start_cache = dir_size(&cache);
    let watch = |done: &mut (dyn FnMut(f64) + Send)| {
        let grown = dir_size(&cache).saturating_sub(start_cache);
        done((grown as f64 / PACKAGES_CACHE_BYTES as f64).min(1.0));
    };
    run(vec![
        "pip".into(),
        "install".into(),
        "--python".into(),
        path_arg(&python),
        "--require-hashes".into(),
        "--no-config".into(),
        "-r".into(),
        path_arg(&lock),
    ])
    .exec(
        cancel,
        Some(&mut |_line: &str| {
            watch(&mut |fraction| emit("packages", 8.0 + fraction * 72.0, "Downloading voice engine packages"));
        }),
    )
    .await?;

    emit("engine", 82.0, "Adding the IndicF5 engine");
    let wheel = scratch.join(F5_WHEEL_NAME);
    std::fs::write(&wheel, F5_WHEEL).map_err(|_| AppError::io("Could not prepare the engine install."))?;
    run(vec![
        "pip".into(),
        "install".into(),
        "--python".into(),
        path_arg(&python),
        "--no-deps".into(),
        "--no-config".into(),
        path_arg(&wheel),
    ])
    .exec(cancel, None)
    .await?;

    emit("check", 88.0, "Checking the engine starts");
    self_check(&python, worker_script, app_data, cancel).await?;

    std::fs::write(partial.join(".ready"), runtime_id())
        .map_err(|_| AppError::io("Could not finish the engine install."))?;
    let _ = std::fs::remove_dir_all(&env);
    std::fs::rename(&partial, &env).map_err(|_| AppError::io("Could not finish the engine install."))?;
    // Old runtimes, scratch files and the download cache are no longer needed.
    if let Ok(entries) = std::fs::read_dir(&root) {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("env-") && path != env {
                let _ = std::fs::remove_dir_all(&path);
            }
        }
    }
    let _ = std::fs::remove_dir_all(&scratch);
    let _ = std::fs::remove_dir_all(&cache);
    emit("done", 100.0, "Voice engine installed");
    Ok(())
}

/// Start the engine's own import check with the new interpreter.
pub async fn self_check(
    python: &Path,
    worker_script: &Path,
    app_data: &Path,
    cancel: &CancellationToken,
) -> Result<(), AppError> {
    let mut command = tokio::process::Command::new(python);
    command
        .arg(worker_script)
        .arg("--self-check")
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .env("KURAL_CACHE_DIR", app_data.join("cache"))
        .env("MPLBACKEND", "Agg")
        .env("HF_HUB_OFFLINE", "1")
        .env("TRANSFORMERS_OFFLINE", "1")
        .env("PYTORCH_ENABLE_MPS_FALLBACK", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    hide_window(&mut command);
    let child = command
        .spawn()
        .map_err(|_| AppError::EngineCrashed("The voice engine could not start after installing.".into()))?;
    let output = tokio::select! {
        _ = cancel.cancelled() => return Err(AppError::DownloadCancelled),
        _ = tokio::time::sleep(Duration::from_secs(300)) => {
            return Err(AppError::EngineCrashed("The voice engine took too long to start. Restart your computer and choose Repair.".into()));
        }
        output = child.wait_with_output() => output.map_err(|_| AppError::EngineCrashed("The voice engine could not start after installing.".into()))?,
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let ok = stdout
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .any(|value| value.get("ok").and_then(|ok| ok.as_bool()) == Some(true));
    if ok {
        return Ok(());
    }
    Err(explain_engine_failure(&format!("{stdout}\n{stderr}")))
}

/// Turn a failed import into something a person can act on.
pub fn explain_engine_failure(log: &str) -> AppError {
    let lower = log.to_ascii_lowercase();
    if lower.contains("dll load failed") || lower.contains("vcruntime") || lower.contains("msvcp") {
        return AppError::EngineCrashed(
            "Windows is missing the Microsoft Visual C++ Runtime. Install it from aka.ms/vs/17/release/vc_redist.x64.exe, restart Kural Studio, and choose Repair.".into(),
        );
    }
    if lower.contains("no space left") || lower.contains("not enough space") {
        return AppError::EngineCrashed("The disk is full. Free some space, then choose Repair.".into());
    }
    AppError::EngineCrashed(
        "The voice engine was installed but did not start. Choose Repair to reinstall it; if that fails, use Copy diagnostics and send it to us.".into(),
    )
}

struct UvRun {
    uv: PathBuf,
    args: Vec<String>,
    cache: PathBuf,
    pythons: PathBuf,
}

impl UvRun {
    /// Run uv, calling `on_tick` about once a second while it works.
    async fn exec(
        self,
        cancel: &CancellationToken,
        mut on_tick: Option<&mut (dyn FnMut(&str) + Send)>,
    ) -> Result<(), AppError> {
        let mut command = tokio::process::Command::new(&self.uv);
        command
            .args(&self.args)
            .env("UV_CACHE_DIR", &self.cache)
            .env("UV_PYTHON_INSTALL_DIR", &self.pythons)
            // Use the system's certificates so company proxies and antivirus
            // TLS inspection do not break the download.
            .env("UV_NATIVE_TLS", "1")
            .env("UV_PYTHON_DOWNLOADS", "automatic")
            .env("UV_NO_PROGRESS", "1")
            .env("UV_HTTP_TIMEOUT", "120")
            .env("UV_CONCURRENT_DOWNLOADS", "4")
            .env_remove("VIRTUAL_ENV")
            .env_remove("PYTHONHOME")
            .env_remove("PYTHONPATH")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        hide_window(&mut command);
        let mut child = command
            .spawn()
            .map_err(|_| AppError::io("The engine installer could not start."))?;
        let stderr = child.stderr.take();
        let collect = tokio::spawn(async move {
            let mut tail = Vec::<String>::new();
            if let Some(stderr) = stderr {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    tail.push(line);
                    if tail.len() > 40 {
                        tail.remove(0);
                    }
                }
            }
            tail.join("\n")
        });
        let mut last_tick = Instant::now();
        let status = loop {
            tokio::select! {
                _ = cancel.cancelled() => {
                    let _ = child.kill().await;
                    return Err(AppError::DownloadCancelled);
                }
                status = child.wait() => break status,
                _ = tokio::time::sleep(Duration::from_millis(500)) => {
                    if last_tick.elapsed() >= Duration::from_secs(1) {
                        if let Some(tick) = on_tick.as_mut() {
                            tick("");
                        }
                        last_tick = Instant::now();
                    }
                }
            }
        };
        let log = collect.await.unwrap_or_default();
        match status {
            Ok(status) if status.success() => Ok(()),
            _ => Err(explain_uv_failure(&log)),
        }
    }
}

fn explain_uv_failure(log: &str) -> AppError {
    let lower = log.to_ascii_lowercase();
    let message = if lower.contains("hash mismatch") || lower.contains("hashes do not match") {
        "A downloaded package did not match its checksum, so it was rejected. This is usually a proxy or antivirus changing downloads. Try again on another network."
    } else if lower.contains("no space left") || lower.contains("os error 28") || lower.contains("os error 112") {
        "The disk is full. Free at least 3 GB and try again."
    } else if lower.contains("certificate") || lower.contains("tls") || lower.contains("ssl") {
        "A secure connection to the package server failed. A company proxy or antivirus may be intercepting it; try another network."
    } else if lower.contains("timed out")
        || lower.contains("dns")
        || lower.contains("connect")
        || lower.contains("network")
        || lower.contains("failed to fetch")
        || lower.contains("failed to download")
    {
        "Could not download the voice engine packages. Check your internet connection and try again — finished downloads are kept."
    } else if lower.contains("access is denied") || lower.contains("permission denied") || lower.contains("os error 5") {
        "Another program is using the engine files (often antivirus scanning them). Wait a minute and try again."
    } else {
        "The voice engine could not be installed. Try again; if it keeps failing, use Copy diagnostics and send it to us."
    };
    AppError::DownloadFailed(message.into())
}

fn path_arg(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

fn hide_window(command: &mut tokio::process::Command) {
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

pub fn dir_size(dir: &Path) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else { continue };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                stack.push(entry.path());
            } else {
                total += meta.len();
            }
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_id_is_stable_and_short() {
        assert_eq!(runtime_id(), runtime_id());
        assert_eq!(runtime_id().len(), 12);
    }

    #[test]
    fn lock_pins_every_package_with_a_hash() {
        if !supported() {
            return;
        }
        let packages = LOCK.lines().filter(|line| line.contains("==") && !line.trim_start().starts_with('#'));
        let mut count = 0;
        for line in packages {
            count += 1;
            assert!(line.trim_end().ends_with('\\'), "{line} has no hash");
        }
        assert!(count > 40);
        assert!(LOCK.contains("torch==") && LOCK.contains("--hash=sha256:"));
        assert!(!LOCK.contains("wandb") && !LOCK.contains("pyarrow"));
    }

    #[test]
    fn failures_are_explained() {
        assert!(explain_engine_failure("ImportError: DLL load failed while importing _C")
            .to_string()
            .contains("Visual C++"));
        assert!(explain_uv_failure("error: Hash mismatch for torch").to_string().contains("checksum"));
        assert!(explain_uv_failure("error: Failed to fetch: https://pypi.org").to_string().contains("internet"));
    }

    /// Full install into a temp folder, then the engine self-check.
    /// `KURAL_TEST_UV_CACHE=<warm uv cache> cargo test -- --ignored runtime_installs`
    #[tokio::test]
    #[ignore]
    async fn runtime_installs_and_passes_self_check() {
        let app = tauri::test::mock_app();
        let dir = std::env::temp_dir().join(format!("kuralstudio-rt-full-{}", uuid::Uuid::new_v4()));
        if let Ok(warm) = std::env::var("KURAL_TEST_UV_CACHE") {
            std::fs::create_dir_all(root(&dir)).unwrap();
            let status = std::process::Command::new("cp")
                .args(["-cR", &warm, &root(&dir).join("cache").to_string_lossy()])
                .status()
                .unwrap();
            assert!(status.success());
        }
        let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../sidecar/tts_worker.py");
        let started = Instant::now();
        install(app.handle(), &dir, &script, false, &CancellationToken::new())
            .await
            .unwrap();
        println!("installed in {:.0?}", started.elapsed());
        assert!(ready_python(&dir).is_some());
        assert!(!root(&dir).join("cache").exists(), "download cache is cleaned up");
        assert!(!root(&dir).join(format!("env-{}.partial", runtime_id())).exists());
        // A second call is a no-op; repair reinstalls.
        install(app.handle(), &dir, &script, false, &CancellationToken::new()).await.unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn missing_runtime_is_not_ready() {
        let dir = std::env::temp_dir().join(format!("kuralstudio-rt-{}", uuid::Uuid::new_v4()));
        assert!(ready_python(&dir).is_none());
        let env = env_dir(&dir);
        std::fs::create_dir_all(&env).unwrap();
        std::fs::write(env.join(".ready"), "someone-else").unwrap();
        assert!(ready_python(&dir).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
